//! Daftar drive dan polling (R-1).
//!
//! - `tick()` dipanggil tiap 3 detik oleh satu thread. Tiap tick hanya memeriksa bitmask huruf drive (satu panggilan
//!   murah yang tidak menyentuh drive mana pun), yang juga menentukan daftar huruf. Info penuh tiap drive (ruang kosong
//!   dan isi Recycle Bin, lebih mahal dan bisa menggantung pada drive yang terputus) dibaca bila huruf drive berubah,
//!   pada tick pertama, dan tiap [`TICK_PENUH`] tick (15 detik).
//! - **Satu aturan pembacaan:** paling banyak SATU pembacaan yang belum kembali per huruf drive, dipakai bersama oleh
//!   poller dan gerbang kapasitas Recycle Bin ([`RegistriBaca`]). Thread pembaca jadi paling banyak 26, dan drive mati
//!   tidak bisa menghabiskan jatah drive sehat (tidak ada batas global).
//! - Tiap drive punya `status`: `siap` (info dari pembacaan insersi ini), `memeriksa` (belum ada jawaban), atau
//!   `tidak_tersedia` (pembacaan melewati [`BATAS_MACET`], infonya tidak terbaca, pembacaan panik, atau huruf itu masih
//!   terkunci oleh pembacaan macet milik drive sebelumnya yang dicabut). Angka drive yang tidak `siap` selalu `null`, bukan 0
//!   (R-U5). Daftar langsung memuat semua huruf dari panggilan cepat, jadi tidak ada drive yang terlewat.
//! - **Insersi:** huruf yang hilang dari bitmask lalu muncul lagi adalah drive baru. Hasil pembacaan milik insersi
//!   sebelumnya dibuang dan tidak pernah ditampilkan untuk drive yang baru.
//! - `drives://changed` hanya dipancarkan bila daftar berbeda dari yang terakhir dipancarkan.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
/// Pembacaan (poller atau gerbang kapasitas) yang melewati batas ini membuat drive dilaporkan tidak tersedia.
pub const BATAS_MACET: Duration = Duration::from_secs(20);
/// Pemilik pembacaan milik gerbang kapasitas (bukan poller).
pub const PEMILIK_GERBANG: u64 = 0;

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

// ---------------------------------------------------------------------------------------------
// Satu pembacaan per huruf drive
// ---------------------------------------------------------------------------------------------

/// Pembacaan yang belum kembali, per huruf drive. Dibagi poller dan gerbang kapasitas.
#[derive(Default)]
pub struct RegistriBaca {
    m: Mutex<HashMap<char, (u64, Instant)>>,
    cv: Condvar,
}

/// Hak membaca satu huruf drive; dilepas di `Drop` (juga saat panik).
pub struct Tiket {
    reg: Arc<RegistriBaca>,
    huruf: char,
}

impl Drop for Tiket {
    fn drop(&mut self) {
        self.reg.m.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.huruf);
        self.reg.cv.notify_all();
    }
}

impl RegistriBaca {
    pub fn baru() -> Arc<RegistriBaca> {
        Arc::new(RegistriBaca::default())
    }

    /// Ambil hak baca `huruf` bila belum ada pembacaan yang belum kembali.
    pub fn coba(self: &Arc<Self>, huruf: char, pemilik: u64) -> Option<Tiket> {
        let mut m = self.m.lock().unwrap_or_else(|e| e.into_inner());
        if m.contains_key(&huruf) {
            return None;
        }
        m.insert(huruf, (pemilik, Instant::now()));
        Some(Tiket { reg: self.clone(), huruf })
    }

    /// Pemilik dan umur pembacaan yang belum kembali untuk `huruf`.
    pub fn pemegang(&self, huruf: char) -> Option<(u64, Duration)> {
        self.m.lock().unwrap_or_else(|e| e.into_inner()).get(&huruf).map(|(p, t)| (*p, t.elapsed()))
    }

