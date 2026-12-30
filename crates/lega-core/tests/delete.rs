//! Hapus aman: Recycle Bin, karantina, kosongkan, urungkan (R-12, R-28, R-28a, R-31,
//! R-31a, R-32, R-33, R-34, AC-7, AC-16, AC-17, AC-17a).
//!
//! Semua fixture sintetis di folder sementara. Test non-`#[ignore]` TIDAK menyentuh
//! Recycle Bin asli: jalur recycle hanya diuji sampai gerbang (terlindungi, kapasitas),
//! dan karantina memakai `quarantine_in` dengan akar di folder sementara supaya tidak
//! menulis ke root drive.

mod common;

use common::Fixture;
use lega_core::drives::{DriveInfo, DriveKind, RecycleInfo};
use lega_core::ops::delete::{
    BinDiharapkan, IsiOperasi, cek_isi_bin, cek_sidik, delete_to_recycle, empty_quarantine, kosongkan_terperiksa, mark_recycle_emptied, periksa_karantina, quarantine, quarantine_in, undo,
};
use lega_core::ops::{OpError, SkipReason, Target, normalize_selection, restat};
use lega_core::{Journal, OpItem, OpKind, OpStatus, ProtectCtx};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

/// 2000-02-29 03:04:05 UTC (hari kabisat, untuk menguji format waktu).
const SEKARANG: i64 = 951_793_445;
const TS: &str = "20000229-030405";

/// Konteks dengan drive sistem palsu `Q:`: folder sementara di drive lain tidak terlindungi.
fn ctx_bebas() -> ProtectCtx {
    ProtectCtx::new(Path::new("Q:\\"), Path::new("Q:\\Windows"), Path::new("Q:\\Users\\uji"), Path::new("Q:\\Users"))
}

fn akar_drive(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => out.push(c.as_os_str()),
            _ => break,
        }
    }
    out
}

/// Konteks yang menganggap `root` sebagai folder Windows: isinya terlindungi.
fn ctx_terlindungi(root: &Path) -> ProtectCtx {
    let drive = akar_drive(root);
    ProtectCtx::new(&drive, root, &drive.join("Users").join("uji"), &drive.join("Users"))
}

fn drive_uji(root: &Path, max_bytes: Option<u64>) -> DriveInfo {
    DriveInfo {
        root: akar_drive(root),
        label: String::new(),
        kind: DriveKind::Lokal,
        fs: "NTFS".into(),
        total: 1 << 40,
        free: 1 << 39,
        recycle: RecycleInfo { supported: true, size: 0, items: 0, max_bytes, nuke_on_delete: false, query_failed: false },
        volume: Some("uji".into()),
    }
}

fn target(p: &Path) -> Target {
    Target::from_path(p).expect("target")
}

fn alasan(skipped: &[(PathBuf, SkipReason)], p: &Path) -> Option<SkipReason> {
    skipped.iter().find(|(q, _)| q == p).map(|(_, r)| r.clone())
}

struct Uji {
    fx: Fixture,
    jdir: tempfile::TempDir,
}

impl Uji {
    fn new() -> Uji {
        Uji { fx: Fixture::new(), jdir: tempfile::tempdir().unwrap() }
    }
    fn journal(&self) -> Journal {
        Journal::open(self.jdir.path()).unwrap()
    }
    fn karantina(&self) -> PathBuf {
        self.fx.path().join(".lega-karantina")
    }
}

#[test]
fn r12_ac7_hapus_menolak_terlindungi() {
    let u = Uji::new();
    let a = u.fx.file("sub/a.txt", 10);
    let j = u.journal();
    let ctx = ctx_terlindungi(u.fx.path());
    let drives = [drive_uji(u.fx.path(), Some(u64::MAX / 4))];
    let r = delete_to_recycle(vec![target(&a)], &drives, &ctx, &j).unwrap();
    assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::Terlindungi));
    assert!(r.done.is_empty());
    assert_eq!(r.op_id, 0, "tidak ada yang dikerjakan, tidak ada entri riwayat");
    assert!(a.exists(), "file terlindungi harus tetap ada");
    assert!(j.list().unwrap().is_empty());
}

#[test]
fn r12_ac7_karantina_menolak_terlindungi() {
    let u = Uji::new();
    let a = u.fx.file("sub/a.txt", 10);
    let j = u.journal();
    let ctx = ctx_terlindungi(u.fx.path());
    for r in [
        quarantine(vec![target(&a)], &ctx, &j, SEKARANG).unwrap(),
        quarantine_in(vec![target(&a)], &ctx, &j, SEKARANG, u.fx.path()).unwrap(),
    ] {
        assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::Terlindungi));
        assert!(r.done.is_empty());
    }
    assert!(a.exists());
    assert!(!u.karantina().exists());
    assert!(j.list().unwrap().is_empty());
}

#[test]
fn r32_ac17_karantina_dan_urungkan() {
    let u = Uji::new();
    let a = u.fx.file("sub/a.txt", 10);
    let b = u.fx.file("b.txt", 7);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a), target(&b)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.bytes, 17);
    let tujuan_a = u.karantina().join(TS).join("sub").join("a.txt");
    assert!(!a.exists());
    assert!(tujuan_a.exists(), "a harus ada di karantina: {}", tujuan_a.display());
    assert!(u.karantina().join(TS).join("b.txt").exists());

    let e = j.get(r.op_id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::Selesai);
    assert_eq!(e.kind, OpKind::Karantina { root: u.karantina().join(TS) });
    assert!(e.items.iter().all(|i| i.ok));
    assert!(e.items.iter().any(|i| i.from == a && i.to.as_deref() == Some(tujuan_a.as_path())));

    let un = undo(r.op_id, &j).unwrap();
    assert!(un.skipped.is_empty(), "{:?}", un.skipped);
    assert!(un.renamed.is_empty());
    assert_eq!(fs::read(&a).unwrap().len(), 10);
    assert_eq!(fs::read(&b).unwrap().len(), 7);
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Diurungkan);
    assert!(!u.karantina().exists(), "folder karantina kosong dirapikan");

    let lagi = undo(r.op_id, &j);
    assert!(matches!(lagi, Err(OpError::TidakBisaDiurungkan(_))), "{lagi:?}");
}

