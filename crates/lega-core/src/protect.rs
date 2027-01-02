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

/// Konteks mesin ini. Di test dibuat lewat `new` dengan drive palsu supaya tidak menyentuh
/// drive nyata. Isinya dinormalkan sekali saat dibuat; konteks yang tidak bisa dipakai
/// (drive sistem atau `SystemRoot` tidak terurai) membuat `is_protected` menolak semua path.
#[derive(Debug, Clone)]
pub struct ProtectCtx {
    /// Prefix drive sistem; `None` bila konteks tidak bisa dipakai.
    sys: Option<Prefix>,
    system_root: Option<Norm>,
    /// Profil aktif, hanya bila anak langsung/turunan ketat dari salah satu folder Users.
    profile: Option<Norm>,
    /// Folder Users yang diberikan (induk profil) ditambah `<SystemDrive>\Users`.
    users_dirs: Vec<Norm>,
}

impl ProtectCtx {
    /// `system_drive` mis. `C:\`, `system_root` mis. `C:\Windows`, `current_user_profile`
    /// mis. `C:\Users\Saya`, `users_dir` mis. `C:\Users`.
    pub fn new(
        system_drive: &Path,
        system_root: &Path,
        current_user_profile: &Path,
        users_dir: &Path,
    ) -> ProtectCtx {
        let tak_bisa = ProtectCtx { sys: None, system_root: None, profile: None, users_dirs: Vec::new() };
        let Some(drive) = normalkan(system_drive).filter(|n| n.comps.is_empty()) else { return tak_bisa };
        if !matches!(drive.prefix, Prefix::Drive(_)) {
            return tak_bisa;
        }
        let Some(root) = normalkan(system_root).filter(|n| n.prefix == drive.prefix && !n.comps.is_empty()) else {
            return tak_bisa;
        };
        // Folder Users diberikan + `<SystemDrive>\Users`, supaya profil yang dipindah ke drive
        // lain tidak membuka `X:\Users\Default` dan kawan-kawannya.
        let mut users_dirs: Vec<Norm> = Vec::new();
        let bawaan = Norm { prefix: drive.prefix.clone(), comps: vec!["users".to_string()] };
        for u in normalkan(users_dir).into_iter().chain(std::iter::once(bawaan)) {
            if !u.comps.is_empty() && !users_dirs.iter().any(|x| x.prefix == u.prefix && x.comps == u.comps) {
                users_dirs.push(u);
            }
        }
        // Profil dihormati hanya bila turunan ketat folder Users; `USERPROFILE` = `X:\Users`
        // atau root drive tidak boleh membuka profil lain.
        let profile = normalkan(current_user_profile)
            .filter(|p| users_dirs.iter().any(|u| p.prefix == u.prefix && p.comps.len() > u.comps.len() && p.comps.starts_with(&u.comps)));
        ProtectCtx { sys: Some(drive.prefix), system_root: Some(root), profile, users_dirs }
    }

    /// Baca `%SystemDrive%`, `%SystemRoot%`, dan `%USERPROFILE%`. Nilai yang tidak terurai
    /// diganti `C:\`, `C:\Windows`, dan `C:\Users`.
    pub fn from_env() -> ProtectCtx {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let mut drive = var("SystemDrive").unwrap_or_default().to_string_lossy().into_owned();
        if !drive.ends_with(['\\', '/']) {
            drive.push('\\');
        }
        let mut drive = PathBuf::from(drive);
        if !normalkan(&drive).is_some_and(|n| n.comps.is_empty() && matches!(n.prefix, Prefix::Drive(_))) {
            drive = PathBuf::from("C:\\");
        }
        let dprefix = normalkan(&drive).map(|n| n.prefix);
        let root = var("SystemRoot")
            .filter(|r| normalkan(r).is_some_and(|n| Some(n.prefix) == dprefix && !n.comps.is_empty()))
            .unwrap_or_else(|| drive.join("Windows"));
        // Tanpa USERPROFILE profil kosong: tidak ada yang dikecualikan, semua profil terlindungi.
        let profile = var("USERPROFILE").unwrap_or_default();
        let users = profile
            .parent()
            .filter(|p| normalkan(p).is_some_and(|n| !n.comps.is_empty()))
            .map(Path::to_path_buf)
            .unwrap_or_else(|| drive.join("Users"));
        ProtectCtx::new(&drive, &root, &profile, &users)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Prefix {
    Drive(char),
    Unc(String),
}

#[derive(Debug, Clone)]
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
    if let Some(r) = lower.strip_prefix("\\\\?\\unc\\") {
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
fn mirip_nama_pendek(c: &str, nama: &[&str]) -> bool {
    let Some((stem, tail)) = c.split_once('~') else { return false };
    if stem.is_empty() || !tail.starts_with(|ch: char| ch.is_ascii_digit()) {
        return false;
    }
    nama.iter().any(|n| n.replace(' ', "").starts_with(stem))
}

const SETIAP_DRIVE: &[&str] = &["system volume information", "$recycle.bin"];

/// Share admin (`C$`, `D$`, `ADMIN$`) membuka drive sistem lewat jaringan: terlindungi
/// seluruhnya, di server mana pun.
fn share_admin(prefix: &Prefix) -> bool {
    let Prefix::Unc(sh) = prefix else { return false };
    let share = sh.rsplit('\\').next().unwrap_or("");
    share == "admin$" || (share.len() == 2 && share.as_bytes()[0].is_ascii_alphabetic() && share.ends_with('$'))
}

/// Apakah `path` tidak boleh dihapus atau dipindah? Ditegakkan di backend (R-12).
pub fn is_protected(path: &Path, ctx: &ProtectCtx) -> bool {
    let (Some(sys), Some(root)) = (&ctx.sys, &ctx.system_root) else { return true }; // konteks rusak
    let Some(n) = normalkan(path) else { return true };
    if share_admin(&n.prefix) {
        return true;
    }
    let Some(first) = n.comps.first() else { return true }; // root drive itu sendiri
    // Di setiap drive.
    if SETIAP_DRIVE.contains(&first.as_str()) || mirip_nama_pendek(first, SETIAP_DRIVE) {
        return true;
    }
    if n.prefix == *sys && (ROOT_SISTEM.contains(&first.as_str()) || mirip_nama_pendek(first, ROOT_SISTEM)) {
        return true;
    }
    if dimulai_dengan(&n, root).is_some() {
        return true;
    }
    // Profil pengguna yang sedang login: akarnya terlindungi utuh, isinya tidak.
    if let Some(sisa) = ctx.profile.as_ref().and_then(|p| dimulai_dengan(&n, p)) {
        return sisa.is_empty();
    }
    // Folder Users sendiri dan semua profil lain (Default, Public, All Users, dst).
    ctx.users_dirs.iter().any(|u| dimulai_dengan(&n, u).is_some())
}
