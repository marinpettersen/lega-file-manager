//! Skema URI `lega` untuk foto, PDF, video, dan audio. Menggantikan protokol aset Tauri (yang izinnya tidak bisa
//! dicabut): tiap permintaan melayani SATU file dan memeriksa ulang aturan yang sama dengan pratinjau.
//!
//! - Alamat: `convertFileSrc(path, "lega")` (di Windows `http://lega.localhost/<path dikodekan persen>`).
//! - Aturan: path harus node HIDUP di pohon pindaian (seperti `preview`; Riwayat tidak cukup), file biasa bukan tautan
//!   dan bukan hanya-online (`shell::jalur_aman_baca`), jenisnya foto/PDF/video/audio yang dikenal, dan pegangan yang
//!   dibuka diperiksa lagi (`preview::buka_file`: tanpa mengikuti tautan akhir, file disk, bukan folder).
//! - **Tanpa Range** (foto, PDF, dan media tanpa header Range): selalu 200 dengan seluruh isi, sampai [`MAKS_UTUH`];
//!   di atasnya 413. Tidak pernah 206 tanpa header Range yang sah. Header Range yang rusak diabaikan (RFC 9110 §14.2);
//!   yang sah tetapi tidak terpenuhi dijawab 416.
//! - **Plafon [`MAKS_UTUH`] = 32 MiB**: seluruh isi dikumpulkan ke satu `Vec` di memori (respons Tauri tidak bisa dialirkan).
//!   `commands::preview` mengganti foto dan PDF di atas plafon menjadi `Meta` dengan keterangan, sehingga UI tidak pernah
//!   memintanya.
//! - **Slot per drive** ([`Pembatas`]): semua akses disk (pemeriksaan path, pembukaan, pembacaan) berjalan di thread sendiri
//!   yang memegang slot milik drive itu, paling banyak [`Batas::per_drive`] = 2 per drive. Slot diambil SEBELUM disk
//!   disentuh, jadi drive yang mati hanya menghabiskan slotnya sendiri.
//! - **Batas waktu:** permintaan menunggu slot paling lama [`Batas::tunggu`] = 10 detik, lalu pembacaannya paling lama
//!   [`Batas::baca`] = 20 detik; lewat itu dijawab 503 dan pembacaannya ditinggalkan (thread dan slotnya tertahan sampai drive
//!   menjawab). Bila semua slot satu drive dipegang pembacaan yang sudah ditinggalkan, permintaan berikutnya ditolak seketika.
//!   Yang menunggu slot dibatasi [`Batas::antre`] = 64 per drive. Jadi thread blocking yang terpakai untuk satu drive mati
//!   paling banyak 66 dan kembali dalam 30 detik; thread pembaca yang tertahan paling banyak 2 per drive.
//! - **Batas memori:** isi yang sedang dikumpulkan paling banyak [`Batas::memori`] = 128 MiB untuk semua drive bersama, di bawah
//!   anggaran 400 MB (P-3). Memori itu dipegang permintaan, bukan thread pembaca, sehingga ikut dilepas saat batas waktunya
//!   habis. Di luar itu tiap pembacaan memegang satu potongan [`POTONGAN_BACA`] = 256 KiB di thread pembaca (juga saat macet)
//!   dan satu di permintaannya: paling banyak 1 MiB per drive, 26 MiB untuk 26 huruf. Total paling banyak 154 MiB, tidak
//!   termasuk isi yang sudah diserahkan ke WebView.
//! - **Range hanya untuk video dan audio** (jenis yang memang butuh): potongan paling banyak [`MAKS_POTONGAN`] (4 MiB),
//!   `Accept-Ranges: bytes` hanya untuk keduanya (foto dan PDF `none`). Elemen media di WebView2 (Chromium) selalu
//!   memulai dengan `Range: bytes=0-`, yang dijawab 206 potongan pertama, jadi file video/audio sebesar apa pun bisa
//!   mulai diputar. Permintaan media TANPA Range pada file di atas plafon dijawab 413 (tidak ada cara jujur mengirim
//!   200 untuk file sebesar itu tanpa memuat seluruhnya); klien Chromium tidak pernah melakukannya.
//! - Tiap potongan dibaca dengan `read_exact`; bacaan yang kurang = 502, tidak pernah mengaku utuh.
//! - Selalu `X-Content-Type-Options: nosniff` dan `Cache-Control: no-store`.
//! - Tanpa header CORS (tidak ada `Access-Control-*`, apalagi wildcard): `<img>`, `<video>`, `<audio>`, dan `<iframe>`
//!   tanpa atribut `crossorigin` tidak membutuhkannya. Frontend tidak boleh memakai `crossorigin` atau `fetch()` ke skema
//!   ini (CSP `connect-src` juga tidak mengizinkannya).
//! - Dijalankan dari `spawn_blocking` (bukan thread UI) dan SELALU menjawab: panik atau gagal membangun respons
//!   menjadi 500 ([`jawab_aman`], [`ke_http`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::state::AppState;

