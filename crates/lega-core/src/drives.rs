//! Daftar drive dan info Recycle Bin (R-1, R-28a).
//!
//! Prinsip keselamatan: kalau suatu nilai tidak diketahui, pilih jawaban yang membuat
//! penghapusan DITOLAK. `max_bytes = None` berarti "tanpa batas" dan hanya dipakai di
//! test murni; `list_drives` tidak pernah mengembalikannya.

use serde::Serialize;
use std::path::PathBuf;

/// Jenis drive untuk pemilih drive (R-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DriveKind {
    Lokal,
    Removable,
    Jaringan,
    Lainnya,
}

/// Info Recycle Bin per drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecycleInfo {
    /// Drive punya Recycle Bin Windows (hanya `DRIVE_FIXED`).
    pub supported: bool,
    /// Ukuran isi bin saat ini (byte). 0 bila kueri gagal.
    pub size: u64,
    /// Jumlah item di bin. 0 bila kueri gagal.
    pub items: u64,
    /// Kapasitas maksimum (byte). `None` = tanpa batas (hanya untuk test murni).
    pub max_bytes: Option<u64>,
    /// "Jangan pindahkan file ke Recycle Bin" aktif: Windows menghapus permanen.
    pub nuke_on_delete: bool,
}

/// Satu drive untuk pemilih drive (R-1).
#[derive(Debug, Clone, Serialize)]
pub struct DriveInfo {
    pub root: PathBuf,
    /// Kosong bila drive tidak berlabel atau info volume gagal dibaca.
    pub label: String,
    pub kind: DriveKind,
    /// "Tidak tersedia" bila info volume gagal dibaca (R-U5).
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub recycle: RecycleInfo,
}

// Nilai GetDriveTypeW.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;

/// Windows hanya punya Recycle Bin di drive `DRIVE_FIXED`. Flash disk USB
/// (`DRIVE_REMOVABLE`) tidak punya, apa pun filesystem-nya. Harddisk eksternal USB
/// melapor `DRIVE_FIXED` dan memang punya. Jaringan, CD-ROM, RAM disk, dan tipe tak
/// dikenal: tidak didukung.
pub fn recycle_supported(drive_type: u32) -> bool {
    drive_type == DRIVE_FIXED
}

/// Pemetaan tipe drive Windows ke `DriveKind`.
pub fn drive_kind_from_type(drive_type: u32) -> DriveKind {
    match drive_type {
        DRIVE_FIXED => DriveKind::Lokal,
        DRIVE_REMOVABLE => DriveKind::Removable,
        DRIVE_REMOTE => DriveKind::Jaringan,
        _ => DriveKind::Lainnya,
    }
}

/// Kapasitas Recycle Bin dalam byte. `max_mb` dari registry `MaxCapacity` (MB).
/// Bila registry tidak punya nilainya, dipakai taksiran konservatif 5% dari total
/// volume (default Windows), BUKAN tanpa batas: tanpa batas akan membolehkan hapus
/// file yang sebenarnya dihapus permanen oleh Windows.
pub fn recycle_max_bytes(total: u64, max_mb: Option<u32>) -> u64 {
    match max_mb {
        Some(mb) => (mb as u64).saturating_mul(1024 * 1024),
        None => total / 20,
    }
}

/// Apakah file `file_size` byte aman dikirim ke Recycle Bin (tidak berakhir permanen)?
///
/// Ditolak bila drive tidak didukung, hapus-langsung aktif, atau file lebih besar dari
/// kapasitas. Bila `file_size + info.size > max_bytes` tetapi file itu sendiri muat,
/// diizinkan: Windows menggusur item tertua di bin untuk memberi tempat, dan file baru
/// ini tetap masuk bin serta bisa diurungkan (R-34). Konsekuensinya: item lama di bin
/// bisa hilang oleh Windows sendiri, itu perilaku standar Recycle Bin dan bukan
/// penghapusan file yang sedang dihapus Lega. UI sebaiknya memberi tahu hal ini.
pub fn recycle_capacity_ok(file_size: u64, info: &RecycleInfo) -> bool {
    if !info.supported || info.nuke_on_delete {
        return false;
    }
    match info.max_bytes {
        Some(max) => file_size <= max,
        None => true,
    }
}