#[test]
fn r32_karantina_folder_waktu_bentrok_diberi_akhiran() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 3);
    // Folder waktu yang sama sudah ada (operasi lain di detik yang sama): tidak dipakai bersama.
    let lain = u.fx.file(&format!(".lega-karantina/{TS}/a.txt"), 99);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(fs::read(&lain).unwrap().len(), 99, "isi karantina lain tidak tertimpa");
    let tujuan = u.karantina().join(format!("{TS} (2)")).join("a.txt");
    assert_eq!(fs::read(&tujuan).unwrap().len(), 3);
}

#[test]
fn r34_urungkan_karantina_path_asal_terisi_diberi_akhiran() {
    let u = Uji::new();
    let a = u.fx.file("sub/a.txt", 10);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert_eq!(r.done.len(), 1);
    fs::write(&a, b"baru").unwrap();
    let un = undo(r.op_id, &j).unwrap();
    let kedua = u.fx.p("sub/a (2).txt");
    assert_eq!(fs::read(&a).unwrap(), b"baru", "file baru di path asal tidak tertimpa");
    assert_eq!(fs::read(&kedua).unwrap().len(), 10);
    assert_eq!(un.renamed, vec![(a.clone(), kedua.clone())]);
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Diurungkan);
}

#[test]
fn r31_ac17_kosongkan_karantina() {
    let u = Uji::new();
    let a = u.fx.file("sub/a.txt", 10);
    let d = u.fx.file("folder/dalam/c.bin", 5);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a), target(&u.fx.p("folder"))], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert!(!d.exists());

    let bytes = empty_quarantine(r.op_id, &ctx_bebas(), &j).unwrap();
    assert_eq!(bytes, 15);
    assert!(!u.karantina().join(TS).exists(), "folder karantina operasi ini hilang");
    assert!(!u.karantina().exists());
    assert_eq!(
        j.get(r.op_id).unwrap().unwrap().status,
        OpStatus::TidakBisaDiurungkan { alasan: "Karantina sudah dikosongkan".into() }
    );
    assert!(matches!(undo(r.op_id, &j), Err(OpError::TidakBisaDiurungkan(_))));
    assert!(empty_quarantine(r.op_id, &ctx_bebas(), &j).is_err(), "kosongkan dua kali ditolak");
}

#[test]
fn r31_kosongkan_karantina_hanya_path_tercatat() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    // File yang tidak tercatat di entri ini (mis. ditaruh pengguna) tidak ikut dihapus.
    let asing = u.fx.file(&format!(".lega-karantina/{TS}/asing.txt"), 6);
    let bytes = empty_quarantine(r.op_id, &ctx_bebas(), &j).unwrap();
    assert_eq!(bytes, 4);
    assert!(asing.exists());
    assert!(!u.karantina().join(TS).join("a.txt").exists());
}

#[test]
fn r31_kosongkan_karantina_menolak_path_di_luar_karantina() {
    // Entri riwayat yang rusak/diubah: `to` menunjuk ke luar karantina. Tidak boleh dihapus.
    let u = Uji::new();
    let korban = u.fx.file("penting.txt", 8);
    let j = u.journal();
    let root = u.karantina().join(TS);
    let item = OpItem { from: u.fx.p("x.txt"), to: Some(korban.clone()), size: 8, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Karantina { root }, std::slice::from_ref(&item)).unwrap();
    j.finish(id, vec![item], OpStatus::Selesai).unwrap();
    let hasil = empty_quarantine(id, &ctx_bebas(), &j);
    assert!(hasil.is_err(), "{hasil:?}");
    assert!(korban.exists(), "path di luar karantina tidak boleh dihapus");
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Selesai);
}

#[cfg(windows)]
#[test]
fn r31_kosongkan_karantina_tidak_mengikuti_junction() {
    let u = Uji::new();
    let penting = u.fx.file("luar/penting.txt", 12);
    u.fx.file("d/isi.txt", 3);
    u.fx.junction("d\\j", "luar");
    assert!(u.fx.p("d/j/penting.txt").exists(), "junction terpasang");
    let j = u.journal();
    let r = quarantine_in(vec![target(&u.fx.p("d"))], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    let jq = u.karantina().join(TS).join("d").join("j");
    assert!(jq.join("penting.txt").exists(), "junction ikut pindah sebagai tautan");

    let bytes = empty_quarantine(r.op_id, &ctx_bebas(), &j).unwrap();
    assert_eq!(bytes, 3, "isi target junction tidak dihitung");
    assert!(fs::symlink_metadata(&jq).is_err(), "junction dihapus sebagai tautan");
    assert_eq!(fs::read(&penting).unwrap().len(), 12, "isi target junction harus selamat");
}

#[test]
fn r28a_ac17a_terlalu_besar_ditolak() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 10);
    let j = u.journal();
    let drives = [drive_uji(u.fx.path(), Some(1))];
    let r = delete_to_recycle(vec![target(&a)], &drives, &ctx_bebas(), &j).unwrap();
    assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::TerlaluBesarUntukRecycleBin));
    assert_eq!(SkipReason::TerlaluBesarUntukRecycleBin.to_string(), "Terlalu besar untuk Recycle Bin");
    assert!(a.exists());
    assert_eq!(r.op_id, 0);
    assert!(j.list().unwrap().is_empty());
}

#[test]
fn r28a_ac17a_drive_tidak_dikenal_atau_tanpa_bin_ditolak() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 10);
    let j = u.journal();
    let mut tanpa_bin = drive_uji(u.fx.path(), Some(u64::MAX / 4));
    tanpa_bin.recycle.supported = false;
    for drives in [vec![], vec![tanpa_bin]] {
        let r = delete_to_recycle(vec![target(&a)], &drives, &ctx_bebas(), &j).unwrap();
        assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::TerlaluBesarUntukRecycleBin));
    }
    assert!(a.exists());
}

