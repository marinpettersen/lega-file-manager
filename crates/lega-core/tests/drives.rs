#![allow(deprecated)]
use lega_core::drives::{
    RecycleRegistry, RegVal, bitbucket_key_from_volume_name, combine_recycle_registry, recycle_batch_ok, bin_usage,
    DriveKind, RecycleInfo, recycle_capacity_ok, recycle_max_bytes, recycle_supported,
};

fn info(supported: bool, size: u64, max: Option<u64>, nuke: bool) -> RecycleInfo {
    RecycleInfo { supported, size, items: 0, max_bytes: max, nuke_on_delete: nuke, query_failed: false }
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
    // Batas tidak diketahui (None): gagal tertutup. Berubah dari brief (dulu true).
    assert!(!recycle_capacity_ok(1, &info(true, 0, None, false)));
    // Bin sudah berisi: 60 + 80 > 100 akan menggusur item lama secara permanen. Ditolak
    // (berubah dari putaran 1, yang mengizinkannya).
    assert!(!recycle_capacity_ok(60, &info(true, 80, Some(100), false)));
    assert!(recycle_capacity_ok(20, &info(true, 80, Some(100), false)));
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

#[test]
fn r28a_ac17a_batch_tidak_boleh_memicu_penggusuran() {
    let i = info(true, 30, Some(100), false);
    // Tiap file muat sendiri, tetapi totalnya (40+40+... ) melewati sisa 70.
    assert!(recycle_batch_ok(70, &i));
    assert!(!recycle_batch_ok(71, &i));
    // Total batch di atas kapasitas penuh.
    assert!(!recycle_batch_ok(101, &info(true, 0, Some(100), false)));
    // Tidak overflow.
    assert!(!recycle_batch_ok(u64::MAX, &i));
    assert!(!recycle_batch_ok(1, &info(true, u64::MAX, Some(100), false)));
    assert!(!recycle_batch_ok(1, &info(false, 0, Some(100), false)));
    assert!(!recycle_batch_ok(1, &info(true, 0, Some(100), true)));
}

fn reg() -> RecycleRegistry {
    RecycleRegistry {
        guid_ok: true,
        max_capacity_mb: RegVal::Missing,
        nuke_on_delete: RegVal::Missing,
        policy_no_recycle: [RegVal::Missing; 2],
        policy_size_pct: [RegVal::Missing; 2],
    }
}

#[test]
fn r28a_ac17a_registry_default_dan_nilai_normal() {
    let mb = 1024 * 1024u64;
    assert_eq!(combine_recycle_registry(1000 * mb, &reg()), (Some(50 * mb), false));
    let r = RecycleRegistry { max_capacity_mb: RegVal::Value(300), nuke_on_delete: RegVal::Value(0), ..reg() };
    assert_eq!(combine_recycle_registry(1000 * mb, &r), (Some(300 * mb), false));
    let r = RecycleRegistry { nuke_on_delete: RegVal::Value(1), ..reg() };
    assert!(combine_recycle_registry(1000 * mb, &r).1);
}

#[test]
fn r28a_ac17a_registry_gagal_tertutup() {
    let mb = 1024 * 1024u64;
    let t = 1000 * mb;
    // GUID tidak didapat (drive subst): tolak.
    assert_eq!(combine_recycle_registry(t, &RecycleRegistry { guid_ok: false, ..reg() }), (Some(0), true));
    // Error baca (bukan "tidak ada"): tolak.
    assert_eq!(combine_recycle_registry(t, &RecycleRegistry { max_capacity_mb: RegVal::Error, ..reg() }).0, Some(0));
    assert!(combine_recycle_registry(t, &RecycleRegistry { nuke_on_delete: RegVal::Error, ..reg() }).1);
    assert!(combine_recycle_registry(t, &RecycleRegistry { policy_no_recycle: [RegVal::Missing, RegVal::Error], ..reg() }).1);
    assert_eq!(
        combine_recycle_registry(t, &RecycleRegistry { policy_size_pct: [RegVal::Error, RegVal::Missing], ..reg() }).0,
        Some(0)
    );
}

#[test]
fn r28a_ac17a_kebijakan_grup_policies_explorer() {
    let mb = 1024 * 1024u64;
    let t = 1000 * mb;
    // NoRecycleFiles != 0 di HKCU atau HKLM: nuke.
    for idx in 0..2 {
        let mut p = [RegVal::Missing; 2];
        p[idx] = RegVal::Value(1);
        assert!(combine_recycle_registry(t, &RecycleRegistry { policy_no_recycle: p, ..reg() }).1);
        p[idx] = RegVal::Value(0);
        assert!(!combine_recycle_registry(t, &RecycleRegistry { policy_no_recycle: p, ..reg() }).1);
    }
    // RecycleBinSize 2% membatasi batas 300 MB menjadi 20 MB; yang lebih kecil menang.
    let r = RecycleRegistry {
        max_capacity_mb: RegVal::Value(300),
        policy_size_pct: [RegVal::Value(2), RegVal::Missing],
        ..reg()
    };
    assert_eq!(combine_recycle_registry(t, &r).0, Some(20 * mb));
    // Persen lebih besar dari batas registry: batas registry tetap.
    let r = RecycleRegistry { max_capacity_mb: RegVal::Value(30), policy_size_pct: [RegVal::Missing, RegVal::Value(50)], ..reg() };
    assert_eq!(combine_recycle_registry(t, &r).0, Some(30 * mb));
}

#[test]
fn r28a_ac17a_kunci_registry_dari_nama_volume() {
    let pre = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\";
    let g = "{0a1b2c3d-1111-2222-3333-444455556666}";
    assert_eq!(
        bitbucket_key_from_volume_name(&format!("\\\\?\\Volume{g}\\")),
        Some(format!("{pre}{g}"))
    );
    assert_eq!(bitbucket_key_from_volume_name(&format!("\\\\?\\Volume{g}")), Some(format!("{pre}{g}")));
    for bad in ["", "C:\\", "\\\\?\\Volume{}\\", "\\\\?\\Volume{zz}\\", "\\\\?\\Volume0a1b\\", "\\\\?\\Volume{abc\\", "Volume{abc}"] {
        assert_eq!(bitbucket_key_from_volume_name(bad), None, "{bad}");
    }
}

#[test]
fn r28a_ac17a_kueri_bin_gagal_tertutup() {
    assert_eq!(bin_usage(Ok((500, 3))), (500, 3, false));
    assert_eq!(bin_usage(Ok((-1, -1))), (0, 0, false));
    // Gagal: ditandai, bukan "bin kosong" yang diam-diam lolos.
    assert_eq!(bin_usage(Err(())), (0, 0, true));
    let mut i = info(true, 0, Some(100), false);
    assert!(recycle_batch_ok(10, &i));
    i.query_failed = true;
    assert!(!recycle_batch_ok(10, &i));
    assert!(!recycle_batch_ok(0, &i));
}
