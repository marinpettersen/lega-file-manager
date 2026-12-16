//! Daftar drive dan polling (R-1).
//!
//! - `tick()` dipanggil tiap 3 detik oleh satu thread. Tiap tick hanya memeriksa bitmask huruf drive (satu
//!   panggilan murah yang tidak menyentuh drive mana pun). Info penuh tiap drive (ruang kosong dan isi Recycle Bin,
//!   lebih mahal dan bisa menggantung pada drive yang terputus) dibaca bila huruf drive berubah, pada tick pertama, dan
//!   tiap [`TICK_PENUH`] tick (15 detik).
//! - **Tiap drive dibaca sendiri-sendiri**, di thread sendiri, dan paling banyak SATU pembacaan per drive pada satu
//!   waktu: drive yang macet tidak pernah ditumpuk pembacaan baru, dan tidak menahan drive lain. Total pembacaan yang
//!   hidup (termasuk yang menggantung) dibatasi keras ([`MAKS_BACAAN`]).
//! - Drive yang pembacaannya melewati [`BATAS_MACET`] atau yang infonya tidak terbaca dilaporkan **tidak tersedia**
//!   (`tersedia: false`, semua angka `null`), bukan 0 byte (R-U5). Hasil yang datang terlambat dipakai bila lebih baru
//!   dari yang sudah diterapkan (nomor urut per drive), tidak pernah menimpa yang lebih baru.
//! - `drives://changed` hanya dipancarkan bila daftar berbeda dari yang terakhir dipancarkan.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use lega_core::drives::{DriveInfo, DriveKind, RecycleInfo};
use serde::Serialize;

use crate::error::AppError;
use crate::events::{DRIVES_CHANGED, Pemancar};

/// Info penuh dibaca ulang tiap sekian tick walau huruf drive tetap (5 x 3 detik).
pub const TICK_PENUH: u64 = 5;
pub const JEDA_TICK: Duration = Duration::from_secs(3);
const TUNGGU_BACA: Duration = Duration::from_secs(5);
/// Pembacaan yang melewati batas ini membuat drive dilaporkan tidak tersedia (pembacaannya tidak dimulai ulang).
pub const BATAS_MACET: Duration = Duration::from_secs(20);
/// Batas keras jumlah thread pembaca drive yang hidup sekaligus (termasuk yang menggantung).
pub const MAKS_BACAAN: usize = 8;

pub trait SumberDrive: Send + Sync {
    /// Bitmask huruf drive (bit 0 = A). Murah, tidak menyentuh drive.
    fn topeng(&self) -> u32;
    /// Info satu drive. Bisa lambat atau menggantung; `None` = tidak terbaca.
    fn info(&self, root: &Path) -> Option<DriveInfo>;
}

pub struct SumberNyata;

impl SumberDrive for SumberNyata {
    fn topeng(&self) -> u32 {
        crate::sistem::topeng_drive()
    }
    fn info(&self, root: &Path) -> Option<DriveInfo> {
        lega_core::drives::drive_info_for(root)
    }
}

/// Satu drive untuk frontend. `tersedia = false`: info tidak terbaca atau drive tidak menjawab; semua angka `null`
/// (UI: "Tidak tersedia").
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DriveDto {
    pub root: String,
    pub tersedia: bool,
    pub label: Option<String>,
    pub kind: Option<DriveKind>,
    pub fs: Option<String>,
    pub total: Option<u64>,
    pub free: Option<u64>,
    pub recycle: Option<RecycleInfo>,
}

impl DriveDto {
    fn dari(i: &DriveInfo) -> DriveDto {
        DriveDto {
            root: i.root.to_string_lossy().into_owned(),
            tersedia: true,
            label: Some(i.label.clone()),
            kind: Some(i.kind),
            fs: Some(i.fs.clone()),
            total: Some(i.total),
            free: Some(i.free),
            recycle: Some(i.recycle.clone()),
        }
    }

    fn tidak_tersedia(root: &Path) -> DriveDto {
        DriveDto { root: root.to_string_lossy().into_owned(), tersedia: false, label: None, kind: None, fs: None, total: None, free: None, recycle: None }
    }
}

#[derive(Default)]
struct Drive {
    /// Nomor urut hasil terakhir yang diterapkan.
    seq_terapan: u64,
    info: Option<DriveInfo>,
    tidak_tersedia: bool,
    /// Pembacaan yang sedang berjalan: (nomor urut, waktu mulai).
    baca: Option<(u64, Instant)>,
}

#[derive(Default)]
struct Keadaan {
    drives: BTreeMap<char, Drive>,
    seq: u64,
    /// Naik tiap hasil diterapkan atau drive ditandai tidak tersedia.
    versi: u64,
    siap: bool,
    json_terakhir: Option<serde_json::Value>,
}