#[test]
fn r28a_ac17a_kapasitas_dihitung_per_batch_bukan_per_file() {
    // Tiap file lolos sendiri-sendiri (600.000 + margin 1 MiB <= 2.000.000), tapi berdua
    // tidak: seluruh batch drive itu ditolak, tidak sebagian.
    let u = Uji::new();
    let a = u.fx.file("a.bin", 600_000);
    let b = u.fx.file("b.bin", 600_000);
    let j = u.journal();
    let drives = [drive_uji(u.fx.path(), Some(2_000_000))];
    let r = delete_to_recycle(vec![target(&a), target(&b)], &drives, &ctx_bebas(), &j).unwrap();
    assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
    assert!(r.skipped.iter().all(|(_, s)| *s == SkipReason::TerlaluBesarUntukRecycleBin));
    assert!(a.exists() && b.exists());
}

#[cfg(windows)]
#[test]
fn rf_file_terkunci_dilewati() {
    use std::os::windows::fs::OpenOptionsExt;
    let u = Uji::new();
    let a = u.fx.file("a.txt", 5);
    let b = u.fx.file("b.txt", 6);
    let (ta, tb) = (target(&a), target(&b));
    let _kunci = fs::OpenOptions::new().read(true).share_mode(0).open(&a).unwrap();
    assert!(matches!(restat(&ta), Err(SkipReason::SedangDipakai(_))));
    let j = u.journal();
    let r = quarantine_in(vec![ta, tb], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    let s = alasan(&r.skipped, &a).expect("a dilewati");
    assert!(matches!(s, SkipReason::SedangDipakai(_)), "{s:?}");
    assert_eq!(s.to_string(), "Sedang dipakai aplikasi lain");
    assert_eq!(r.done.len(), 1);
    assert_eq!(r.done[0].from, b);
    assert!(a.exists() && !b.exists());
}

#[test]
fn rf_berubah_sejak_dipindai() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 5);
    let b = u.fx.file("b.txt", 5);
    let (ta, tb) = (target(&a), target(&b));
    fs::write(&a, b"isi yang lebih panjang").unwrap(); // ukuran berubah
    let f = fs::OpenOptions::new().write(true).open(&b).unwrap(); // hanya mtime berubah
    f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)).unwrap();
    drop(f);
    assert_eq!(restat(&ta), Err(SkipReason::BerubahSejakDipindai));
    assert_eq!(restat(&tb), Err(SkipReason::BerubahSejakDipindai));
    assert_eq!(SkipReason::BerubahSejakDipindai.to_string(), "Berubah sejak dipindai");

    let hilang = Target { path: u.fx.p("tidak-ada.txt"), size: 1, mtime: 0 };
    assert_eq!(restat(&hilang), Err(SkipReason::Hilang));
    assert_eq!(SkipReason::Hilang.to_string(), "File sudah tidak ada");

    let j = u.journal();
    let r = quarantine_in(vec![ta, tb, hilang], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert_eq!(r.skipped.len(), 3);
    assert!(r.done.is_empty());
    assert!(a.exists() && b.exists());
}

#[test]
fn rf_seleksi_tumpang_tindih() {
    let u = Uji::new();
    let a = u.fx.file("d/a.txt", 1);
    let d = u.fx.p("d");
    let lain = u.fx.file("d2/x.txt", 1);
    let besar = PathBuf::from(d.to_string_lossy().to_uppercase());
    let out = normalize_selection(vec![target(&a), target(&d), target(&lain), target(&d), Target { path: besar.join("a.txt"), size: 1, mtime: 0 }]);
    let paths: Vec<PathBuf> = out.into_iter().map(|t| t.path).collect();
    assert_eq!(paths, vec![d, lain], "anak folder terpilih dan duplikat dibuang; `d2` bukan anak `d`");
}

#[test]
fn r33_begin_gagal_tidak_menyentuh_apa_pun() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 5);
    let j = u.journal();
    // Riwayat tidak bisa ditulis: file riwayat diganti folder.
    let _ = fs::remove_file(u.jdir.path().join("riwayat.jsonl"));
    fs::create_dir(u.jdir.path().join("riwayat.jsonl")).unwrap();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path());
    assert!(matches!(r, Err(OpError::Jurnal(_))), "{r:?}");
    assert!(a.exists());
    assert!(!u.karantina().exists(), "tidak ada folder karantina yang dibuat");
    let drives = [drive_uji(u.fx.path(), Some(u64::MAX / 4))];
    let r = delete_to_recycle(vec![target(&a)], &drives, &ctx_bebas(), &j);
    assert!(matches!(r, Err(OpError::Jurnal(_))), "{r:?}");
    assert!(a.exists());
}

#[test]
fn r31a_tandai_entri_recycle_drive_itu_tidak_bisa_diurungkan() {
    let u = Uji::new();
    let j = u.journal();
    let it = |p: &str| OpItem { from: PathBuf::from(p), to: None, size: 1, ok: true, error: None, dipulihkan: None };
    let c = j.begin(OpKind::Recycle, &[it("C:\\data\\a.txt")]).unwrap();
    j.finish(c, vec![it("C:\\data\\a.txt")], OpStatus::Selesai).unwrap();
    let d = j.begin(OpKind::Recycle, &[it("D:\\data\\b.txt")]).unwrap();
    j.finish(d, vec![it("D:\\data\\b.txt")], OpStatus::Selesai).unwrap();
    let sudah = j.begin(OpKind::Recycle, &[it("c:\\data\\x.txt")]).unwrap();
    j.finish(sudah, vec![it("c:\\data\\x.txt")], OpStatus::Selesai).unwrap();
    j.set_status(sudah, OpStatus::Diurungkan).unwrap();
    let k = j.begin(OpKind::Karantina { root: PathBuf::from("C:\\.lega-karantina\\x") }, &[it("C:\\data\\k.txt")]).unwrap();
    j.finish(k, vec![it("C:\\data\\k.txt")], OpStatus::Selesai).unwrap();

    assert_eq!(mark_recycle_emptied(Path::new("c:\\"), &j).unwrap(), 1);
    let dikosongkan = OpStatus::TidakBisaDiurungkan { alasan: "Recycle Bin sudah dikosongkan".into() };
    assert_eq!(j.get(c).unwrap().unwrap().status, dikosongkan);
    assert_eq!(j.get(d).unwrap().unwrap().status, OpStatus::Selesai, "drive lain tidak tersentuh");
    assert_eq!(j.get(sudah).unwrap().unwrap().status, OpStatus::Diurungkan);
    assert_eq!(j.get(k).unwrap().unwrap().status, OpStatus::Selesai, "karantina bukan Recycle Bin");
}

