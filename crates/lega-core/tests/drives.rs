use lega_core::drives::{
    DriveKind, RecycleInfo, recycle_capacity_ok, recycle_max_bytes, recycle_supported,
};

fn info(supported: bool, size: u64, max: Option<u64>, nuke: bool) -> RecycleInfo {
    RecycleInfo { supported, size, items: 0, max_bytes: max, nuke_on_delete: nuke }
}

#[test]
fn r28a_ac17a_kapasitas_recycle_bin() {
    // Tidak didukung: tolak.
    assert!(!recycle_capacity_ok(1, &info(false, 0, Some(100), false)));
    assert!(!recycle_capacity_ok(1, &info(false, 0, None, false)));
    // Hapus-langsung aktif: tolak.
    assert!(!recycle_capacity_ok(1, &info(true, 0, Some(100), true)));
    // Batas kapasitas.
    assert!(!recycle_capacity_ok(101, &info(true, 0, Some(100), false)));
    assert!(recycle_capacity_ok(100, &info(true, 0, Some(100), false)));
    // Tanpa batas (hanya kasus uji murni).
    assert!(recycle_capacity_ok(u64::MAX, &info(true, 0, None, false)));
    // Bin sudah berisi: file sendiri masih muat, Windows hanya menggusur item lama.
    assert!(recycle_capacity_ok(60, &info(true, 80, Some(100), false)));
    // Tetap ditolak bila file sendiri melebihi batas, berapa pun isi bin.
    assert!(!recycle_capacity_ok(101, &info(true, 80, Some(100), false)));
}

#[test]
fn r28a_ac17a_batas_default_lima_persen_bila_registry_kosong() {
    let mb = 1024 * 1024u64;
    // Registry kosong: taksiran konservatif 5% total, BUKAN tanpa batas.
    assert_eq!(recycle_max_bytes(1000 * mb, None), 50 * mb);
    // Registry ada: MB dikonversi ke byte.
    assert_eq!(recycle_max_bytes(1000 * mb, Some(300)), 300 * mb);
    // 0 MB dari registry berarti tidak ada kapasitas (aman: semua ditolak).
    assert_eq!(recycle_max_bytes(1000 * mb, Some(0)), 0);
    // Tidak overflow.
    assert_eq!(recycle_max_bytes(u64::MAX, Some(u32::MAX)), u32::MAX as u64 * mb);
}

#[test]
fn r1_r28a_recycle_hanya_untuk_drive_fixed() {
    // DRIVE_UNKNOWN=0, NO_ROOT_DIR=1, REMOVABLE=2, FIXED=3, REMOTE=4, CDROM=5, RAMDISK=6
    assert!(recycle_supported(3));
    for t in [0, 1, 2, 4, 5, 6, 99] {
        assert!(!recycle_supported(t), "tipe {t} tidak boleh didukung");
    }
}

#[test]
fn r1_jenis_drive_dari_tipe_windows() {
    use lega_core::drives::drive_kind_from_type;
    assert_eq!(drive_kind_from_type(3), DriveKind::Lokal);
    assert_eq!(drive_kind_from_type(2), DriveKind::Removable);
    assert_eq!(drive_kind_from_type(4), DriveKind::Jaringan);
    assert_eq!(drive_kind_from_type(5), DriveKind::Lainnya);
    assert_eq!(drive_kind_from_type(0), DriveKind::Lainnya);
}

#[cfg(windows)]
#[test]
fn r1_daftar_drive_berisi_drive_sistem() {
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let drives = lega_core::drives::list_drives();
    let d = drives
        .iter()
        .find(|d| d.root.to_string_lossy().to_uppercase().starts_with(&sys.to_uppercase()))
        .unwrap_or_else(|| panic!("drive sistem {sys} tidak ada di {drives:?}"));
    assert!(d.total > 0);
    assert!(d.free <= d.total);
    assert!(!d.fs.is_empty());
    assert_eq!(d.kind, DriveKind::Lokal);
    // Hanya diperiksa bentuknya; isi Recycle Bin pengguna tidak disentuh.
    assert!(d.recycle.supported);
    assert!(d.recycle.max_bytes.is_some());
    // Serialisasi tidak panik.
    let _ = serde_json::to_string(d).unwrap();
}
