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
    /// Kueri `SHQueryRecycleBinW` gagal: isi bin tidak diketahui, jadi `size`/`items`
    /// (0) TIDAK boleh dipercaya. `recycle_batch_ok` menolak. UI menampilkan
    /// "Tidak tersedia" (R-U5).
    pub query_failed: bool,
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
    /// Identitas media yang sedang terpasang di huruf ini: nama volume GUID dan nomor seri. Dipakai untuk menolak
    /// mengosongkan Recycle Bin media lain (R-31a). `None` bila keduanya tidak terbaca.
    pub volume: Option<String>,
}

/// Gabungan nama volume GUID dan nomor seri volume. `None` bila keduanya tidak diketahui.
pub fn identitas_volume(guid: Option<&str>, serial: Option<u32>) -> Option<String> {
    match (guid, serial) {
        (None, None) => None,
        (g, s) => Some(format!("{}|{}", g.unwrap_or(""), s.map_or(String::new(), |s| format!("{s:08X}")))),
    }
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

/// Apakah satu batch berukuran total `total` byte aman dikirim ke Recycle Bin?
///
/// Ditolak bila drive tidak didukung, hapus-langsung aktif, atau
/// `total + info.size > max_bytes`. Alasannya: saat bin melewati kapasitas, Windows
/// menghapus PERMANEN item tertua. Itu bisa berupa item batch ini sendiri atau item yang
/// dihapus lebih awal dan masih bisa diurungkan (R-34), jadi tidak ada penghapusan
/// diam-diam yang boleh terjadi (R-28a, AC-17a). Penolakan ditawari karantina atau
/// "Kosongkan Recycle Bin dulu". Panggil SEKALI per drive dengan total batch, jangan
/// per file dalam loop (itu mengabaikan penjumlahan antar file).
pub fn recycle_batch_ok(total: u64, info: &RecycleInfo) -> bool {
    if !info.supported || info.nuke_on_delete || info.query_failed {
        return false;
    }
    match info.max_bytes {
        Some(max) => total.saturating_add(info.size) <= max,
        // Tidak diketahui: gagal tertutup (produksi tidak pernah menghasilkan None).
        None => false,
    }
}

/// Ubah hasil `SHQueryRecycleBinW` menjadi `(size, items, query_failed)`. Gagal tertutup:
/// error ditandai `query_failed` (bukan 0/0 yang terbaca "bin kosong"); size/items tetap
/// 0 supaya UI tidak menampilkan sentinel.
pub fn bin_usage(r: Result<(i64, i64), ()>) -> (u64, u64, bool) {
    match r {
        Ok((size, items)) => (size.max(0) as u64, items.max(0) as u64, false),
        Err(()) => (0, 0, true),
    }
}

/// Satu file saja; alias `recycle_batch_ok(file_size, info)`. Jangan dipakai dalam loop.
#[deprecated(note = "pakai recycle_batch_ok per drive")]
pub fn recycle_capacity_ok(file_size: u64, info: &RecycleInfo) -> bool {
    recycle_batch_ok(file_size, info)
}

/// Hasil membaca satu nilai DWORD registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegVal {
    /// Nilai/key tidak ada (`ERROR_FILE_NOT_FOUND`): pakai default.
    Missing,
    Value(u32),
    /// Error lain (akses ditolak, tipe salah, ...): gagal tertutup.
    Error,
}

/// Masukan registry untuk satu volume.
#[derive(Debug, Clone, Copy)]
pub struct RecycleRegistry {
    /// GUID volume berhasil didapat (false untuk drive subst dan sejenisnya).
    pub guid_ok: bool,
    pub max_capacity_mb: RegVal,
    pub nuke_on_delete: RegVal,
    /// `Policies\Explorer\NoRecycleFiles` di HKCU dan HKLM.
    pub policy_no_recycle: [RegVal; 2],
    /// `Policies\Explorer\RecycleBinSize` (persen) di HKCU dan HKLM.
    pub policy_size_pct: [RegVal; 2],
}

/// Gabungkan masukan registry menjadi `(max_bytes, nuke_on_delete)`. Gagal tertutup:
/// hanya `Missing` yang berarti default; error apa pun menolak (nuke atau batas 0).
pub fn combine_recycle_registry(total: u64, r: &RecycleRegistry) -> (Option<u64>, bool) {
    if !r.guid_ok {
        return (Some(0), true);
    }
    let mut nuke = match r.nuke_on_delete {
        RegVal::Missing => false,
        RegVal::Value(v) => v != 0,
        RegVal::Error => true,
    };
    let mut max = match r.max_capacity_mb {
        RegVal::Missing => recycle_max_bytes(total, None),
        RegVal::Value(mb) => recycle_max_bytes(total, Some(mb)),
        RegVal::Error => 0,
    };
    for v in r.policy_no_recycle {
        match v {
            RegVal::Missing => {}
            RegVal::Value(0) => {}
            RegVal::Value(_) | RegVal::Error => nuke = true,
        }
    }
    for v in r.policy_size_pct {
        match v {
            RegVal::Missing => {}
            RegVal::Value(pct) => {
                let cap = (total as u128 * pct as u128 / 100).min(u64::MAX as u128) as u64;
                max = max.min(cap);
            }
            RegVal::Error => max = 0,
        }
    }
    (Some(max), nuke)
}