#[test]
fn r34_urungkan_entri_tak_dikenal_atau_tak_bisa_jelas_ditolak() {
    let u = Uji::new();
    let j = u.journal();
    assert!(matches!(undo(42, &j), Err(OpError::EntriTidakAda(42))));
    let id = j.begin(OpKind::Recycle, &[]).unwrap();
    j.set_status(id, OpStatus::TidakBisaDiurungkan { alasan: "Recycle Bin sudah dikosongkan".into() }).unwrap();
    match undo(id, &j) {
        Err(e @ OpError::TidakBisaDiurungkan(_)) => assert!(e.to_string().contains("Recycle Bin sudah dikosongkan")),
        lain => panic!("{lain:?}"),
    }
}

/// Menyentuh Recycle Bin asli, tapi hanya file sementara buatan test ini sendiri.
/// Jalankan manual: `cargo test -p lega-core --test delete r28_r34_ac16 -- --ignored`.
#[cfg(windows)]
#[test]
#[ignore = "menyentuh Recycle Bin asli; jalankan manual"]
fn r28_r34_ac16_recycle_dan_pulihkan() {
    let u = Uji::new();
    let nama = format!("lega-uji-recycle-{}.txt", std::process::id());
    let a = u.fx.file(&nama, 1234);
    let j = u.journal();
    let drives = lega_core::drives::list_drives();
    let r = delete_to_recycle(vec![target(&a)], &drives, &ctx_bebas(), &j).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.done.len(), 1);
    assert!(!a.exists(), "file masuk Recycle Bin");
    let e = j.get(r.op_id).unwrap().unwrap();
    assert_eq!(e.kind, OpKind::Recycle);
    assert!(e.items[0].to.is_some(), "id Recycle Bin tercatat: {:?}", e.items[0]);

    let un = undo(r.op_id, &j).unwrap();
    assert!(un.skipped.is_empty(), "{:?}", un.skipped);
    assert_eq!(fs::read(&a).unwrap().len(), 1234, "file pulih ke path asli");
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Diurungkan);
}

/// JANGAN DIJALANKAN di mesin pemilik: mengosongkan SELURUH Recycle Bin drive folder
/// sementara, termasuk item yang dihapus di luar Lega. Dijaga dua lapis: `#[ignore]` dan
/// variabel lingkungan `LEGA_UJI_KOSONGKAN_RECYCLE_BIN=ya` (tanpa itu test keluar lebih
/// dulu), supaya `cargo test -- --ignored` tidak mengosongkannya tanpa sengaja.
#[cfg(windows)]
#[test]
#[ignore = "MENGOSONGKAN Recycle Bin asli; hanya di mesin uji sekali pakai"]
fn r31a_kosongkan_recycle_bin() {
    if std::env::var("LEGA_UJI_KOSONGKAN_RECYCLE_BIN").as_deref() != Ok("ya") {
        eprintln!("dilewati: set LEGA_UJI_KOSONGKAN_RECYCLE_BIN=ya hanya di mesin uji sekali pakai");
        return;
    }
    let u = Uji::new();
    let a = u.fx.file("a.bin", 1 << 20);
    let j = u.journal();
    let drives = lega_core::drives::list_drives();
    let r = delete_to_recycle(vec![target(&a)], &drives, &ctx_bebas(), &j).unwrap();
    assert_eq!(r.done.len(), 1);
    let _freed = lega_core::ops::delete::empty_recycle_bin(&akar_drive(u.fx.path()), &j).unwrap();
    assert!(matches!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::TidakBisaDiurungkan { .. }));
    assert!(matches!(undo(r.op_id, &j), Err(OpError::TidakBisaDiurungkan(_))));
}

#[test]
fn r31_kosongkan_karantina_abaikan_item_gagal_yang_menunjuk_folder_operasi_lain() {
    // Operasi B mengkarantina b.txt. Entri A (gagal, ok=false) kebetulan merencanakan tujuan
    // yang sama (folder waktu bentrok). Mengosongkan A tidak boleh menghapus milik B.
    let u = Uji::new();
    let b = u.fx.file("b.txt", 9);
    let j = u.journal();
    let rb = quarantine_in(vec![target(&b)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    let eb = j.get(rb.op_id).unwrap().unwrap();
    let items_a: Vec<OpItem> =
        eb.items.iter().map(|i| OpItem { ok: false, error: Some("Folder karantina tidak bisa dibuat".into()), ..i.clone() }).collect();
    let a = j.begin(eb.kind.clone(), &items_a).unwrap();
    j.finish(a, items_a, OpStatus::Selesai).unwrap();

    let milik_b = u.karantina().join(TS).join("b.txt");
    let un = undo(a, &j).unwrap();
    assert!(un.done.is_empty(), "urungkan A tidak memulihkan milik B");
    assert!(milik_b.exists());
    j.set_status(a, OpStatus::Selesai).unwrap();
    assert_eq!(empty_quarantine(a, &ctx_bebas(), &j).unwrap(), 0);
    assert_eq!(fs::read(&milik_b).unwrap().len(), 9, "isi karantina operasi lain utuh");
}

#[cfg(windows)]
#[test]
fn r31_kosongkan_karantina_menolak_junction_di_folder_waktu() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let korban = u.fx.file("luar/a.txt", 11);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert_eq!(r.done.len(), 1);
    // Folder waktu diganti junction ke `luar`: `<ts>\a.txt` kini menunjuk ke korban.
    fs::rename(u.karantina().join(TS), u.fx.p("asli-ts")).unwrap();
    u.fx.junction(&format!(".lega-karantina\\{TS}"), "luar");
    assert!(u.karantina().join(TS).join("a.txt").exists());

    match empty_quarantine(r.op_id, &ctx_bebas(), &j) {
        Err(OpError::SebagianGagal { bytes, gagal }) => {
            assert_eq!(bytes, 0);
            assert_eq!(gagal.len(), 1);
        }
        lain => panic!("harus ditolak: {lain:?}"),
    }
    assert_eq!(fs::read(&korban).unwrap().len(), 11, "file di balik junction harus selamat");
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Selesai, "status tidak berubah");
    let un = undo(r.op_id, &j).unwrap();
    assert!(un.done.is_empty(), "urungkan juga tidak lewat junction");
    assert!(korban.exists());
}