impl Keadaan {
    fn daftar(&self) -> Vec<DriveDto> {
        self.drives
            .iter()
            .filter_map(|(c, d)| match (&d.info, d.tidak_tersedia) {
                (_, true) => Some(DriveDto::tidak_tersedia(&akar(*c))),
                (Some(i), false) => Some(DriveDto::dari(i)),
                (None, false) => None, // belum pernah terbaca dan belum lewat batas: belum tampil
            })
            .collect()
    }

    /// JSON baru bila berbeda dari yang terakhir dipancarkan.
    fn berubah(&mut self) -> Option<serde_json::Value> {
        if !self.siap {
            return None; // belum ada hasil sama sekali: jangan memancarkan daftar kosong
        }
        let json = serde_json::to_value(self.daftar()).unwrap_or(serde_json::Value::Null);
        (self.json_terakhir.as_ref() != Some(&json)).then(|| {
            self.json_terakhir = Some(json.clone());
            json
        })
    }
}

fn akar(c: char) -> PathBuf {
    PathBuf::from(format!("{c}:\\"))
}

fn huruf_dari(topeng: u32) -> Vec<char> {
    (0..26u8).filter(|i| topeng & (1 << i) != 0).map(|i| (b'A' + i) as char).collect()
}

pub struct DrivePoller {
    sumber: Arc<dyn SumberDrive>,
    em: Arc<dyn Pemancar>,
    keadaan: Mutex<Keadaan>,
    cv: Condvar,
    indeks_tick: AtomicU64,
    topeng_terakhir: Mutex<Option<u32>>,
    /// Thread pembaca yang hidup (termasuk yang menggantung).
    hidup: AtomicUsize,
    maks_bacaan: AtomicUsize,
    batas_macet: Mutex<Duration>,
    tunggu: Mutex<Duration>,
}

impl DrivePoller {
    pub fn baru(sumber: Arc<dyn SumberDrive>, em: Arc<dyn Pemancar>) -> Arc<DrivePoller> {
        Arc::new(DrivePoller {
            sumber,
            em,
            keadaan: Mutex::new(Keadaan::default()),
            cv: Condvar::new(),
            indeks_tick: AtomicU64::new(0),
            topeng_terakhir: Mutex::new(None),
            hidup: AtomicUsize::new(0),
            maks_bacaan: AtomicUsize::new(MAKS_BACAAN),
            batas_macet: Mutex::new(BATAS_MACET),
            tunggu: Mutex::new(TUNGGU_BACA),
        })
    }

    pub fn atur_tunggu(&self, d: Duration) {
        *self.tunggu.lock().unwrap_or_else(|e| e.into_inner()) = d;
    }

    pub fn atur_batas_macet(&self, d: Duration) {
        *self.batas_macet.lock().unwrap_or_else(|e| e.into_inner()) = d;
    }

    pub fn atur_maks_bacaan(&self, n: usize) {
        self.maks_bacaan.store(n, Ordering::SeqCst);
    }

