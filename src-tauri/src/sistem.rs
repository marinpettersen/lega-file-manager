//! Sedikit akses sistem Windows yang dibutuhkan shell: ruang kosong drive dan daftar huruf drive.

use std::path::{Component, Path, PathBuf};

/// Root drive (`C:\`) dari path absolut berawalan huruf drive.
pub fn akar_drive(p: &Path) -> Option<PathBuf> {
    let mut it = p.components();
    let Some(Component::Prefix(_)) = it.next() else { return None };
    let Some(Component::RootDir) = it.next() else { return None };
    let mut out = PathBuf::new();
    for c in p.components().take(2) {
        out.push(c.as_os_str());
    }
    Some(out)
}

/// Ruang kosong (byte) pada drive `root`; `None` bila tidak terbaca.
#[cfg(windows)]
pub fn ruang_kosong(root: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;
    let w: Vec<u16> = root.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let mut bebas = 0u64;
    // SAFETY: `w` berakhir NUL dan hidup selama pemanggilan; parameter lain opsional.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut bebas), None, None) }.ok().map(|_| bebas)
}

#[cfg(not(windows))]
pub fn ruang_kosong(_root: &Path) -> Option<u64> {
    None
}

/// Bitmask huruf drive yang terpasang (bit 0 = A). Satu panggilan murah yang tidak menyentuh drive.
#[cfg(windows)]
pub fn topeng_drive() -> u32 {
    // SAFETY: tanpa parameter.
    unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() }
}

#[cfg(not(windows))]
pub fn topeng_drive() -> u32 {
    0
}