    /// Jumlah pembacaan yang belum kembali (paling banyak 26).
    pub fn jumlah(&self) -> usize {
        self.m.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Untuk gerbang kapasitas: ambil hak baca `huruf`. Pembacaan lain yang masih muda ditunggu paling lama sampai umurnya
    /// `batas_macet`; yang sudah seumur itu atau lebih dianggap macet dan langsung ditolak (`Err(umur)`).
    pub fn ambil_atau_tolak(self: &Arc<Self>, huruf: char, pemilik: u64, batas_macet: Duration) -> Result<Tiket, Duration> {
        let mut m = self.m.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            match m.get(&huruf) {
                None => {
                    m.insert(huruf, (pemilik, Instant::now()));
                    return Ok(Tiket { reg: self.clone(), huruf });
                }
                Some((_, t)) => {
                    let umur = t.elapsed();
                    if umur >= batas_macet {
                        return Err(umur);
                    }
                    m = self.cv.wait_timeout(m, batas_macet - umur).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// DTO
// ---------------------------------------------------------------------------------------------

/// Satu drive untuk frontend.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DriveDto {
    pub root: String,
    /// `siap` | `memeriksa` | `tidak_tersedia`. Selain `siap`, semua angka `null` (UI: "Memeriksa" atau "Tidak tersedia").
    pub status: &'static str,
    pub label: Option<String>,
    pub kind: Option<DriveKind>,
    pub fs: Option<String>,
    pub total: Option<u64>,
    pub free: Option<u64>,
    pub recycle: Option<RecycleInfo>,
    /// Identitas media terpasang; dikirim balik saat mengosongkan Recycle Bin (R-31a).
    pub volume: Option<String>,
}

impl DriveDto {
    fn siap(i: &DriveInfo) -> DriveDto {
        DriveDto {
            root: i.root.to_string_lossy().into_owned(),
            status: "siap",
            volume: i.volume.clone(),
            label: Some(i.label.clone()),
            kind: Some(i.kind),
            fs: Some(i.fs.clone()),
            total: Some(i.total),
            free: Some(i.free),
            recycle: Some(i.recycle.clone()),
        }
    }

    fn tanpa_info(root: &Path, status: &'static str) -> DriveDto {
        DriveDto { root: root.to_string_lossy().into_owned(), status, label: None, kind: None, fs: None, total: None, free: None, recycle: None, volume: None }
    }
}

#[derive(Default)]
struct Drive {
    /// Insersi drive ini (huruf yang muncul kembali = insersi baru).
    insersi: u64,
    /// Nomor urut hasil terakhir yang diterapkan.
    seq_terapan: u64,
    info: Option<DriveInfo>,
    tidak_tersedia: bool,
    /// Waktu mulai pembacaan poller yang belum kembali untuk insersi ini.
    baca: Option<Instant>,
}

#[derive(Default)]
struct Keadaan {
    drives: BTreeMap<char, Drive>,
    seq: u64,
    insersi_seq: u64,
    /// Naik tiap hasil diterapkan atau status berubah.
    versi: u64,
    /// Daftar huruf sudah pernah dibaca.
    ada_daftar: bool,
    json_terakhir: Option<serde_json::Value>,
}

impl Keadaan {
    fn daftar(&self) -> Vec<DriveDto> {
        self.drives
            .iter()
            .map(|(c, d)| match (&d.info, d.tidak_tersedia) {
                (_, true) => DriveDto::tanpa_info(&akar(*c), "tidak_tersedia"),
                (Some(i), false) => DriveDto::siap(i),
                (None, false) => DriveDto::tanpa_info(&akar(*c), "memeriksa"),
            })
            .collect()
    }

    /// JSON baru bila berbeda dari yang terakhir dipancarkan.
    fn berubah(&mut self) -> Option<serde_json::Value> {
        if !self.ada_daftar {
            return None;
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
    registri: Arc<RegistriBaca>,
    keadaan: Mutex<Keadaan>,
    cv: Condvar,
    indeks_tick: AtomicU64,
    topeng_terakhir: Mutex<Option<u32>>,
    batas_macet: Mutex<Duration>,
    tunggu: Mutex<Duration>,
}

impl DrivePoller {
    pub fn baru(sumber: Arc<dyn SumberDrive>, em: Arc<dyn Pemancar>, registri: Arc<RegistriBaca>) -> Arc<DrivePoller> {
        Arc::new(DrivePoller {
            sumber,
            em,
            registri,
            keadaan: Mutex::new(Keadaan::default()),
            cv: Condvar::new(),
            indeks_tick: AtomicU64::new(0),
            topeng_terakhir: Mutex::new(None),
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

    pub fn registri(&self) -> &Arc<RegistriBaca> {
        &self.registri
    }

    /// Ada pembacaan poller yang belum kembali.
    pub fn sedang_berjalan(&self) -> bool {
        self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).drives.values().any(|d| d.baca.is_some())
    }

    /// Daftar terakhir, tanpa menunggu. `None` hanya sebelum daftar huruf pertama dibaca.
    pub fn terakhir(&self) -> Option<Vec<DriveDto>> {
        let k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
        k.ada_daftar.then(|| k.daftar())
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

    /// Perbarui daftar huruf (panggilan cepat) lalu mulai pembacaan untuk tiap huruf yang tidak punya pembacaan yang belum
    /// kembali. `true` bila ada pembacaan baru yang dimulai.
    pub fn poll_sekali(self: &Arc<Self>) -> bool {
        let topeng = self.sumber.topeng();
        let batas = *self.batas_macet.lock().unwrap_or_else(|e| e.into_inner());
        let mut mulai: Vec<(char, u64, u64, Tiket)> = Vec::new();
        let json = {
            let mut k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
            let huruf = huruf_dari(topeng);
            k.drives.retain(|c, _| huruf.contains(c));
            k.ada_daftar = true;
            for c in huruf {
                if !k.drives.contains_key(&c) {
                    k.insersi_seq += 1;
                    let ins = k.insersi_seq;
                    k.drives.insert(c, Drive { insersi: ins, ..Drive::default() });
                }
                let ins = k.drives[&c].insersi;
                match self.registri.coba(c, ins) {
                    Some(tiket) => {
                        k.seq += 1;
                        let seq = k.seq;
                        k.drives.get_mut(&c).expect("drive ada").baca = Some(Instant::now());
                        mulai.push((c, ins, seq, tiket));
                    }
                    None => {
                        let tidak = match self.registri.pemegang(c) {
                            // Pembacaan insersi ini atau gerbang kapasitas: macet bila terlalu lama. Yang masih muda tidak
                            // mengubah status.
                            Some((p, umur)) if p == ins || p == PEMILIK_GERBANG => umur >= batas,
                            // Pembacaan macet milik drive sebelumnya (dicabut lalu huruf dipakai ulang): terkunci.
                            Some(_) => true,
                            None => false,
                        };
                        let d = k.drives.get_mut(&c).expect("drive ada");
                        if tidak && !d.tidak_tersedia {
                            d.tidak_tersedia = true;
                            k.versi += 1;
                        }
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
        for (c, ins, seq, tiket) in mulai {
            let ini = self.clone();
            let spawn = std::thread::Builder::new().name(format!("lega-drive-{c}")).spawn(move || {
                // Tiket dilepas di akhir thread, juga bila pembacaan panik.
                let _tiket = tiket;
                let info = catch_unwind(AssertUnwindSafe(|| ini.sumber.info(&akar(c)))).ok().flatten();
                ini.terapkan(c, ins, seq, info);
            });
            if spawn.is_err() {
                // Closure (beserta tiket) dibuang bila spawn gagal, jadi huruf itu bebas lagi.
                if let Some(d) = self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).drives.get_mut(&c) {
                    d.baca = None;
                }
            }
        }
        dimulai
    }

    fn terapkan(&self, c: char, insersi: u64, seq: u64, info: Option<DriveInfo>) {
        let json = {
            let mut k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
            // Drive sudah dicabut, atau huruf ini kini drive lain: hasil insersi lama dibuang.
            let Some(d) = k.drives.get_mut(&c).filter(|d| d.insersi == insersi) else { return };
            d.baca = None;
            if seq <= d.seq_terapan {
                return;
            }
            d.seq_terapan = seq;
            d.tidak_tersedia = info.is_none();
            if info.is_some() {
                d.info = info;
            }
            k.versi += 1;
            self.cv.notify_all();
            k.berubah()
        };
        if let Some(j) = json {
            // Dipancarkan di luar kunci.
            self.em.emit(DRIVES_CHANGED, j);
        }
    }

    /// Daftar drive untuk perintah. Langsung, tanpa menunggu pembacaan: drive yang belum menjawab berstatus `memeriksa`.
    pub fn daftar_atau_tunggu(self: &Arc<Self>) -> Result<Vec<DriveDto>, AppError> {
        if let Some(d) = self.terakhir() {
            return Ok(d);
        }
        self.poll_sekali();
        Ok(self.terakhir().unwrap_or_default())
    }

    /// Paksa pembacaan baru dan tunggu hasilnya sebentar; bila lambat, kembalikan daftar apa adanya (drive yang belum
    /// menjawab berstatus `memeriksa` atau `tidak_tersedia`).
    pub fn segarkan(self: &Arc<Self>) -> Result<Vec<DriveDto>, AppError> {
        let sebelum = self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).versi;
        self.poll_sekali();
        let batas = Instant::now() + *self.tunggu.lock().unwrap_or_else(|e| e.into_inner());
        let mut k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
        while k.versi <= sebelum {
            let sisa = batas.saturating_duration_since(Instant::now());
            if sisa.is_zero() {
                break;
            }
            k = self.cv.wait_timeout(k, sisa).unwrap_or_else(|e| e.into_inner()).0;
        }
        Ok(k.daftar())
    }

    /// Seperti [`segarkan`](Self::segarkan), tetapi menunggu jawaban drive `c` sendiri, dari pembacaan yang dimulai sesudah
    /// panggilan ini, bukan jawaban drive mana pun yang pertama datang. Berhenti juga bila drive itu dicabut atau sudah
    /// terlalu lama (daftar apa adanya).
    pub fn segarkan_drive(self: &Arc<Self>, c: char) -> Result<Vec<DriveDto>, AppError> {
        let c = c.to_ascii_uppercase();
        let sebelum = self.keadaan.lock().unwrap_or_else(|e| e.into_inner()).seq;
        let batas = Instant::now() + *self.tunggu.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            // Pembacaan lama yang belum kembali menahan pembacaan baru, jadi diminta lagi sampai sempat dimulai.
            self.poll_sekali();
            let k = self.keadaan.lock().unwrap_or_else(|e| e.into_inner());
            let selesai = k.drives.get(&c).is_none_or(|d| d.seq_terapan > sebelum || d.tidak_tersedia);
            let sisa = batas.saturating_duration_since(Instant::now());
            if selesai || sisa.is_zero() {
                return Ok(k.daftar());
            }
            drop(self.cv.wait_timeout(k, sisa.min(Duration::from_millis(50))));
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
