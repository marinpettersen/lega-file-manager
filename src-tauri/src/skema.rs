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
//! - **Plafon [`MAKS_UTUH`] = 32 MiB**: seluruh isi dibaca ke satu `Vec` di memori (respons Tauri tidak bisa dialirkan),
//!   dan paling banyak [`MAKS_BERSAMAAN`] = 4 pembacaan berjalan sekaligus (sisanya menunggu giliran sampai [`TUNGGU_SLOT`] = 10 detik tanpa memegang buffer, baru 503), jadi puncak sementaranya
//!   ~128 MiB, jauh di bawah anggaran 400 MB (P-3) yang juga dipakai pohon pindaian. `commands::preview` mengganti foto
//!   dan PDF di atas plafon menjadi `Meta` dengan keterangan, sehingga UI tidak pernah memintanya.
//! - **Range hanya untuk video dan audio** (jenis yang memang butuh): potongan paling banyak [`MAKS_POTONGAN`] (4 MiB),
//!   `Accept-Ranges: bytes` hanya untuk keduanya (foto dan PDF `none`). Elemen media di WebView2 (Chromium) selalu
//!   memulai dengan `Range: bytes=0-`, yang dijawab 206 potongan pertama, jadi file video/audio sebesar apa pun bisa
//!   mulai diputar. Permintaan media TANPA Range pada file di atas plafon dijawab 413 (tidak ada cara jujur mengirim
//!   200 untuk file sebesar itu tanpa memuat seluruhnya); klien Chromium tidak pernah melakukannya.
//! - Isi dibaca langsung ke `Vec` tujuan (`read_exact`); bacaan yang kurang = 502, tidak pernah mengaku utuh.
//! - Selalu `X-Content-Type-Options: nosniff` dan `Cache-Control: no-store`.
//! - Tanpa header CORS (tidak ada `Access-Control-*`, apalagi wildcard): `<img>`, `<video>`, `<audio>`, dan `<iframe>`
//!   tanpa atribut `crossorigin` tidak membutuhkannya. Frontend tidak boleh memakai `crossorigin` atau `fetch()` ke skema
//!   ini (CSP `connect-src` juga tidak mengizinkannya).
//! - Dijalankan dari `spawn_blocking` (bukan thread UI) dan SELALU menjawab: panik atau gagal membangun respons
//!   menjadi 500 ([`jawab_aman`], [`ke_http`]).

use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::state::AppState;

pub const NAMA_SKEMA: &str = "lega";
pub const MAKS_POTONGAN: u64 = 4 * 1024 * 1024;
pub const MAKS_UTUH: u64 = 32 * 1024 * 1024;
pub const MAKS_BERSAMAAN: usize = 4;
/// Lama sebuah permintaan menunggu slot sebelum dijawab 503.
pub const TUNGGU_SLOT: Duration = Duration::from_secs(10);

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

/// Pembatas jumlah pembacaan yang berjalan bersamaan. Permintaan yang tidak kebagian menunggu giliran (tanpa memegang
/// buffer) sampai batas waktu, karena `<img>` tidak pernah mengulang setelah 503 dan layar Duplikat memuat banyak foto
/// sekaligus.
pub struct Pembatas {
    /// (sedang membaca, puncak sejak dibuat)
    m: Mutex<(usize, usize)>,
    cv: Condvar,
    maks: usize,
}

pub struct Izin<'a>(&'a Pembatas);

impl Drop for Izin<'_> {
    fn drop(&mut self) {
        self.0.m.lock().unwrap_or_else(|e| e.into_inner()).0 -= 1;
        self.0.cv.notify_one();
    }
}

impl Pembatas {
    pub const fn baru(maks: usize) -> Pembatas {
        Pembatas { m: Mutex::new((0, 0)), cv: Condvar::new(), maks }
    }