pub const NAMA_SKEMA: &str = "lega";
pub const MAKS_POTONGAN: u64 = 4 * 1024 * 1024;
pub const MAKS_UTUH: u64 = 32 * 1024 * 1024;
/// Potongan yang dipegang thread pembaca sebelum diserahkan ke permintaan.
pub const POTONGAN_BACA: u64 = 256 * 1024;

pub struct Respons {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

fn galat(status: u16, pesan: &str) -> Respons {
    Respons {
        status,
        headers: vec![
            ("Content-Type", "text/plain; charset=utf-8".into()),
            ("X-Content-Type-Options", "nosniff".into()),
            ("Cache-Control", "no-store".into()),
        ],
        body: pesan.as_bytes().to_vec(),
    }
}

/// 503 saat aplikasi belum selesai menyiapkan state.
pub fn belum_siap() -> Respons {
    galat(503, "Lega belum siap")
}

fn drive_tidak_menjawab() -> Respons {
    galat(503, "Drive ini tidak menjawab. Periksa sambungannya, lalu coba lagi.")
}

fn terlalu_banyak() -> Respons {
    galat(503, "Terlalu banyak file yang sedang dibaca. Coba lagi sebentar.")
}

#[derive(Debug, Clone, Copy)]
pub struct Batas {
    /// Pembacaan bersamaan per drive (termasuk yang sudah ditinggalkan tetapi belum kembali).
    pub per_drive: usize,
    /// Permintaan yang boleh menunggu slot per drive; lebih dari itu dijawab 503 seketika.
    pub antre: usize,
    /// Byte isi yang boleh dikumpulkan bersamaan oleh semua permintaan. Harus >= [`MAKS_UTUH`].
    pub memori: u64,
    /// Lama menunggu slot.
    pub tunggu: Duration,
    /// Lama seluruh pembacaan sesudah slot didapat.
    pub baca: Duration,
}

pub const BATAS: Batas =
    Batas { per_drive: 2, antre: 64, memori: 4 * MAKS_UTUH, tunggu: Duration::from_secs(10), baca: Duration::from_secs(20) };

#[derive(Default)]
struct SlotDrive {
    /// Pembacaan yang belum kembali: (nomor, waktu mulai).
    pembaca: Vec<(u64, Instant)>,
    menunggu: usize,
}

#[derive(Default)]
struct IsiPembatas {
    /// Menurut bagian pertama `jalur::kunci` (`"c:"` atau `"\\\\server\\share"`); drive yang menganggur dibuang.
    drives: HashMap<String, SlotDrive>,
    nomor: u64,
    memori: u64,
    /// Puncak sejak dibuat (untuk test): pembacaan bersamaan di satu drive, dan memori.
    puncak: usize,
    puncak_memori: u64,
}

impl IsiPembatas {
    fn buang_bila_menganggur(&mut self, drive: &str) {
        if self.drives.get(drive).is_some_and(|d| d.pembaca.is_empty() && d.menunggu == 0) {
            self.drives.remove(drive);
        }
    }
}

/// Slot baca per drive dan jatah memori bersama. `<img>` tidak pernah mengulang setelah 503 dan layar Duplikat memuat banyak
/// foto sekaligus, jadi permintaan yang tidak kebagian menunggu giliran lebih dulu (tanpa memegang buffer).
pub struct Pembatas {
    m: Mutex<IsiPembatas>,
    cv: Condvar,
    batas: Batas,
}

/// Satu slot baca; dipegang thread pembaca dan dilepas di `Drop` (juga saat panik).
pub struct Izin {
    p: Arc<Pembatas>,
    drive: String,
    nomor: u64,
}

impl Drop for Izin {
    fn drop(&mut self) {
        let mut g = self.p.kunci();
        if let Some(d) = g.drives.get_mut(&self.drive) {
            d.pembaca.retain(|(n, _)| *n != self.nomor);
        }
        g.buang_bila_menganggur(&self.drive);
        self.p.cv.notify_all();
    }
}

/// Jatah memori satu permintaan.
struct IzinMemori<'a>(&'a Pembatas, u64);