#[test]
fn r12_ac7_kosongkan_karantina_menolak_terlindungi() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    let hasil = empty_quarantine(r.op_id, &ctx_terlindungi(u.fx.path()), &j);
    assert!(matches!(hasil, Err(OpError::SebagianGagal { bytes: 0, .. })), "{hasil:?}");
    assert!(u.karantina().join(TS).join("a.txt").exists());
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Selesai);
}

#[test]
fn r12_ac7_folder_karantina_terlindungi_ditolak() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let j = u.journal();
    // `.lega-karantina` di root ini dianggap folder Windows; target sendiri tidak terlindungi.
    let drive = akar_drive(u.fx.path());
    // Profil = profil yang memuat folder sementara (bila di bawah `Users`), supaya target
    // sendiri tidak ikut terlindungi sebagai profil pengguna lain.
    let normal: Vec<_> = u.fx.path().strip_prefix(&drive).unwrap().components().collect();
    let profil = match normal.as_slice() {
        [users, nama, ..] if users.as_os_str().eq_ignore_ascii_case("users") => drive.join("Users").join(nama.as_os_str()),
        _ => drive.join("Users").join("uji"),
    };
    let ctx = ProtectCtx::new(&drive, &u.karantina(), &profil, &drive.join("Users"));
    assert!(lega_core::is_protected(&u.karantina(), &ctx) && !lega_core::is_protected(&a, &ctx));
    let r = quarantine_in(vec![target(&a)], &ctx, &j, SEKARANG, u.fx.path()).unwrap();
    assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::Terlindungi));
    assert!(a.exists() && !u.karantina().exists());
}

#[test]
fn r28_hapus_menolak_isi_karantina() {
    let u = Uji::new();
    let x = u.fx.file(".lega-karantina/20000101-000000/x.txt", 3);
    let j = u.journal();
    let drives = [drive_uji(u.fx.path(), Some(u64::MAX / 4))];
    let r = delete_to_recycle(vec![target(&x)], &drives, &ctx_bebas(), &j).unwrap();
    let s = alasan(&r.skipped, &x).expect("ditolak");
    assert_eq!(s.to_string(), "Item karantina dikosongkan lewat Riwayat");
    assert!(x.exists());
    assert_eq!(r.op_id, 0);
}

#[test]
fn r34_urungkan_sebagian_lalu_ulang_tidak_melaporkan_yang_sudah_pulih() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 2);
    let b = u.fx.file("sub2/b.txt", 3);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a), target(&b)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert_eq!(r.done.len(), 2);
    // Induk b tidak bisa dibuat (ada file bernama `sub2`): b gagal, bisa diulang.
    fs::remove_dir(u.fx.p("sub2")).unwrap();
    fs::write(u.fx.p("sub2"), b"penghalang").unwrap();
    let un1 = undo(r.op_id, &j).unwrap();
    assert_eq!(un1.done.len(), 1);
    assert_eq!(un1.skipped.len(), 1);
    assert!(a.exists());
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Selesai, "sebagian: masih bisa diulang");
    assert!(j.get(r.op_id).unwrap().unwrap().items.iter().any(|i| i.from == a && i.dipulihkan.as_deref() == Some(a.as_path())));

    fs::remove_file(u.fx.p("sub2")).unwrap();
    let un2 = undo(r.op_id, &j).unwrap();
    assert!(un2.skipped.is_empty(), "a yang sudah pulih tidak dilaporkan lagi: {:?}", un2.skipped);
    assert_eq!(un2.done.len(), 1);
    assert_eq!(fs::read(&b).unwrap().len(), 3);
    assert_eq!(fs::read(&a).unwrap().len(), 2);
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Diurungkan);
}

/// Entri karantina yang terputus: `a` sempat dipindah, `b` belum. Dibuat manual seperti
/// keadaan setelah crash, lalu jurnal dibuka ulang (status terbaca `TidakSelesai`).
fn entri_terputus(u: &Uji) -> (u64, PathBuf, PathBuf, PathBuf) {
    let a = u.fx.file("a.txt", 5);
    let b = u.fx.file("b.txt", 6);
    let ts = u.karantina().join(TS);
    let item = |p: &Path, n: &str, size| OpItem { from: p.to_path_buf(), to: Some(ts.join(n)), size, ok: false, error: None, dipulihkan: None };
    let id = {
        let j = u.journal();
        j.begin(OpKind::Karantina { root: ts.clone() }, &[item(&a, "a.txt", 5), item(&b, "b.txt", 6)]).unwrap()
    };
    fs::create_dir_all(&ts).unwrap();
    fs::rename(&a, ts.join("a.txt")).unwrap();
    (id, a, b, ts)
}

#[test]
fn r33_r34_urungkan_entri_tidak_selesai() {
    let u = Uji::new();
    let (id, a, b, _) = entri_terputus(&u);
    let j = u.journal();
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::TidakSelesai);
    let un = undo(id, &j).unwrap();
    assert_eq!(un.done.len(), 1);
    assert_eq!(fs::read(&a).unwrap().len(), 5);
    assert_eq!(fs::read(&b).unwrap().len(), 6, "b tidak pernah dipindah, tetap utuh");
    assert_eq!(alasan(&un.skipped, &b).map(|s| s.to_string()).as_deref(), Some("Tidak pernah dipindahkan ke karantina"));
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Diurungkan);
}

#[test]
fn r31_kosongkan_entri_tidak_selesai() {
    let u = Uji::new();
    let (id, a, b, ts) = entri_terputus(&u);
    let j = u.journal();
    assert_eq!(empty_quarantine(id, &ctx_bebas(), &j).unwrap(), 5);
    assert!(!ts.exists() && !a.exists());
    assert_eq!(fs::read(&b).unwrap().len(), 6, "b di tempat asal tidak disentuh");
}

