//! R-12 / AC-7: area terlindungi. Semua path memakai drive X: palsu, tidak menyentuh disk.

use lega_core::{ProtectCtx, is_protected};
use std::path::{Path, PathBuf};

fn ctx() -> ProtectCtx {
    ProtectCtx {
        system_drive: PathBuf::from("X:\\"),
        system_root: PathBuf::from("X:\\Windows"),
        current_user_profile: PathBuf::from("X:\\Users\\Saya"),
        users_dir: PathBuf::from("X:\\Users"),
    }
}

fn cek(daftar: &[&str], harapan: bool) {
    let c = ctx();
    for p in daftar {
        assert_eq!(is_protected(Path::new(p), &c), harapan, "{p} seharusnya terlindungi={harapan}");
    }
}

#[test]
fn r12_ac7_area_terlindungi() {
    cek(
        &[
            "X:\\Windows\\x.dll",
            "X:\\Windows",
            "X:\\Program Files\\a",
            "X:\\Program Files (x86)\\a",
            "X:\\ProgramData\\Microsoft\\WindowsApps\\b",
            "X:\\pagefile.sys",
            "X:\\hiberfil.sys",
            "X:\\swapfile.sys",
            "X:\\bootmgr",
            "X:\\BOOTNXT",
            "X:\\Recovery",
            "X:\\Boot\\a",
            "X:\\EFI\\a",
            "X:\\Users\\Default\\a",
            "X:\\Users\\Public\\a",
            "X:\\Users\\All Users\\a",
            "X:\\Users\\Lain\\a",
            "X:\\Users\\Lain",
            "D:\\System Volume Information\\a",
            "E:\\$Recycle.Bin\\a",
            "X:\\$Recycle.Bin",
            "D:\\",
            "X:\\Windows.old\\a",
            "X:\\$WINDOWS.~BT\\a",
        ],
        true,
    );
    cek(
        &[
            "X:\\Users\\Saya\\Downloads\\a.zip",
            "X:\\Users\\Saya\\a",
            "D:\\Kerja\\x",
            "D:\\Windows\\x", // "Windows" di drive data bukan area sistem
            "D:\\Program Files\\x",
            "X:\\Data\\x",
            "X:\\Pagefile.sys.bak",
        ],
        false,
    );
}

#[test]
fn r12_ac7_huruf_besar_kecil_dan_prefix_verbatim() {
    cek(
        &[
            "x:\\WINDOWS\\X.DLL",
            "x:\\program files\\a",
            "d:\\system volume information\\a",
            "\\\\?\\X:\\Windows\\x.dll",
            "\\\\?\\x:\\windows\\x.dll",
            "\\\\?\\D:\\",
            "\\\\?\\D:\\$RECYCLE.BIN\\a",
            "\\\\?\\X:\\Users\\Lain\\a",
            "X:/Windows/x.dll",
            "X:\\Windows\\",
            "X:\\Windows\\\\x.dll",
        ],
        true,
    );
    cek(&["\\\\?\\X:\\Users\\Saya\\Downloads\\a.zip", "\\\\?\\D:\\Kerja\\x", "x:\\users\\SAYA\\a"], false);
}

#[test]
fn r12_ac7_titik_titik_tidak_melewati_penjaga() {
    cek(
        &[
            "X:\\Data\\..\\Windows\\x.dll",
            "X:\\Data\\..\\..\\Windows\\x.dll",
            "D:\\Kerja\\..\\System Volume Information\\a",
            "X:\\Users\\Saya\\..\\Lain\\a",
            "X:\\Users\\Saya\\Downloads\\..\\..",
            "D:\\Kerja\\..",
            "X:\\Users\\Saya\\.\\..\\Default",
            "\\\\?\\X:\\Data\\..\\Windows\\x.dll",
        ],
        true,
    );
    cek(&["X:\\Windows\\..\\Data\\x", "X:\\Users\\Lain\\..\\Saya\\a", "D:\\Kerja\\.\\x"], false);
}

#[test]
fn r12_ac7_profil_aktif_terlindungi_utuh_isinya_tidak() {
    cek(&["X:\\Users\\Saya", "X:\\Users\\Saya\\", "x:\\users\\saya", "\\\\?\\X:\\Users\\Saya", "X:\\Users"], true);
    cek(&["X:\\Users\\Saya\\Desktop", "X:\\Users\\Saya\\AppData\\Local\\Temp\\a.tmp"], false);
}

#[test]
fn r12_ac7_anak_root_drive_tidak_terlindungi_kecuali_terdaftar() {
    cek(&["D:\\Kerja", "D:\\Foto\\a.jpg", "E:\\x"], false);
    // Karantina Lega dikelola Lega sendiri, bukan area terlindungi.
    cek(&["D:\\.lega-karantina", "D:\\.lega-karantina\\a"], false);
}

#[test]
fn r12_ac7_path_tak_jelas_ditolak() {
    cek(
        &[
            "",
            "Windows\\x.dll",
            "..\\Windows",
            "D:foo",
            "\\\\.\\C:\\x",
            "\\\\?\\Volume{1234}\\Windows",
            "\\\\?\\UNC\\srv",
        ],
        true,
    );
}

#[test]
fn r12_ac7_trik_windows_tidak_lolos() {
    cek(
        &[
            "X:\\Windows.\\x.dll",
            "X:\\Windows \\x.dll",
            "X:\\Windows::$DATA",
            "X:\\PROGRA~1\\a",
            "X:\\PROGRA~2\\a",
            "X:\\WINDOW~1\\a",
            "X:\\Users\\LAIN~1\\a",
        ],
        true,
    );
}

#[test]
fn r12_ac7_unc_root_dan_isi_khusus() {
    cek(&["\\\\srv\\share", "\\\\?\\UNC\\srv\\share", "\\\\srv\\share\\$Recycle.Bin\\a"], true);
    cek(&["\\\\srv\\share\\Kerja\\a", "\\\\?\\UNC\\srv\\share\\Kerja"], false);
}

#[test]
fn r12_ac7_from_env_memakai_variabel_lingkungan() {
    let c = ProtectCtx::from_env();
    assert!(c.system_drive.to_string_lossy().ends_with('\\'));
    assert!(is_protected(&c.system_root.join("System32\\x.dll"), &c));
    assert!(is_protected(&c.current_user_profile, &c));
    assert!(!is_protected(&c.current_user_profile.join("Downloads\\a.zip"), &c));
}