impl Drop for IzinMemori<'_> {
    fn drop(&mut self) {
        self.0.kunci().memori -= self.1;
        self.0.cv.notify_all();
    }
}

impl Pembatas {
    pub fn baru(batas: Batas) -> Arc<Pembatas> {
        Arc::new(Pembatas { m: Mutex::default(), cv: Condvar::new(), batas })
    }

    fn kunci(&self) -> MutexGuard<'_, IsiPembatas> {
        self.m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ambil slot baca untuk `drive`, menunggu paling lama `batas.tunggu`. `Err` = respons 503.
    pub fn ambil(self: &Arc<Self>, drive: &str) -> Result<Izin, Respons> {
        let akhir = Instant::now() + self.batas.tunggu;
        let mut g = self.kunci();
        let mut mengantre = false;
        let hasil = loop {
            let d = g.drives.entry(drive.to_string()).or_default();
            if d.pembaca.len() < self.batas.per_drive {
                break Ok(());
            }
            // Pembacaan setua `batas.baca` sudah ditinggalkan permintaannya: drive ini macet, menunggu tidak ada gunanya.
            if d.pembaca.iter().all(|(_, t)| t.elapsed() >= self.batas.baca) {
                break Err(drive_tidak_menjawab());
            }
            let sisa = akhir.saturating_duration_since(Instant::now());
            if sisa.is_zero() || (!mengantre && d.menunggu >= self.batas.antre) {
                break Err(terlalu_banyak());
            }
            if !mengantre {
                mengantre = true;
                d.menunggu += 1;
            }
            g = self.cv.wait_timeout(g, sisa).unwrap_or_else(|e| e.into_inner()).0;
        };
        let isi = &mut *g;
        let d = isi.drives.entry(drive.to_string()).or_default();
        if mengantre {
            d.menunggu -= 1;
        }
        if let Err(r) = hasil {
            isi.buang_bila_menganggur(drive);
            return Err(r);
        }
        isi.nomor += 1;
        let nomor = isi.nomor;
        d.pembaca.push((nomor, Instant::now()));
        isi.puncak = isi.puncak.max(d.pembaca.len());
        Ok(Izin { p: self.clone(), drive: drive.to_string(), nomor })
    }