    /// Tunggu slot paling lama `batas`; `None` bila habis waktu.
    pub fn ambil_tunggu(&self, batas: Duration) -> Option<Izin<'_>> {
        let akhir = Instant::now() + batas;
        let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
        while g.0 >= self.maks {
            let sisa = akhir.saturating_duration_since(Instant::now());
            if sisa.is_zero() {
                return None;
            }
            g = self.cv.wait_timeout(g, sisa).unwrap_or_else(|e| e.into_inner()).0;
        }
        g.0 += 1;
        g.1 = g.1.max(g.0);
        Some(Izin(self))
    }

    /// Jumlah pembacaan bersamaan tertinggi yang pernah terjadi (untuk test).
    pub fn puncak(&self) -> usize {
        self.m.lock().unwrap_or_else(|e| e.into_inner()).1
    }
}

static PEMBATAS: Pembatas = Pembatas::baru(MAKS_BERSAMAAN);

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
    layani_dengan(&PEMBATAS, TUNGGU_SLOT, st, uri_path, range)
}

pub fn layani_dengan(pembatas: &Pembatas, tunggu: Duration, st: &AppState, uri_path: &str, range: Option<&str>) -> Respons {
    let Some(path) = dekode_persen(uri_path.trim_start_matches('/')) else { return galat(400, "Alamat tidak valid") };
    // Hanya node hidup di pohon pindaian (seperti `preview`).
    let p = match st.selesaikan(&[path]) {
        Ok(mut v) if !v[0].is_dir && !v[0].link => v.remove(0).path,
        _ => return galat(403, "File ini tidak ada di hasil pindaian"),
    };
    let Some(mime) = mime_dari(&p) else { return galat(415, "Jenis file ini tidak dilayani") };
    if lega_core::shell::jalur_aman_baca(&p).is_err() {
        return galat(403, "File ini tidak boleh dibaca (bukan file biasa, tautan, atau hanya tersimpan online)");
    }
    // Menunggu giliran TANPA buffer; buffer baru dialokasikan sesudah slot didapat.
    let Some(_izin) = pembatas.ambil_tunggu(tunggu) else { return galat(503, "Terlalu banyak file yang sedang dibaca. Coba lagi sebentar.") };
    // Pegangan dibuka dan diperiksa pada pegangan itu sendiri (tanpa mengikuti tautan akhir, file disk, bukan folder).
    let Ok(mut f) = lega_core::preview::buka_file(&p) else { return galat(403, "File ini tidak boleh dibaca") };
    let Ok(md) = f.metadata() else { return galat(404, "File tidak bisa dibaca") };
    if !md.is_file() {
        return galat(403, "File ini tidak boleh dibaca");
    }
    let size = md.len();
    let media = jenis_media(mime);
    // Range hanya berlaku untuk video dan audio; untuk jenis lain diabaikan.
    let (status, awal, panjang) = match range.map(|r| parse_range(r, size)).filter(|_| media) {
        Some(Err(RentangTakTerpenuhi)) => {
            let mut r = galat(416, "Rentang tidak terpenuhi");
            r.headers.push(("Content-Range", format!("bytes */{size}")));
            return r;
        }
        Some(Ok(Some((a, b)))) => (206, a, (b - a + 1).min(MAKS_POTONGAN)),
        _ if size <= MAKS_UTUH => (200, 0, size),
        _ => return galat(413, "File ini terlalu besar untuk dimuat utuh"),
    };
    if f.seek(SeekFrom::Start(awal)).is_err() {
        return galat(404, "File tidak bisa dibaca");
    }
    // Langsung ke tujuan; gagal atau kurang = 502, bukan respons utuh palsu.
    let mut body = vec![0u8; panjang as usize];
    if f.read_exact(&mut body).is_err() {
        return galat(502, "File berubah saat dibaca. Coba lagi.");
    }
    let mut headers = vec![
        ("Content-Type", mime.to_string()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Accept-Ranges", if media { "bytes" } else { "none" }.into()),
        ("Cache-Control", "no-store".into()),
        ("Content-Length", body.len().to_string()),
    ];
    if status == 206 && !body.is_empty() {
        headers.push(("Content-Range", format!("bytes {}-{}/{}", awal, awal + body.len() as u64 - 1, size)));
    }
    Respons { status, headers, body }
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