#[test]
fn r32_r34_karantina_unicode_dan_path_panjang() {
    let u = Uji::new();
    let seg = "Fötö 😀 ñame dengan spasi";
    let rel: String = (0..8).map(|_| seg).collect::<Vec<_>>().join("/") + "/berkas é 😀.txt";
    let a = u.fx.file(&rel, 21);
    assert!(a.as_os_str().len() > 260, "path harus > 260 karakter: {}", a.as_os_str().len());
    let j = u.journal();
    let r = quarantine_in(vec![target(&a)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert!(!a.exists());
    assert!(u.karantina().join(TS).join(&rel).exists());
    let un = undo(r.op_id, &j).unwrap();
    assert!(un.skipped.is_empty(), "{:?}", un.skipped);
    assert_eq!(fs::read(&a).unwrap().len(), 21);
    assert!(!u.karantina().exists());
}

fn isi(j: &Journal, id: u64) -> IsiOperasi {
    periksa_karantina(id, j, &AtomicBool::new(false)).unwrap().unwrap().isi().clone()
}

/// Sidik lama ditolak, sidik sekarang diterima.
fn cek_usang(j: &Journal, id: u64, lama: &str) {
    assert!(matches!(cek_sidik(&isi(j, id), lama), Err(OpError::Berubah(_))), "sidik lama harus ditolak");
    cek_sidik(&isi(j, id), &isi(j, id).sidik).unwrap();
}

#[test]
fn r31_isi_karantina_lengkap_sama_dengan_yang_dikosongkan() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let b = u.fx.file("b.txt", 6);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a), target(&b)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    let x = isi(&j, r.op_id);
    assert_eq!((x.jumlah, x.bytes, x.sampel.len()), (2, 10, 2));
    cek_sidik(&isi(&j, r.op_id), &x.sidik).unwrap();
    assert_eq!(empty_quarantine(r.op_id, &ctx_bebas(), &j).unwrap(), x.bytes);
}

#[test]
fn r31_isi_karantina_terputus_hanya_yang_sempat_dipindah() {
    let u = Uji::new();
    let (id, _, b, ts) = entri_terputus(&u);
    let j = u.journal();
    let x = isi(&j, id);
    assert_eq!((x.jumlah, x.bytes), (1, 5));
    assert!(x.sampel.iter().all(|i| i.from != b), "b tidak pernah dipindah");
    // b menyusul masuk karantina sebelum pengguna mengonfirmasi: ditolak.
    fs::rename(&b, ts.join("b.txt")).unwrap();
    assert_eq!(isi(&j, id).jumlah, 2);
    cek_usang(&j, id, &x.sidik);
}

#[test]
fn r31_isi_karantina_sesudah_urungkan_sebagian_tidak_menghitung_yang_sudah_pulih() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let b = u.fx.file("x/b.txt", 6);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a), target(&b)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    let lama = isi(&j, r.op_id);
    // Folder asal b diganti file, jadi b tidak bisa dipulihkan; a pulih.
    fs::remove_dir(u.fx.p("x")).unwrap();
    u.fx.file("x", 1);
    let un = undo(r.op_id, &j).unwrap();
    assert_eq!(un.done.len(), 1, "{:?}", un.skipped);
    let x = isi(&j, r.op_id);
    assert_eq!((x.jumlah, x.bytes), (1, 6));
    assert_eq!(x.sampel[0].from, b);
    cek_usang(&j, r.op_id, &lama.sidik);
    assert_eq!(empty_quarantine(r.op_id, &ctx_bebas(), &j).unwrap(), 6);
    assert!(a.exists());
}

#[test]
fn r31_isi_karantina_sesudah_sebagian_dikosongkan_hanya_menghitung_sisanya() {
    let u = Uji::new();
    let a = u.fx.file("a.txt", 4);
    let b = u.fx.file("b.txt", 6);
    let j = u.journal();
    let r = quarantine_in(vec![target(&a), target(&b)], &ctx_bebas(), &j, SEKARANG, u.fx.path()).unwrap();
    let lama = isi(&j, r.op_id);
    fs::remove_file(u.karantina().join(TS).join("a.txt")).unwrap();
    let x = isi(&j, r.op_id);
    assert_eq!((x.jumlah, x.bytes), (1, 6));
    cek_usang(&j, r.op_id, &lama.sidik);
}

#[test]
fn r31a_cek_isi_bin_menolak_setiap_perbedaan() {
    let dasar = || {
        let mut d = drive_uji(Path::new("C:\\"), None);
        d.recycle.size = 100;
        d.recycle.items = 3;
        d
    };
    let harap = BinDiharapkan { volume: Some("uji".into()), bytes: Some(100), items: Some(3) };
    cek_isi_bin(Some(&dasar()), &harap).unwrap();
    let ubah: [fn(&mut DriveInfo); 7] = [
        |d| d.volume = Some("lain".into()),
        |d| d.volume = None,
        |d| d.recycle.size = 101,
        |d| d.recycle.items = 4,
        |d| d.recycle.query_failed = true,
        |d| d.recycle.supported = false,
        |d| d.recycle.nuke_on_delete = true,
    ];
    for (n, f) in ubah.iter().enumerate() {
        let mut d = dasar();
        f(&mut d);
        assert!(matches!(cek_isi_bin(Some(&d), &harap), Err(OpError::Berubah(_))), "kasus {n}");
    }
    assert!(cek_isi_bin(None, &harap).is_err(), "drive hilang");
    // Ukuran dan jumlah "Tidak tersedia" tetap terikat ke medianya.
    let mut buta = dasar();
    buta.recycle.query_failed = true;
    let harap = BinDiharapkan { volume: Some("uji".into()), bytes: None, items: None };
    cek_isi_bin(Some(&buta), &harap).unwrap();
    assert!(cek_isi_bin(Some(&dasar()), &harap).is_err(), "angkanya muncul: dialog tidak lagi benar");
    buta.volume = Some("lain".into());
    assert!(cek_isi_bin(Some(&buta), &harap).is_err());
    // Tanpa identitas di kedua sisi pun ditolak.
    buta.volume = None;
    assert!(cek_isi_bin(Some(&buta), &BinDiharapkan { volume: None, bytes: None, items: None }).is_err());
}