    /// Ambil jatah memori `n` byte, menunggu sampai `akhir`; `None` bila habis waktu.
    fn ambil_memori(&self, n: u64, akhir: Instant) -> Option<IzinMemori<'_>> {
        let mut g = self.kunci();
        while g.memori + n > self.batas.memori {
            let sisa = akhir.saturating_duration_since(Instant::now());
            if sisa.is_zero() {
                return None;
            }
            g = self.cv.wait_timeout(g, sisa).unwrap_or_else(|e| e.into_inner()).0;
        }
        g.memori += n;
        g.puncak_memori = g.puncak_memori.max(g.memori);
        Some(IzinMemori(self, n))
    }

    /// Pembacaan di `drive` yang belum kembali.
    pub fn pembaca(&self, drive: &str) -> usize {
        self.kunci().drives.get(drive).map_or(0, |d| d.pembaca.len())
    }

    /// Permintaan yang sedang menunggu slot di `drive`.
    pub fn menunggu(&self, drive: &str) -> usize {
        self.kunci().drives.get(drive).map_or(0, |d| d.menunggu)
    }

    /// Byte jatah memori yang sedang dipakai.
    pub fn memori(&self) -> u64 {
        self.kunci().memori
    }

    /// Pembacaan bersamaan tertinggi di satu drive (untuk test).
    pub fn puncak(&self) -> usize {
        self.kunci().puncak
    }

    /// Jatah memori tertinggi yang pernah dipakai (untuk test).
    pub fn puncak_memori(&self) -> u64 {
        self.kunci().puncak_memori
    }
}

static PEMBATAS: LazyLock<Arc<Pembatas>> = LazyLock::new(|| Pembatas::baru(BATAS));

pub trait BacaCari: Read + Seek {}
impl<T: Read + Seek> BacaCari for T {}

/// File yang sudah diperiksa dan terbuka.
pub struct Terbuka {
    pub size: u64,
    pub isi: Box<dyn BacaCari>,
}

/// Memeriksa dan membuka satu file (diganti di test). Semua akses disk sebelum pembacaan ada di sini.
pub type Pembuka = Arc<dyn Fn(&Path) -> Result<Terbuka, Respons> + Send + Sync>;

pub fn buka_nyata(p: &Path) -> Result<Terbuka, Respons> {
    if lega_core::shell::jalur_aman_baca(p).is_err() {
        return Err(galat(403, "File ini tidak boleh dibaca (bukan file biasa, tautan, atau hanya tersimpan online)"));
    }
    // Pegangan dibuka dan diperiksa pada pegangan itu sendiri (tanpa mengikuti tautan akhir, file disk, bukan folder).
    let Ok(f) = lega_core::preview::buka_file(p) else { return Err(galat(403, "File ini tidak boleh dibaca")) };
    let Ok(md) = f.metadata() else { return Err(galat(404, "File tidak bisa dibaca")) };
    if !md.is_file() {
        return Err(galat(403, "File ini tidak boleh dibaca"));
    }
    Ok(Terbuka { size: md.len(), isi: Box::new(f) })
}

/// MIME menurut ekstensi, hanya untuk jenis yang boleh dilayani.
pub fn mime_dari(p: &Path) -> Option<&'static str> {
    let e = p.extension()?.to_string_lossy().to_lowercase();
    Some(match e.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        _ => return None,
    })
}

fn jenis_media(mime: &str) -> bool {
    mime.starts_with("video/") || mime.starts_with("audio/")
}