    /// Ada pembacaan yang sedang berjalan.
    pub fn sedang_berjalan(&self) -> bool {
        self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).drives.values().any(|d| d.baca.is_some())
    }

    /// Jumlah thread pembaca yang hidup (termasuk yang menggantung).
    pub fn bacaan_hidup(&self) -> usize {
        self.hidup.load(Ordering::SeqCst)
    }

    /// Hasil terakhir (bisa agak usang), tanpa menunggu. `None` bila belum ada hasil sama sekali.
    pub fn terakhir(&self) -> Option<Vec<DriveDto>> {
        let k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
        k.siap.then(|| k.daftar())
    }

    /// Satu tick 3 detik. Tidak pernah menunggu pembacaan.
    pub fn tick(self: &Arc<Self>) {
        let i = self.indeks_tick.fetch_add(1, Ordering::SeqCst);
        let topeng = self.sumber.topeng();
        let berubah = {
            let mut t = self.topeng_terakhir.lock().unwrap_or_else(|e| e.into_inner());
            let b = *t != Some(topeng);
            *t = Some(topeng);
            b
        };
        if i.is_multiple_of(TICK_PENUH) || berubah {
            self.poll_sekali();
        }
    }

    /// Mulai pembacaan untuk drive yang belum punya pembacaan berjalan (tiap drive sendiri-sendiri, satu per drive,
    /// dengan batas keras total). Drive yang pembacaannya sudah lewat batas macet ditandai tidak tersedia. `true` bila
    /// ada pembacaan baru yang dimulai.
    pub fn poll_sekali(self: &Arc<Self>) -> bool {
        let topeng = self.sumber.topeng();
        let batas = *self.batas_macet.lock().unwrap_or_else(|e| e.into_inner());
        let mut mulai: Vec<(char, u64)> = Vec::new();
        let json = {
            let mut k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
            let huruf = huruf_dari(topeng);
            k.drives.retain(|c, _| huruf.contains(c));
            if huruf.is_empty() {
                k.siap = true;
            }
            for c in huruf {
                let nilai = k.seq + 1;
                let d = k.drives.entry(c).or_default();
                match d.baca {
                    Some((_, t)) => {
                        if t.elapsed() >= batas && !d.tidak_tersedia {
                            d.tidak_tersedia = true;
                            k.versi += 1;
                            k.siap = true;
                        }
                    }
                    None => {
                        // Batas keras: thread hidup (juga yang menggantung dan sudah tidak tercatat) tidak melewatinya.
                        if self.hidup.load(Ordering::SeqCst) + mulai.len() >= self.maks_bacaan.load(Ordering::SeqCst) {
                            continue;
                        }
                        d.baca = Some((nilai, Instant::now()));
                        mulai.push((c, nilai));
                        k.seq = nilai;
                    }
                }
            }
            self.cv.notify_all();
            k.berubah()
        };
        if let Some(j) = json {
            self.em.emit(DRIVES_CHANGED, j);
        }
        let dimulai = !mulai.is_empty();
        for (c, seq) in mulai {
            self.hidup.fetch_add(1, Ordering::SeqCst);
            let ini = self.clone();
            let spawn = std::thread::Builder::new().name(format!("lega-drive-{c}")).spawn(move || {
                struct Lepas<'a>(&'a DrivePoller);
                impl Drop for Lepas<'_> {
                    fn drop(&mut self) {
                        self.0.hidup.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let _lepas = Lepas(&ini);
                let info = ini.sumber.info(&akar(c));
                ini.terapkan(c, seq, info);
            });
            if spawn.is_err() {
                self.hidup.fetch_sub(1, Ordering::SeqCst);
                if let Some(d) = self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).drives.get_mut(&c) {
                    d.baca = None;
                }
            }
        }
        dimulai
    }

    fn terapkan(&self, c: char, seq: u64, info: Option<DriveInfo>) {
        let json = {
            let mut k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
            let Some(d) = k.drives.get_mut(&c) else { return }; // drive sudah dicabut
            if d.baca.is_some_and(|(s, _)| s == seq) {
                d.baca = None;
            }
            // Hasil terlambat yang lebih lama dari yang sudah diterapkan dibuang.
            if seq <= d.seq_terapan {
                return;
            }
            d.seq_terapan = seq;
            d.tidak_tersedia = info.is_none();
            if info.is_some() {
                d.info = info;
            }
            k.versi += 1;
            k.siap = true;
            self.cv.notify_all();
            k.berubah()
        };
        if let Some(j) = json {
            // Dipancarkan di luar kunci.
            self.em.emit(DRIVES_CHANGED, j);
        }
    }

    /// Daftar drive untuk perintah: hasil terakhir bila ada; bila belum, memulai pembacaan dan menunggu sebentar.
    pub fn daftar_atau_tunggu(self: &Arc<Self>) -> Result<Vec<DriveDto>, AppError> {
        if let Some(d) = self.terakhir() {
            return Ok(d);
        }
        self.poll_sekali();
        self.tunggu_hasil(0)
    }

    /// Paksa pembacaan baru dan tunggu hasilnya sebentar; bila lambat, kembalikan yang lama.
    pub fn segarkan(self: &Arc<Self>) -> Result<Vec<DriveDto>, AppError> {
        let sebelum = self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).versi;
        self.poll_sekali();
        match self.tunggu_hasil(sebelum) {
            Ok(d) => Ok(d),
            Err(e) => self.terakhir().ok_or(e),
        }
    }

    fn tunggu_hasil(&self, lebih_baru_dari: u64) -> Result<Vec<DriveDto>, AppError> {
        let batas = Instant::now() + *self.tunggu.lock().unwrap_or_else(|e| e.into_inner());
        let mut k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if k.siap && k.versi > lebih_baru_dari {
                return Ok(k.daftar());
            }
            let sisa = batas.saturating_duration_since(Instant::now());
            if sisa.is_zero() {
                return Err(AppError::new("drive_lambat", "Daftar drive belum terbaca karena ada drive yang lambat menjawab. Coba lagi sebentar."));
            }
            k = self.cv.wait_timeout(k, sisa).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Thread polling 3 detik, dimulai sekali saat aplikasi jalan.
    pub fn mulai_polling(self: &Arc<Self>) {
        let ini = self.clone();
        let _ = std::thread::Builder::new().name("lega-poll-drive".into()).spawn(move || {
            loop {
                ini.tick();
                std::thread::sleep(JEDA_TICK);
            }
        });
    }
}
