//! Path dari frontend tidak tepercaya. Di sini path dinormalkan secara leksikal (tanpa menyentuh disk) dan
//! dibandingkan seperti Windows: tanpa membedakan huruf besar-kecil.

use std::path::{Component, Path, PathBuf, Prefix};

use crate::error::AppError;

/// Bagian-bagian path: awalan drive/UNC lalu nama komponen, dengan huruf asli. `RootDir` dilewati.
/// Awalan `\\?\` disamakan dengan bentuk biasa.
pub fn bagian(p: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for c in p.components() {
        match c {
            Component::Prefix(pr) => out.push(match pr.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", (d as char).to_ascii_uppercase()),
                Prefix::UNC(s, h) | Prefix::VerbatimUNC(s, h) => format!("\\\\{}\\{}", s.to_string_lossy(), h.to_string_lossy()),
                Prefix::Verbatim(v) => format!("\\\\?\\{}", v.to_string_lossy()),
                Prefix::DeviceNS(v) => format!("\\\\.\\{}", v.to_string_lossy()),
            }),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => out.push("..".to_string()),
            Component::Normal(n) => out.push(n.to_string_lossy().into_owned()),
        }
    }
    out
}

/// Kunci perbandingan: `bagian` dalam huruf kecil.
pub fn kunci(p: &Path) -> Vec<String> {
    bagian(p).into_iter().map(|b| b.to_lowercase()).collect()
}

/// `k` sama dengan atau berada di bawah `akar`.
pub fn di_bawah_atau_sama(k: &[String], akar: &[String]) -> bool {
    k.len() >= akar.len() && k[..akar.len()] == *akar
}

/// `k` berada di bawah `akar` dan bukan `akar` itu sendiri.
pub fn di_bawah_ketat(k: &[String], akar: &[String]) -> bool {
    k.len() > akar.len() && k[..akar.len()] == *akar
}

/// Terima path dari frontend: absolut berawalan huruf drive (atau UNC), tanpa `.`/`..`, tanpa awalan `\\.\`
/// atau `\\?\` selain bentuk drive/UNC. Hasilnya path biasa (tanpa `\\?\`), tanpa pemisah di ujung.
pub fn dari_frontend(teks: &str) -> Result<PathBuf, AppError> {
    // Tidak dipangkas: Windows membolehkan nama berakhiran spasi Unicode, dan memangkasnya menunjuk item lain.
    let t = teks;
    if t.trim().is_empty() {
        return Err(AppError::path_tidak_valid("kosong"));
    }
    if t.contains('\0') {
        return Err(AppError::path_tidak_valid("berisi karakter terlarang"));
    }
    let p = PathBuf::from(t.replace('/', "\\"));
    let mut it = p.components();
    let awal = it.next();
    let biasa = match awal {
        Some(Component::Prefix(pr)) => matches!(pr.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_) | Prefix::UNC(..) | Prefix::VerbatimUNC(..)),
        _ => false,
    };
    if !biasa || !matches!(it.next(), Some(Component::RootDir)) {
        return Err(AppError::path_tidak_valid("harus path lengkap, misalnya D:\\Folder"));
    }
    // `Path::components` membuang `.` di tengah path, jadi segmen diperiksa pada teks mentah.
    if t.split(['\\', '/']).any(|seg| seg == "." || seg == "..") {
        return Err(AppError::path_tidak_valid("tidak boleh memuat . atau .."));
    }
    // Susun ulang dari komponen: membuang pemisah ganda dan di ujung, dan awalan \\?\ pada drive.
    let mut out = PathBuf::new();
    for (i, c) in p.components().enumerate() {
        match c {
            Component::Prefix(pr) => match pr.kind() {
                Prefix::VerbatimDisk(d) => out.push(format!("{}:", d as char)),
                Prefix::VerbatimUNC(s, h) | Prefix::UNC(s, h) => {
                    out.push(format!("\\\\{}\\{}", s.to_string_lossy(), h.to_string_lossy()));
                }
                _ => out.push(c.as_os_str()),
            },
            Component::RootDir => out.push("\\"),
            Component::Normal(n) => out.push(n),
            _ => {
                let _ = i;
            }
        }
    }
    Ok(out)
}

/// Root drive dalam bentuk `X:\` bila `teks` memang root drive; selain itu `None`.
pub fn root_drive(teks: &str) -> Option<PathBuf> {
    let t = teks.trim();
    let b = t.as_bytes();
    let ok = (b.len() == 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) && b[0].is_ascii_alphabetic();
    ok.then(|| PathBuf::from(format!("{}:\\", (b[0] as char).to_ascii_uppercase())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows membolehkan nama berakhiran spasi Unicode; membuangnya menunjuk item lain (R-28).
    #[test]
    fn r28_spasi_unicode_di_ujung_nama_tidak_dibuang() {
        for c in ['\u{a0}', '\u{3000}'] {
            let teks = format!("D:\\Foto{c}");
            assert_ne!(kunci(&dari_frontend(&teks).unwrap()), kunci(Path::new("D:\\Foto")));
        }
        assert!(dari_frontend("  ").is_err());
    }
}