/// Dekode persen (UTF-8). `None` bila rusak.
pub fn dekode_persen(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Rentang yang diminta sah tetapi tidak bisa dipenuhi (416).
#[derive(Debug, PartialEq, Eq)]
pub struct RentangTakTerpenuhi;

/// Header `Range: bytes=...` satu rentang. `Ok(None)` = header diabaikan (bukan `bytes`, banyak rentang, atau sintaks
/// rusak, RFC 9110 §14.2); `Err` = sah tetapi tidak terpenuhi (416). Hasil `(awal, akhir)` inklusif dan dijepit ke ukuran.
pub fn parse_range(h: &str, size: u64) -> Result<Option<(u64, u64)>, RentangTakTerpenuhi> {
    let Some(r) = h.trim().strip_prefix("bytes=") else { return Ok(None) };
    if r.contains(',') {
        return Ok(None);
    }
    let Some((a, b)) = r.split_once('-') else { return Ok(None) };
    let (a, b) = (a.trim(), b.trim());
    let angka = |t: &str| -> Option<u64> { (!t.is_empty() && t.bytes().all(|c| c.is_ascii_digit())).then(|| t.parse().ok()).flatten() };
    let (awal, akhir) = if a.is_empty() {
        // Sufiks: `-N`.
        let Some(n) = angka(b) else { return Ok(None) };
        if n == 0 || size == 0 {
            return Err(RentangTakTerpenuhi);
        }
        (size.saturating_sub(n), size - 1)
    } else {
        let Some(awal) = angka(a) else { return Ok(None) };
        let akhir = if b.is_empty() {
            None
        } else {
            match angka(b) {
                Some(x) if x >= awal => Some(x),
                _ => return Ok(None), // akhir < awal atau bukan angka: sintaks rusak, abaikan
            }
        };
        if size == 0 || awal >= size {
            return Err(RentangTakTerpenuhi);
        }
        (awal, akhir.map_or(size - 1, |x| x.min(size - 1)))
    };
    Ok(Some((awal, akhir)))
}

/// Layani satu permintaan. `uri_path` = path URI (dengan `/` di depan), `range` = nilai header Range bila ada.
pub fn layani(st: &AppState, uri_path: &str, range: Option<&str>) -> Respons {
    let buka: Pembuka = Arc::new(buka_nyata);
    layani_dengan(&PEMBATAS, &buka, st, uri_path, range)
}

pub fn layani_dengan(pembatas: &Arc<Pembatas>, buka: &Pembuka, st: &AppState, uri_path: &str, range: Option<&str>) -> Respons {
    let Some(path) = dekode_persen(uri_path.trim_start_matches('/')) else { return galat(400, "Alamat tidak valid") };
    // Hanya node hidup di pohon pindaian (seperti `preview`). Sampai di sini semuanya di memori.
    let p = match st.selesaikan(&[path]) {
        Ok(mut v) if !v[0].is_dir && !v[0].link => v.remove(0).path,
        _ => return galat(403, "File ini tidak ada di hasil pindaian"),
    };
    let Some(mime) = mime_dari(&p) else { return galat(415, "Jenis file ini tidak dilayani") };
    let drive = crate::jalur::kunci(&p).into_iter().next().unwrap_or_default();
    let izin = match pembatas.ambil(&drive) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let akhir = Instant::now() + pembatas.batas.baca;
    // Kapasitas 0: pembaca memegang paling banyak satu potongan, dan berhenti begitu permintaan ini berakhir.
    let (tx, rx) = mpsc::sync_channel(0);
    let (buka, range) = (buka.clone(), range.map(String::from));
    let media = jenis_media(mime);
    let mulai = std::thread::Builder::new().name("lega-skema".into()).spawn(move || {
        // Slot dilepas di akhir thread, juga bila pembacaan panik.
        let _izin = izin;
        if let Err(r) = baca_file(&p, &buka, range.as_deref().filter(|_| media), &tx) {
            let _ = tx.send(Err(r));
        }
    });
    if mulai.is_err() {
        return galat(503, "Pembacaan file tidak bisa dimulai. Coba lagi.");
    }
    kumpulkan(pembatas, &rx, akhir, mime).unwrap_or_else(|r| r)
}

/// Dari thread pembaca ke permintaan.
enum Pesan {
    Kepala { status: u16, awal: u64, panjang: u64, size: u64 },
    Potongan(Vec<u8>),
}

/// Sisi disk: buka file, tentukan bagian yang dikirim, lalu kirim per potongan. `range` hanya untuk video dan audio.
fn baca_file(p: &Path, buka: &Pembuka, range: Option<&str>, tx: &SyncSender<Result<Pesan, Respons>>) -> Result<(), Respons> {
    let Terbuka { size, mut isi } = buka(p)?;
    let (status, awal, panjang) = match range.map(|r| parse_range(r, size)) {
        Some(Err(RentangTakTerpenuhi)) => {
            let mut r = galat(416, "Rentang tidak terpenuhi");
            r.headers.push(("Content-Range", format!("bytes */{size}")));
            return Err(r);
        }
        Some(Ok(Some((a, b)))) => (206, a, (b - a + 1).min(MAKS_POTONGAN)),
        _ if size <= MAKS_UTUH => (200, 0, size),
        _ => return Err(galat(413, "File ini terlalu besar untuk dimuat utuh")),
    };
    if isi.seek(SeekFrom::Start(awal)).is_err() {
        return Err(galat(404, "File tidak bisa dibaca"));
    }
    if tx.send(Ok(Pesan::Kepala { status, awal, panjang, size })).is_err() {
        return Ok(()); // permintaannya sudah berakhir
    }
    let mut sisa = panjang;
    while sisa > 0 {
        let mut b = vec![0u8; sisa.min(POTONGAN_BACA) as usize];
        // Gagal atau kurang = 502, bukan respons utuh palsu.
        if isi.read_exact(&mut b).is_err() {
            return Err(galat(502, "File berubah saat dibaca. Coba lagi."));
        }
        sisa -= b.len() as u64;
        if tx.send(Ok(Pesan::Potongan(b))).is_err() {
            return Ok(());
        }
    }
    Ok(())
}

/// Sisi permintaan: kumpulkan potongan sampai lengkap atau `akhir` lewat. Tidak menyentuh disk.
fn kumpulkan(pembatas: &Pembatas, rx: &mpsc::Receiver<Result<Pesan, Respons>>, akhir: Instant, mime: &str) -> Result<Respons, Respons> {
    let terima = || match rx.recv_timeout(akhir.saturating_duration_since(Instant::now())) {
        Ok(r) => r,
        Err(RecvTimeoutError::Timeout) => Err(drive_tidak_menjawab()),
        Err(RecvTimeoutError::Disconnected) => Err(galat(500, "Terjadi kesalahan tak terduga")), // pembaca panik
    };
    let Pesan::Kepala { status, awal, panjang, size } = terima()? else { return Err(galat(500, "Terjadi kesalahan tak terduga")) };
    // Buffer baru dialokasikan sesudah jatah memorinya didapat.
    let _memori = pembatas.ambil_memori(panjang, akhir).ok_or_else(terlalu_banyak)?;
    let mut body = Vec::with_capacity(panjang as usize);
    while (body.len() as u64) < panjang {
        if let Pesan::Potongan(b) = terima()? {
            body.extend_from_slice(&b);
        }
    }
    let mut headers = vec![
        ("Content-Type", mime.to_string()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Accept-Ranges", if jenis_media(mime) { "bytes" } else { "none" }.into()),
        ("Cache-Control", "no-store".into()),
        ("Content-Length", body.len().to_string()),
    ];
    if status == 206 && !body.is_empty() {
        headers.push(("Content-Range", format!("bytes {}-{}/{}", awal, awal + body.len() as u64 - 1, size)));
    }
    Ok(Respons { status, headers, body })
}

/// Jalankan `f`; panik menjadi 500 (skema harus selalu menjawab).
pub fn jawab_aman(f: impl FnOnce() -> Respons) -> Respons {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| galat(500, "Terjadi kesalahan tak terduga"))
}

/// `Respons` ke respons HTTP Tauri. Header yang tidak sah atau kegagalan membangun menjadi 500 polos, tidak pernah
/// tanpa jawaban.
pub fn ke_http(r: Respons) -> tauri::http::Response<Cow<'static, [u8]>> {
    let mut b = tauri::http::Response::builder().status(r.status);
    for (k, v) in r.headers {
        b = b.header(k, v);
    }
    b.body(Cow::Owned(r.body)).unwrap_or_else(|_| {
        let mut gagal = tauri::http::Response::new(Cow::Borrowed(&b"Terjadi kesalahan tak terduga"[..]));
        *gagal.status_mut() = tauri::http::StatusCode::INTERNAL_SERVER_ERROR;
        gagal
    })
}