/// Daftar drive logis. Drive yang `GetDiskFreeSpaceExW`-nya gagal (misalnya card reader
/// kosong) dilewati. Kegagalan info volume tidak membuang drive.
#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    win::list_drives()
}

#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    Vec::new()
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
        GetVolumeNameForVolumeMountPointW,
    };
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
    use windows::core::PCWSTR;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide(buf: &[u16]) -> String {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }

    pub fn list_drives() -> Vec<DriveInfo> {
        let mut buf = vec![0u16; 512];
        // SAFETY: buf cukup besar; nilai kembali = jumlah karakter tanpa nul akhir.
        let n = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
        if n == 0 || n > buf.len() {
            return Vec::new();
        }
        buf[..n]
            .split(|&c| c == 0)
            .filter(|s| !s.is_empty())
            .filter_map(|s| drive_info(&String::from_utf16_lossy(s)))
            .collect()
    }

    /// `root` berbentuk `C:\`.
    fn drive_info(root: &str) -> Option<DriveInfo> {
        let w = wide(root);
        let p = PCWSTR(w.as_ptr());

        let (mut total, mut free) = (0u64, 0u64);
        // SAFETY: p menunjuk string nul-terminated yang hidup selama pemanggilan.
        unsafe { GetDiskFreeSpaceExW(p, Some(&mut free), Some(&mut total), None) }.ok()?;

        // SAFETY: idem.
        let dtype = unsafe { GetDriveTypeW(p) };

        let mut label = [0u16; 261];
        let mut fsname = [0u16; 261];
        // SAFETY: buffer valid; parameter opsional tidak dipakai.
        let vol = unsafe {
            GetVolumeInformationW(p, Some(&mut label), None, None, None, Some(&mut fsname))
        };
        let (label, fs) = match vol {
            Ok(()) => {
                let fs = from_wide(&fsname);
                (from_wide(&label), if fs.is_empty() { "Tidak tersedia".to_string() } else { fs })
            }
            Err(_) => (String::new(), "Tidak tersedia".to_string()),
        };

        let supported = recycle_supported(dtype);
        let recycle = if supported {
            recycle_info(&w, total)
        } else {
            RecycleInfo { supported: false, size: 0, items: 0, max_bytes: None, nuke_on_delete: false }
        };

        Some(DriveInfo {
            root: PathBuf::from(root),
            label,
            kind: drive_kind_from_type(dtype),
            fs,
            total,
            free,
            recycle,
        })
    }

    fn recycle_info(root_w: &[u16], total: u64) -> RecycleInfo {
        let mut q = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        // SAFETY: root_w nul-terminated; q.cbSize terisi. Hanya membaca.
        let (size, items) = match unsafe { SHQueryRecycleBinW(PCWSTR(root_w.as_ptr()), &mut q) } {
            Ok(()) => (q.i64Size.max(0) as u64, q.i64NumItems.max(0) as u64),
            Err(_) => (0, 0),
        };

        let (max_mb, nuke) = match volume_guid_key(root_w) {
            Some(key) => (read_dword(&key, "MaxCapacity"), read_dword(&key, "NukeOnDelete")),
            None => (None, None),
        };
        RecycleInfo {
            supported: true,
            size,
            items,
            max_bytes: Some(recycle_max_bytes(total, max_mb)),
            nuke_on_delete: nuke.unwrap_or(0) != 0,
        }
    }

    /// Subkey `Software\...\BitBucket\Volume\{GUID}` untuk drive ini.
    fn volume_guid_key(root_w: &[u16]) -> Option<String> {
        let mut name = [0u16; 64];
        // SAFETY: root_w nul-terminated; name cukup untuk `\\?\Volume{guid}\`.
        unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root_w.as_ptr()), &mut name) }.ok()?;
        let s = from_wide(&name);
        let start = s.find('{')?;
        let end = s.find('}')?;
        Some(format!(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\{}",
            &s[start..=end]
        ))
    }

    fn read_dword(subkey: &str, value: &str) -> Option<u32> {
        let k = wide(subkey);
        let v = wide(value);
        let mut data = 0u32;
        let mut cb = std::mem::size_of::<u32>() as u32;
        // SAFETY: semua pointer valid selama pemanggilan; hanya membaca.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(k.as_ptr()),
                PCWSTR(v.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut _),
                Some(&mut cb),
            )
        };
        if r.is_ok() { Some(data) } else { None }
    }
}
