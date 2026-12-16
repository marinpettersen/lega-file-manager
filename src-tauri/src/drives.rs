//! Daftar drive dan polling (R-1).
//!
//! - `tick()` dipanggil tiap 3 detik oleh satu thread. Tiap tick hanya memeriksa bitmask huruf drive (satu
//!   panggilan murah yang tidak menyentuh drive mana pun). Daftar penuh (`list_drives`, termasuk ruang kosong
//!   dan isi Recycle Bin per drive, yang lebih mahal dan bisa menggantung pada drive yang terputus) dibaca bila
//!   huruf drive berubah (dicolok atau dicabut), pada tick pertama, dan tiap [`TICK_PENUH`] tick (15 detik).
//! - Pembacaan penuh jalan di thread sendiri dan hanya satu pada satu waktu: drive yang macet menahan
//!   satu thread itu saja; tick berikutnya tidak menumpuk pembacaan baru, dan perintah lain tidak ikut menunggu.
//! - `drives://changed` hanya dipancarkan bila daftar berbeda dari yang terakhir.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use lega_core::drives::DriveInfo;

use crate::error::AppError;
use crate::events::{DRIVES_CHANGED, Pemancar};

/// Daftar penuh dibaca ulang tiap sekian tick walau huruf drive tetap (5 x 3 detik).
pub const TICK_PENUH: u64 = 5;
pub const JEDA_TICK: Duration = Duration::from_secs(3);
const TUNGGU_BACA: Duration = Duration::from_secs(5);
/// Pembacaan yang melewati batas ini dianggap macet: ditinggalkan (hasilnya dibuang) dan polling berikutnya boleh mulai
/// baru, supaya satu `list_drives()` yang menggantung tidak menghentikan polling selamanya.
const BATAS_MACET: Duration = Duration::from_secs(20);

pub trait SumberDrive: Send + Sync {
    /// Bitmask huruf drive (bit 0 = A). Murah, tidak menyentuh drive.
    fn topeng(&self) -> u32;
    /// Daftar penuh. Bisa lambat atau menggantung.
    fn daftar(&self) -> Vec<DriveInfo>;
}

pub struct SumberNyata;

impl SumberDrive for SumberNyata {
    fn topeng(&self) -> u32 {
        crate::sistem::topeng_drive()
    }
    fn daftar(&self) -> Vec<DriveInfo> {
        lega_core::drives::list_drives()
    }
}

struct Hasil {
    daftar: Option<Arc<Vec<DriveInfo>>>,
    json: Option<serde_json::Value>,
    /// Naik tiap pembacaan selesai.
    seq: u64,
}

pub struct DrivePoller {
    sumber: Arc<dyn SumberDrive>,
    em: Arc<dyn Pemancar>,
    /// (generasi, waktu mulai) pembacaan yang sedang berjalan.
    berjalan: Mutex<Option<(u64, Instant)>>,
    generasi: AtomicU64,
    batas_macet: Mutex<Duration>,
    indeks_tick: AtomicU64,
    topeng_terakhir: Mutex<Option<u32>>,
    hasil: Mutex<Hasil>,
    cv: Condvar,
    tunggu: Mutex<Duration>,
}

impl DrivePoller {
    pub fn baru(sumber: Arc<dyn SumberDrive>, em: Arc<dyn Pemancar>) -> Arc<DrivePoller> {
        Arc::new(DrivePoller {
            sumber,
            em,
            berjalan: Mutex::new(None),
            generasi: AtomicU64::new(0),
            batas_macet: Mutex::new(BATAS_MACET),
            indeks_tick: AtomicU64::new(0),
            topeng_terakhir: Mutex::new(None),
            hasil: Mutex::new(Hasil { daftar: None, json: None, seq: 0 }),
            cv: Condvar::new(),
            tunggu: Mutex::new(TUNGGU_BACA),
        })
    }

    pub fn atur_tunggu(&self, d: Duration) {
        *self.tunggu.lock().unwrap_or_else(|e| e.into_inner()) = d;
    }

    pub fn atur_batas_macet(&self, d: Duration) {
        *self.batas_macet.lock().unwrap_or_else(|e| e.into_inner()) = d;
    }

