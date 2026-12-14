//! Area terlindungi (R-12): penjaga di backend yang ditanyai oleh hapus, pindah, dan
//! File Besar sebelum menyentuh sebuah path. Daftar ini adalah batas minimum; menambah
//! boleh, mengurangi harus lewat perubahan SPEC.
//!
//! Perbandingan per komponen, tanpa membedakan huruf besar/kecil, dan dinormalkan secara
//! leksikal saja (tidak pernah menyentuh disk): `/` menjadi `\`, `.` dan separator ganda
//! dibuang, `..` dihitung terhadap komponen sebelumnya. Awalan `\\?\` diterima.
//! Path yang tidak bisa diurai (relatif, `D:foo`, `\\.\`, `\\?\Volume{..}`) dianggap
//! terlindungi: lebih baik menolak daripada keliru melepas.

use std::path::{Path, PathBuf};

/// Konteks mesin ini. Di test diisi tangan supaya tidak menyentuh drive nyata.
#[derive(Debug, Clone)]
pub struct ProtectCtx {
    /// Root drive sistem, mis. `C:\`.
    pub system_drive: PathBuf,
    /// `%SystemRoot%`, mis. `C:\Windows`.
    pub system_root: PathBuf,
    /// Profil pengguna yang sedang login, mis. `C:\Users\Saya`.
    pub current_user_profile: PathBuf,
    /// Folder induk profil, mis. `C:\Users`.
    pub users_dir: PathBuf,
}

impl ProtectCtx {
    /// Baca `%SystemDrive%`, `%SystemRoot%`, dan `%USERPROFILE%`. Folder pengguna adalah
    /// induk `USERPROFILE`, atau `<SystemDrive>\Users` bila tidak ada.
    pub fn from_env() -> ProtectCtx {
        let mut drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        if !drive.ends_with(['\\', '/']) {
            drive.push('\\');
        }
        let system_drive = PathBuf::from(drive);
        let system_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| system_drive.join("Windows"));
        // Tanpa USERPROFILE profil kosong: tidak ada yang dikecualikan, semua profil terlindungi.
        let current_user_profile = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        let users_dir = current_user_profile
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| system_drive.join("Users"));
        ProtectCtx { system_drive, system_root, current_user_profile, users_dir }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Prefix {
    Drive(char),
    Unc(String),
}

#[derive(Debug)]
struct Norm {
    prefix: Prefix,
    comps: Vec<String>,
}

fn komponen(rest: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in rest.replace('/', "\\").split('\\') {
        // Win32 membuang titik/spasi di ujung nama dan mengabaikan stream (`nama::$DATA`).
        let c = raw.split(':').next().unwrap_or("").trim_end_matches(['.', ' ']);
        match raw {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ if c.is_empty() => {} // mis. "..." atau ":"
            _ => out.push(c.to_lowercase()),
        }
    }
    out
}

fn normalkan(path: &Path) -> Option<Norm> {
    let s = path.to_string_lossy().replace('/', "\\");
    let lower = s.to_lowercase();
    if let Some(r) = lower.strip_prefix("\\\\?\\unc\\").or_else(|| lower.strip_prefix("\\\\unc\\")) {
        return unc(r);
    }
    let body = if let Some(r) = lower.strip_prefix("\\\\?\\") {
        r
    } else if let Some(r) = lower.strip_prefix("\\\\") {
        if r.starts_with('.') || r.starts_with('?') {
            return None;
        }
        return unc(r);
    } else {
        lower.as_str()
    };
    let b = body.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\') {
        return Some(Norm { prefix: Prefix::Drive(b[0] as char), comps: komponen(&body[2..]) });
    }
    None
}

fn unc(r: &str) -> Option<Norm> {
    let mut it = r.splitn(3, '\\');
    let (server, share) = (it.next()?, it.next()?);
    if server.is_empty() || share.is_empty() {
        return None;
    }
    Some(Norm { prefix: Prefix::Unc(format!("{server}\\{share}")), comps: komponen(it.next().unwrap_or("")) })
}

fn dimulai_dengan<'a>(n: &'a Norm, awal: &Norm) -> Option<&'a [String]> {
    (n.prefix == awal.prefix && n.comps.starts_with(&awal.comps)).then(|| &n.comps[awal.comps.len()..])
}

/// Nama (huruf kecil) di root drive sistem yang terlindungi, beserta seluruh isinya.
const ROOT_SISTEM: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "recovery",
    "boot",
    "efi",
    "bootmgr",
    "bootnxt",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "windows.old",
    "$windows.~bt",
    // Tambahan di atas daftar minimum R-12:
    "$windows.~ws",
    "$winreagent",
    "documents and settings",
    "config.msi",
];

/// Nama pendek 8.3 (`PROGRA~1`) tidak bisa diterjemahkan tanpa membaca disk. Cocokkan
/// bagian sebelum `~` dengan awal nama terlindungi (spasi dibuang) supaya tidak lolos.
fn mirip_nama_pendek(c: &str) -> bool {
    let Some((stem, tail)) = c.split_once('~') else { return false };
    if stem.is_empty() || !tail.starts_with(|ch: char| ch.is_ascii_digit()) {
        return false;
    }
    ROOT_SISTEM.iter().any(|n| n.replace(' ', "").starts_with(stem))
}

/// Apakah `path` tidak boleh dihapus atau dipindah? Ditegakkan di backend (R-12).
pub fn is_protected(path: &Path, ctx: &ProtectCtx) -> bool {
    let Some(n) = normalkan(path) else { return true };
    let Some(first) = n.comps.first() else { return true }; // root drive itu sendiri
    // Di setiap drive.
    if first == "system volume information" || first == "$recycle.bin" {
        return true;
    }
    if let Some(sys) = normalkan(&ctx.system_drive)
        && n.prefix == sys.prefix
        && (ROOT_SISTEM.contains(&first.as_str()) || mirip_nama_pendek(first))
    {
        return true;
    }
    if let Some(root) = normalkan(&ctx.system_root)
        && dimulai_dengan(&n, &root).is_some()
    {
        return true;
    }
    // Profil pengguna yang sedang login: akarnya terlindungi utuh, isinya tidak.
    if let Some(profil) = normalkan(&ctx.current_user_profile)
        && !profil.comps.is_empty()
        && let Some(sisa) = dimulai_dengan(&n, &profil)
    {
        return sisa.is_empty();
    }
    // Folder Users sendiri dan semua profil lain (Default, Public, All Users, dst).
    if let Some(users) = normalkan(&ctx.users_dir)
        && dimulai_dengan(&n, &users).is_some()
    {
        return true;
    }
    false
}