/// `\\?\Volume{guid}\` menjadi subkey `...\BitBucket\Volume\{guid}`. `None` bila
/// bentuknya bukan nama volume GUID (mis. drive subst).
pub fn bitbucket_key_from_volume_name(name: &str) -> Option<String> {
    let rest = name.strip_prefix("\\\\?\\Volume")?;
    let guid = rest.strip_suffix('\\').unwrap_or(rest);
    let inner = guid.strip_prefix('{')?.strip_suffix('}')?;
    if inner.is_empty() || !inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return None;
    }
    Some(format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\{guid}"
    ))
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

/// Info satu drive saja (`root` berbentuk `C:\`), segar. Dipakai gerbang kapasitas Recycle Bin (R-28a) supaya drive
/// lain yang lambat atau terputus tidak ikut dibaca. `None` bila drive tidak terbaca.
#[cfg(windows)]
pub fn drive_info_for(root: &std::path::Path) -> Option<DriveInfo> {
    win::drive_info(&root.to_string_lossy())
}

#[cfg(not(windows))]
pub fn drive_info_for(_root: &std::path::Path) -> Option<DriveInfo> {
    None
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
        GetVolumeNameForVolumeMountPointW,
    };
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
    };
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
    pub fn drive_info(root: &str) -> Option<DriveInfo> {
        let w = wide(root);
        let p = PCWSTR(w.as_ptr());

        let (mut total, mut free) = (0u64, 0u64);
        // SAFETY: p menunjuk string nul-terminated yang hidup selama pemanggilan.
        unsafe { GetDiskFreeSpaceExW(p, Some(&mut free), Some(&mut total), None) }.ok()?;

        // SAFETY: idem.
        let dtype = unsafe { GetDriveTypeW(p) };

        let mut label = [0u16; 261];
        let mut fsname = [0u16; 261];
        let mut serial = 0u32;
        // SAFETY: buffer dan penunjuk valid; parameter opsional lain tidak dipakai.
        let vol = unsafe {
            GetVolumeInformationW(p, Some(&mut label), Some(&mut serial), None, None, Some(&mut fsname))
        };
        let serial = vol.is_ok().then_some(serial);
        let volume = super::identitas_volume(volume_name(&w).as_deref(), serial);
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
            RecycleInfo { supported: false, size: 0, items: 0, max_bytes: None, nuke_on_delete: false, query_failed: false }
        };

        Some(DriveInfo {
            root: PathBuf::from(root),
            label,
            kind: drive_kind_from_type(dtype),
            fs,
            total,
            free,
            recycle,
            volume,
        })
    }

    fn recycle_info(root_w: &[u16], total: u64) -> RecycleInfo {
        let mut q = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        // SAFETY: root_w nul-terminated; q.cbSize terisi. Hanya membaca.
        let (size, items, query_failed) =
            bin_usage(match unsafe { SHQueryRecycleBinW(PCWSTR(root_w.as_ptr()), &mut q) } {
                Ok(()) => Ok((q.i64Size, q.i64NumItems)),
                Err(_) => Err(()),
            });

        const POL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer";
        let key = volume_guid_key(root_w);
        let (max_mb, nuke) = match &key {
            Some(k) => (
                read_dword(HKEY_CURRENT_USER, k, "MaxCapacity"),
                read_dword(HKEY_CURRENT_USER, k, "NukeOnDelete"),
            ),
            None => (RegVal::Missing, RegVal::Missing),
        };
        let reg = RecycleRegistry {
            guid_ok: key.is_some(),
            max_capacity_mb: max_mb,
            nuke_on_delete: nuke,
            policy_no_recycle: [
                read_dword(HKEY_CURRENT_USER, POL, "NoRecycleFiles"),
                read_dword(HKEY_LOCAL_MACHINE, POL, "NoRecycleFiles"),
            ],
            policy_size_pct: [
                read_dword(HKEY_CURRENT_USER, POL, "RecycleBinSize"),
                read_dword(HKEY_LOCAL_MACHINE, POL, "RecycleBinSize"),
            ],
        };
        let (max_bytes, nuke_on_delete) = combine_recycle_registry(total, &reg);
        RecycleInfo {
            supported: true,
            size,
            items,
            max_bytes,
            nuke_on_delete,
            query_failed,
        }
    }

    /// Subkey `Software\...\BitBucket\Volume\{GUID}` untuk drive ini.
    fn volume_guid_key(root_w: &[u16]) -> Option<String> {
        bitbucket_key_from_volume_name(&volume_name(root_w)?)
    }

    /// Nama volume `\\?\Volume{guid}\`; `None` untuk drive subst dan sejenisnya.
    fn volume_name(root_w: &[u16]) -> Option<String> {
        let mut name = [0u16; 64];
        // SAFETY: root_w nul-terminated; name cukup untuk `\\?\Volume{guid}\`.
        unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root_w.as_ptr()), &mut name) }.ok()?;
        Some(from_wide(&name))
    }

    fn read_dword(hive: HKEY, subkey: &str, value: &str) -> RegVal {
        let k = wide(subkey);
        let v = wide(value);
        let mut data = 0u32;
        let mut cb = std::mem::size_of::<u32>() as u32;
        // SAFETY: semua pointer valid selama pemanggilan; hanya membaca.
        let r = unsafe {
            RegGetValueW(
                hive,
                PCWSTR(k.as_ptr()),
                PCWSTR(v.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut _),
                Some(&mut cb),
            )
        };
        if r == ERROR_SUCCESS {
            RegVal::Value(data)
        } else if r == ERROR_FILE_NOT_FOUND {
            RegVal::Missing
        } else {
            RegVal::Error
        }
    }
}