/// Folder `d` berisi a (3) dan b (4) yang dikarantina; mengembalikan (id, path folder di karantina).
fn folder_dikarantina(u: &Uji, j: &Journal) -> (u64, PathBuf) {
    u.fx.file("d/a.txt", 3);
    u.fx.file("d/sub/b.txt", 4);
    let r = quarantine_in(vec![target(&u.fx.p("d"))], &ctx_bebas(), j, SEKARANG, u.fx.path()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    (r.op_id, u.karantina().join(TS).join("d"))
}
fn tulis(p: &Path, n: usize) {
    fs::write(p, vec![b'x'; n]).unwrap();
}
/// Waktu ubah digeser supaya penggantian dengan ukuran yang sama terlihat, tanpa bergantung pada ketelitian jam.
fn geser_waktu(p: &Path) {
    fs::File::options().write(true).open(p).unwrap().set_modified(SystemTime::now() + Duration::from_secs(60)).unwrap();
}

#[test]
fn r31_isi_karantina_dibaca_dari_disk_dan_yang_ditambahkan_disebut() {
    let u = Uji::new();
    let (id, d) = {
        let j = u.journal();
        folder_dikarantina(&u, &j)
    };
    let j = u.journal(); // catatan isinya bertahan sesudah aplikasi ditutup
    let lama = isi(&j, id);
    assert_eq!((lama.jumlah, lama.berkas, lama.bytes, lama.ditambah, lama.hilang), (1, 2, 7, 0, 0));
    assert_eq!(lama.ubah_di, None);
    tulis(&d.join("sub").join("baru.txt"), 100);
    let x = isi(&j, id);
    assert_eq!((x.jumlah, x.berkas, x.bytes, x.ditambah, x.hilang), (1, 3, 107, 1, 0));
    assert_eq!(x.ubah_di.as_deref(), Some(d.as_path()));
    cek_usang(&j, id, &lama.sidik);
}

#[test]
fn r31_isi_karantina_file_diganti_berukuran_sama_dan_file_hilang_terlihat() {
    let u = Uji::new();
    let j = u.journal();
    let (id, d) = folder_dikarantina(&u, &j);
    let lama = isi(&j, id);
    tulis(&d.join("a.txt"), 3);
    geser_waktu(&d.join("a.txt"));
    let x = isi(&j, id);
    assert_eq!((x.berkas, x.bytes, x.ditambah, x.hilang), (2, 7, 1, 0));
    cek_usang(&j, id, &lama.sidik);
    fs::remove_file(d.join("sub").join("b.txt")).unwrap();
    let y = isi(&j, id);
    assert_eq!((y.berkas, y.bytes, y.ditambah, y.hilang), (1, 3, 1, 1));
    cek_usang(&j, id, &x.sidik);
}

#[test]
fn r31_junction_di_dalam_karantina_tidak_diikuti_saat_dihitung_dan_dikosongkan() {
    let u = Uji::new();
    let j = u.journal();
    let (id, _) = folder_dikarantina(&u, &j);
    let penting = u.fx.file("luar/penting.txt", 500);
    u.fx.junction(&format!(".lega-karantina\\{TS}\\d\\j"), "luar");
    let x = isi(&j, id);
    assert_eq!((x.berkas, x.bytes, x.ditambah), (3, 7, 1), "tautannya tercatat baru, isi targetnya tidak dihitung");
    assert_eq!(empty_quarantine(id, &ctx_bebas(), &j).unwrap(), 7);
    assert_eq!(fs::read(&penting).unwrap().len(), 500);
    assert!(!u.karantina().exists());
}

#[test]
fn r31_yang_muncul_atau_berubah_sesudah_diperiksa_selamat_dan_dilaporkan() {
    let u = Uji::new();
    let j = u.journal();
    let (id, d) = folder_dikarantina(&u, &j);
    let p = periksa_karantina(id, &j, &AtomicBool::new(false)).unwrap().unwrap();
    tulis(&d.join("sub").join("menyusul.txt"), 9);
    tulis(&d.join("a.txt"), 3);
    geser_waktu(&d.join("a.txt"));
    match kosongkan_terperiksa(&p, &ctx_bebas(), &j) {
        Err(OpError::SebagianGagal { bytes, gagal }) => {
            assert_eq!(bytes, 4, "hanya b yang masih seperti diperiksa");
            assert_eq!(gagal.len(), 1);
            assert_eq!(gagal[0].0, d);
        }
        lain => panic!("{lain:?}"),
    }
    assert!(!d.join("sub").join("b.txt").exists());
    assert!(d.join("sub").join("menyusul.txt").exists() && d.join("a.txt").exists());
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Selesai, "sisanya masih bisa diurungkan");
    // Dialog berikutnya menyebut ukuran yang benar-benar tersisa.
    let sisa = isi(&j, id);
    assert_eq!((sisa.berkas, sisa.bytes), (2, 12));
}

#[test]
fn r31_folder_yang_diganti_junction_sesudah_diperiksa_tidak_menelan_targetnya() {
    let u = Uji::new();
    let j = u.journal();
    let (id, d) = folder_dikarantina(&u, &j);
    let p = periksa_karantina(id, &j, &AtomicBool::new(false)).unwrap().unwrap();
    let korban = u.fx.file("luar/b.txt", 4);
    fs::rename(d.join("sub"), u.fx.p("asli-sub")).unwrap();
    u.fx.junction(&format!(".lega-karantina\\{TS}\\d\\sub"), "luar");
    assert!(kosongkan_terperiksa(&p, &ctx_bebas(), &j).is_err());
    assert!(korban.exists(), "isi target junction harus selamat");
}

#[test]
fn r31_bagian_yang_tidak_bisa_dibaca_disebut_bukan_dihitung_nol() {
    let u = Uji::new();
    let korban = u.fx.file("penting.txt", 8);
    let j = u.journal();
    let id = j
        .begin(OpKind::Karantina { root: u.karantina().join(TS) }, &[OpItem { from: u.fx.p("x.txt"), to: Some(korban.clone()), size: 8, ok: true, error: None, dipulihkan: None }])
        .unwrap();
    j.finish(id, j.get(id).unwrap().unwrap().items, OpStatus::Selesai).unwrap();
    let x = isi(&j, id);
    assert_eq!((x.jumlah, x.berkas, x.bytes), (1, 0, 0));
    assert_eq!(x.tak_terbaca, vec![korban]);
}

