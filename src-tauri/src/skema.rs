//! Skema URI `lega` untuk foto, PDF, video, dan audio. Menggantikan protokol aset Tauri (yang izinnya tidak bisa
//! dicabut): tiap permintaan melayani SATU file dan memeriksa ulang aturan yang sama dengan pratinjau.
//!
//! - Alamat: `convertFileSrc(path, "lega")` (di Windows `http://lega.localhost/<path dikodekan persen>`).
//! - Aturan: path harus node hidup di pohon pindaian atau tercatat di Riwayat (`izinkan_buka`), file biasa bukan tautan
//!   dan bukan hanya-online (`shell::jalur_aman_baca`), dan jenisnya foto/PDF/video/audio yang dikenal.
//! - Dukungan Range (video dan audio butuh): potongan paling banyak [`MAKS_POTONGAN`] per respons, dibaca per
//!   [`BUF`] byte. Tanpa Range, file sampai [`MAKS_UTUH`] dikirim utuh; yang lebih besar dijawab 206 potongan pertama.
//! - Selalu `X-Content-Type-Options: nosniff` dan `Cache-Control: no-store`.
//! - Dijalankan dari `spawn_blocking` (bukan thread UI).
//! - Tanpa header CORS (tidak ada `Access-Control-*`, apalagi wildcard): `<img>`, `<video>`, `<audio>`, dan `<iframe>`
//!   tanpa atribut `crossorigin` tidak membutuhkannya. Frontend tidak boleh memakai `crossorigin` atau `fetch()` ke skema ini
//!   (CSP `connect-src` juga tidak mengizinkannya).

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::state::AppState;

pub const NAMA_SKEMA: &str = "lega";
pub const MAKS_POTONGAN: u64 = 4 * 1024 * 1024;
pub const MAKS_UTUH: u64 = 32 * 1024 * 1024;
const BUF: usize = 1 << 20;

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

/// Header `Range: bytes=...` satu rentang. `Ok(None)` = header tidak dikenali atau banyak rentang (abaikan, layani
/// seperti tanpa Range); `Err(())` = rentang tidak terpenuhi (416). Hasil `(awal, akhir)` inklusif dan sudah dijepit ke ukuran.
/// Rentang yang diminta tidak bisa dipenuhi (416).
#[derive(Debug, PartialEq, Eq)]
pub struct RentangTakTerpenuhi;

pub fn parse_range(h: &str, size: u64) -> Result<Option<(u64, u64)>, RentangTakTerpenuhi> {
    let Some(r) = h.trim().strip_prefix("bytes=") else { return Ok(None) };
    if r.contains(',') {
        return Ok(None);
    }
    let Some((a, b)) = r.split_once('-') else { return Ok(None) };
    let (a, b) = (a.trim(), b.trim());
    if size == 0 {
        return Err(RentangTakTerpenuhi);
    }
    let (awal, akhir) = if a.is_empty() {
        let n: u64 = b.parse().map_err(|_| RentangTakTerpenuhi)?;
        if n == 0 {
            return Err(RentangTakTerpenuhi);
        }
        (size.saturating_sub(n), size - 1)
    } else {
        let awal: u64 = a.parse().map_err(|_| RentangTakTerpenuhi)?;
        let akhir = if b.is_empty() { size - 1 } else { b.parse::<u64>().map_err(|_| RentangTakTerpenuhi)?.min(size - 1) };
        (awal, akhir)
    };
    if awal >= size || awal > akhir {
        return Err(RentangTakTerpenuhi);
    }
    Ok(Some((awal, akhir)))
}

/// Layani satu permintaan. `uri_path` = path URI (dengan `/` di depan), `range` = nilai header Range bila ada.
pub fn layani(st: &AppState, uri_path: &str, range: Option<&str>) -> Respons {
    let Some(path) = dekode_persen(uri_path.trim_start_matches('/')) else { return galat(400, "Alamat tidak valid") };
    let p = match crate::commands::izinkan_buka(st, &path) {
        Ok(p) => p,
        Err(_) => return galat(403, "File ini tidak ada di hasil pindaian maupun Riwayat"),
    };
    let Some(mime) = mime_dari(&p) else { return galat(415, "Jenis file ini tidak dilayani") };
    if lega_core::shell::jalur_aman_baca(&p).is_err() {
        return galat(403, "File ini tidak boleh dibaca (bukan file biasa, tautan, atau hanya tersimpan online)");
    }
    // Buka dengan pemeriksaan jenis pegangan (GetFileType = disk): file yang ditukar jadi pipa atau perangkat setelah
    // pemeriksaan path ditolak.
    let Ok(mut f) = lega_core::preview::buka_file(&p) else { return galat(404, "File tidak bisa dibuka") };
    let Ok(md) = f.metadata() else { return galat(404, "File tidak bisa dibaca") };
    if !md.is_file() {
        return galat(403, "File ini tidak boleh dibaca");
    }
    let size = md.len();
    let (status, awal, panjang) = match range.map(|r| parse_range(r, size)) {
        Some(Err(RentangTakTerpenuhi)) => {
            let mut r = galat(416, "Rentang tidak terpenuhi");
            r.headers.push(("Content-Range", format!("bytes */{size}")));
            return r;
        }
        Some(Ok(Some((a, b)))) => (206, a, (b - a + 1).min(MAKS_POTONGAN)),
        _ if size <= MAKS_UTUH => (200, 0, size),
        _ => (206, 0, MAKS_POTONGAN),
    };
    if f.seek(SeekFrom::Start(awal)).is_err() {
        return galat(404, "File tidak bisa dibaca");
    }
    let mut body = Vec::with_capacity(panjang as usize);
    let mut sisa = panjang;
    let mut buf = vec![0u8; BUF.min(panjang.max(1) as usize)];
    while sisa > 0 {
        let mau = (sisa as usize).min(buf.len());
        match f.read(&mut buf[..mau]) {
            Ok(0) => break,
            Ok(n) => {
                body.extend_from_slice(&buf[..n]);
                sisa -= n as u64;
            }
            Err(_) => return galat(404, "File tidak bisa dibaca"),
        }
    }
    // Bacaan kurang dari yang dijanjikan (file menyusut, disk terputus): jangan mengaku mengirim seluruhnya.
    if body.len() as u64 != panjang {
        return galat(502, "File berubah saat dibaca. Coba lagi.");
    }
    let mut headers = vec![
        ("Content-Type", mime.to_string()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Accept-Ranges", "bytes".into()),
        ("Cache-Control", "no-store".into()),
        ("Content-Length", body.len().to_string()),
    ];
    if status == 206 && !body.is_empty() {
        headers.push(("Content-Range", format!("bytes {}-{}/{}", awal, awal + body.len() as u64 - 1, size)));
    }
    Respons { status, headers, body }
}