    pub fn sedang_berjalan(&self) -> bool {
        self.berjalan.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Hasil pembacaan terakhir (bisa agak usang), tanpa menunggu.
    pub fn terakhir(&self) -> Option<Vec<DriveInfo>> {
        self.hasil.lock().unwrap_or_else(|e| e.into_inner()).daftar.as_ref().map(|d| (**d).clone())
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

    /// Mulai satu pembacaan penuh di thread sendiri. `false` bila sudah ada yang berjalan (tidak menumpuk).
    pub fn poll_sekali(self: &Arc<Self>) -> bool {
        let batas = *self.batas_macet.lock().unwrap_or_else(|e| e.into_inner());
        let gen_saya = {
            let mut b = self.berjalan.lock().unwrap_or_else(|e| e.into_inner());
            if b.is_some_and(|(_, mulai)| mulai.elapsed() < batas) {
                return false;
            }
            let g = self.generasi.fetch_add(1, Ordering::SeqCst) + 1;
            *b = Some((g, Instant::now()));
            g
        };
        let ini = self.clone();
        let mulai = std::thread::Builder::new().name("lega-drive".into()).spawn(move || {
            struct Lepas<'a>(&'a DrivePoller, u64);
            impl Drop for Lepas<'_> {
                fn drop(&mut self) {
                    let mut b = self.0.berjalan.lock().unwrap_or_else(|e| e.into_inner());
                    // Hanya melepas bila masih pembacaan ini; yang sudah ditinggalkan tidak menyentuh yang baru.
                    if b.is_some_and(|(g, _)| g == self.1) {
                        *b = None;
                    }
                }
            }
            let _lepas = Lepas(&ini, gen_saya);
            let daftar = ini.sumber.daftar();
            let masih_berlaku = ini.berjalan.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(g, _)| g == gen_saya);
            if masih_berlaku {
                ini.simpan(daftar);
            }
        });
        if mulai.is_err() {
            *self.berjalan.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return false;
        }
        true
    }

    fn simpan(&self, daftar: Vec<DriveInfo>) {
        let json = serde_json::to_value(&daftar).unwrap_or(serde_json::Value::Null);
        let berubah = {
            let mut h = self.hasil.lock().unwrap_or_else(|e| e.into_inner());
            let b = h.json.as_ref() != Some(&json);
            h.daftar = Some(Arc::new(daftar));
            h.seq += 1;
            h.json = Some(json.clone());
            b
        };
        self.cv.notify_all();
        if berubah {
            // Dipancarkan di luar kunci.
            self.em.emit(DRIVES_CHANGED, json);
        }
    }

    /// Daftar drive untuk perintah: hasil terakhir bila ada; bila belum ada, memulai pembacaan dan menunggu
    /// paling lama sebentar (drive yang macet tidak membuat perintah menggantung).
    pub fn daftar_atau_tunggu(self: &Arc<Self>) -> Result<Vec<DriveInfo>, AppError> {
        if let Some(d) = self.terakhir() {
            return Ok(d);
        }
        self.poll_sekali();
        self.tunggu_hasil(None)
    }

    /// Paksa pembacaan baru dan tunggu hasilnya (paling lama sebentar); bila lambat, kembalikan yang lama.
    pub fn segarkan(self: &Arc<Self>) -> Result<Vec<DriveInfo>, AppError> {
        let sebelum = self.versi();
        self.poll_sekali();
        match self.tunggu_hasil(Some(sebelum)) {
            Ok(d) => Ok(d),
            Err(e) => self.terakhir().ok_or(e),
        }
    }

    fn versi(&self) -> u64 {
        self.hasil.lock().unwrap_or_else(|e| e.into_inner()).seq
    }

    fn tunggu_hasil(&self, lebih_baru_dari: Option<u64>) -> Result<Vec<DriveInfo>, AppError> {
        let batas = Instant::now() + *self.tunggu.lock().unwrap_or_else(|e| e.into_inner());
        let mut g = self.hasil.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(d) = &g.daftar
                && lebih_baru_dari != Some(g.seq)
            {
                return Ok((**d).clone());
            }
            let sisa = batas.saturating_duration_since(Instant::now());
            if sisa.is_zero() {
                return Err(AppError::new("drive_lambat", "Daftar drive belum terbaca karena ada drive yang lambat menjawab. Coba lagi sebentar."));
            }
            g = self.cv.wait_timeout(g, sisa).unwrap_or_else(|e| e.into_inner()).0;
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