#[test]
fn r31_tanpa_catatan_isi_ukuran_yang_berbeda_tetap_disebut() {
    let u = Uji::new();
    let ts = u.karantina().join(TS);
    let a = u.fx.file(&format!(".lega-karantina/{TS}/a.txt"), 20);
    let j = u.journal();
    let item = OpItem { from: u.fx.p("a.txt"), to: Some(a), size: 5, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Karantina { root: ts }, std::slice::from_ref(&item)).unwrap();
    j.finish(id, vec![item], OpStatus::Selesai).unwrap();
    let x = isi(&j, id);
    assert!(x.ukuran_beda);
    assert_eq!((x.bytes, x.ditambah), (20, 0));
}

#[test]
fn r31_penelusuran_karantina_bisa_dibatalkan() {
    let u = Uji::new();
    let j = u.journal();
    let (id, _) = folder_dikarantina(&u, &j);
    assert!(periksa_karantina(id, &j, &AtomicBool::new(true)).unwrap().is_none());
}

fn jadikan_baca_saja(p: &Path) {
    let mut izin = fs::metadata(p).unwrap().permissions();
    izin.set_readonly(true);
    fs::set_permissions(p, izin).unwrap();
}

#[test]
fn r31_ac17_folder_baca_saja_di_karantina_terkosongkan_utuh() {
    let u = Uji::new();
    let j = u.journal();
    let (id, to) = folder_dikarantina(&u, &j);
    let dalam = to.join("ikon");
    fs::create_dir(&dalam).unwrap();
    tulis(&dalam.join("desktop.ini"), 4);
    jadikan_baca_saja(&dalam);
    jadikan_baca_saja(&to);
    let p = periksa_karantina(id, &j, &AtomicBool::new(false)).unwrap().unwrap();
    kosongkan_terperiksa(&p, &ctx_bebas(), &j).unwrap();
    assert!(!to.exists());
    assert!(matches!(j.get(id).unwrap().unwrap().status, OpStatus::TidakBisaDiurungkan { .. }));
}

#[test]
fn r31_folder_sangat_dalam_disebut_tak_terbaca_dan_tidak_menjatuhkan_aplikasi() {
    let u = Uji::new();
    let j = u.journal();
    let (id, to) = folder_dikarantina(&u, &j);
    let akar = PathBuf::from(format!(r"\\?\{}", to.display()));
    let dalam: PathBuf = std::iter::repeat_n("d", 900).collect();
    fs::create_dir_all(akar.join(&dalam)).unwrap();
    let isi = isi(&j, id);
    assert_eq!(isi.tak_terbaca.len(), 1);
}

/// Huruf drive yang tidak terpasang di mesin ini.
fn drive_kosong() -> PathBuf {
    ('D'..='Z').rev().map(|c| PathBuf::from(format!("{c}:\\"))).find(|p| fs::metadata(p).is_err()).expect("huruf drive bebas")
}

#[test]
fn r31_r34_karantina_di_drive_yang_dilepas_tidak_dianggap_kosong() {
    let u = Uji::new();
    let j = u.journal();
    let d = drive_kosong();
    let ts = d.join(".lega-karantina").join(TS);
    let it = OpItem { from: d.join("data\\a.txt"), to: Some(ts.join("data\\a.txt")), size: 1, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Karantina { root: ts }, std::slice::from_ref(&it)).unwrap();
    j.finish(id, vec![it], OpStatus::Selesai).unwrap();

    let un = undo(id, &j).unwrap();
    assert!(un.skipped[0].1.to_string().contains("tidak terpasang"), "{:?}", un.skipped);
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Selesai, "masih bisa diurungkan sesudah dipasang lagi");
    let p = periksa_karantina(id, &j, &AtomicBool::new(false));
    assert!(matches!(&p, Err(OpError::TidakBerlaku(m)) if m.contains("tidak terpasang")), "{:?}", p.err());
    assert!(empty_quarantine(id, &ctx_bebas(), &j).is_err());
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Selesai);
}

#[test]
fn r31a_kosongkan_satu_drive_tidak_menutup_item_di_drive_lain() {
    let u = Uji::new();
    let j = u.journal();
    let it = |p: &str| OpItem { from: PathBuf::from(p), to: None, size: 1, ok: true, error: None, dipulihkan: None };
    let items = vec![it("C:\\data\\a.txt"), it("D:\\data\\b.txt")];
    let id = j.begin(OpKind::Recycle, &items).unwrap();
    j.finish(id, items, OpStatus::Selesai).unwrap();

    mark_recycle_emptied(Path::new("C:\\"), &j).unwrap();
    let e = j.get(id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::Selesai, "item D: masih ada di Recycle Bin-nya");
    assert_eq!(e.items[0].error.as_deref(), Some("Recycle Bin sudah dikosongkan"));
    assert_eq!(e.items[1].error, None);
    let isi = lega_core::ops::delete::isi_operasi(id, &j, &AtomicBool::new(false)).unwrap().unwrap();
    assert_eq!(isi.jumlah, 1, "dialog urungkan hanya menyebut yang masih ada");

    mark_recycle_emptied(Path::new("D:\\"), &j).unwrap();
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::TidakBisaDiurungkan { alasan: "Recycle Bin sudah dikosongkan".into() });
}

#[test]
fn r28_nama_berakhiran_spasi_atau_titik_ditolak_karena_windows_membuka_item_lain() {
    let u = Uji::new();
    let a = u.fx.file("Foto", 5);
    let mut t = target(&a);
    for akhir in [" ", "."] {
        t.path = PathBuf::from(format!("{}{akhir}", a.display()));
        let r = quarantine_in(vec![t.clone()], &ctx_bebas(), &u.journal(), SEKARANG, u.fx.path()).unwrap();
        assert!(r.done.is_empty(), "{akhir:?}");
        assert!(a.exists(), "{akhir:?}: item lain tidak boleh tersentuh");
    }
}
