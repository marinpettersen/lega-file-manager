//! Pindah: rename satu volume, salin-verifikasi-hapus antar volume, bentrok nama, ruang,
//! urungkan, gagal sebagian, Unicode/path panjang, sumber hilang, batal (R-23 sampai R-27,
//! R-33, R-34, AC-13, AC-14, AC-15, AC-19).
//!
//! Drive kedua tidak ada di mesin uji, jadi jalur antar volume diuji dengan
//! `MoveOpts { force_copy: true, .. }`. Semua fixture sintetis di folder sementara.

mod common;

use common::Fixture;
use lega_core::ops::delete::{undo, undo_with};
use lega_core::ops::delete::quarantine_in;
use lega_core::ops::movefs::{Dest, MoveOpts, move_items, move_items_berhitung, plan_move, space_ok, unique_name, unique_name_folder};
use lega_core::ops::{OpError, SkipReason, Target};
use lega_core::{Journal, OpKind, OpStatus, ProtectCtx};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Konteks dengan drive sistem palsu `Q:`: folder sementara tidak terlindungi.
fn ctx_bebas() -> ProtectCtx {
    ProtectCtx::new(Path::new("Q:\\"), Path::new("Q:\\Windows"), Path::new("Q:\\Users\\uji"), Path::new("Q:\\Users"))
}

fn target(p: &Path) -> Target {
    Target::from_path(p).expect("target")
}

/// Konteks yang menganggap `root` sebagai folder Windows (isinya terlindungi), sementara
/// sisa folder sementara tetap tidak terlindungi. Profil palsu = folder sementara fixture
/// (induk `root`), jadi tidak bergantung pada letak TEMP mesin ini.
fn ctx_sistem(root: &Path) -> ProtectCtx {
    let komp: Vec<_> = root.components().take(2).collect();
    let drive: PathBuf = komp.iter().map(|c| c.as_os_str()).collect();
    let profil = root.parent().expect("induk root").to_path_buf();
    let users = profil.parent().map(Path::to_path_buf).unwrap_or_else(|| drive.clone());
    let ctx = ProtectCtx::new(&drive, root, &profil, &users);
    assert!(lega_core::is_protected(&root.join("x"), &ctx), "isi folder sistem harus terlindungi");
    assert!(!lega_core::is_protected(&profil.join("bebas"), &ctx), "folder sebelahnya tidak boleh terlindungi");
    ctx
}

const SALIN: MoveOpts = MoveOpts { force_copy: true, rusak_salinan: false, sesudah_verifikasi: None, paksa_ruang: None };
const BIASA: MoveOpts = MoveOpts { force_copy: false, rusak_salinan: false, sesudah_verifikasi: None, paksa_ruang: None };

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
}

fn nop(_: u64, _: u64) {}

fn pindah(t: Vec<Target>, dest: &Dest, j: &Journal, opts: MoveOpts) -> Result<lega_core::ops::OpReport, OpError> {
    move_items(t, dest, &ctx_bebas(), j, opts, &nop, &AtomicBool::new(false))
}

fn alasan(skipped: &[(PathBuf, SkipReason)], p: &Path) -> Option<SkipReason> {
    skipped.iter().find(|(q, _)| q == p).map(|(_, r)| r.clone())
}

fn tulis(p: &Path, isi: &[u8]) {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(p, isi).unwrap();
}

fn set_mtime(p: &Path, detik: u64) {
    let f = fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(detik)).unwrap();
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).unwrap().modified().unwrap()
}

/// ID file NTFS (indeks file + seri volume): rename harus mempertahankannya.
#[cfg(windows)]
fn file_id(p: &Path) -> (u32, u64) {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let f = fs::OpenOptions::new().access_mode(0).share_mode(7).custom_flags(0x0200_0000).open(p).unwrap();
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info) }.unwrap();
    (info.dwVolumeSerialNumber, (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow))
}

fn tidak_ada_sementara(dir: &Path) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        assert!(!n.contains("lega-sementara"), "sisa salinan sementara: {n}");
    }
}

#[cfg(windows)]
#[test]
fn r24_ac13_drive_sama_rename() {
    let u = Uji::new();
    let a = u.fx.file("src/a.bin", 1234);
    let dest = u.fx.dir("tujuan");
    let id_awal = file_id(&a);
    let plan = plan_move(&[target(&a)], &Dest::Existing(dest.clone()), &ctx_bebas());
    assert_eq!((plan.instant, plan.copy, plan.copy_bytes), (1, 0, 0), "{plan:?}");
    let j = u.journal();
    let r = pindah(vec![target(&a)], &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert!(!a.exists());
    assert_eq!(file_id(&dest.join("a.bin")), id_awal, "rename: indeks file harus sama (bukan salinan)");
}

#[test]
fn r24_ac13_antar_drive_salin_verifikasi_hapus() {
    let u = Uji::new();
    let f = u.fx.p("src/laporan.txt");
    tulis(&f, b"isi laporan yang penting");
    set_mtime(&f, 1_000_000_000);
    tulis(&u.fx.p("src/folder/dalam/x.bin"), &[7u8; 3000]);
    tulis(&u.fx.p("src/folder/y.txt"), b"y");
    fs::create_dir_all(u.fx.p("src/folder/kosong")).unwrap();
    let folder = u.fx.p("src/folder");
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = pindah(vec![target(&f), target(&folder)], &Dest::Existing(dest.clone()), &j, SALIN).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.done.len(), 2);
    assert!(!f.exists() && !folder.exists(), "sumber harus hilang setelah verifikasi");
    assert_eq!(fs::read(dest.join("laporan.txt")).unwrap(), b"isi laporan yang penting");
    assert_eq!(mtime(&dest.join("laporan.txt")), SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000), "mtime dipertahankan");
    assert_eq!(fs::read(dest.join("folder/dalam/x.bin")).unwrap(), vec![7u8; 3000]);
    assert_eq!(fs::read(dest.join("folder/y.txt")).unwrap(), b"y");
    assert!(dest.join("folder/kosong").is_dir(), "folder kosong ikut pindah");
    tidak_ada_sementara(&dest);
    let e = j.get(r.op_id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::Selesai);
    assert!(matches!(e.kind, OpKind::Move { .. }));
    assert!(e.items.iter().all(|i| i.ok));
}

#[test]
fn r24_ac13_verifikasi_gagal_sumber_utuh() {
    let u = Uji::new();
    let a = u.fx.p("src/a.txt");
    tulis(&a, b"data asli jangan hilang");
    tulis(&u.fx.p("src/d/b.txt"), b"bbbbbbbbbb");
    let d = u.fx.p("src/d");
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let opts = MoveOpts { rusak_salinan: true, ..SALIN };
    let r = pindah(vec![target(&a), target(&d)], &Dest::Existing(dest.clone()), &j, opts).unwrap();
    assert!(r.done.is_empty(), "{:?}", r.done);
    assert_eq!(r.skipped.len(), 2);
    for (_, s) in &r.skipped {
        assert_eq!(s.to_string(), "Verifikasi salinan gagal, sumber tidak disentuh");
    }
    assert_eq!(fs::read(&a).unwrap(), b"data asli jangan hilang", "sumber utuh");
    assert_eq!(fs::read(u.fx.p("src/d/b.txt")).unwrap(), b"bbbbbbbbbb");
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0, "salinan gagal dibersihkan, tidak ada sisa");
    let e = j.get(r.op_id).unwrap().unwrap();
    assert!(e.items.iter().all(|i| !i.ok && i.error.is_some()));
}

#[test]
fn r25_ac14_bentrok_nama() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let a = u.fx.p("src/a.txt");
        tulis(&a, b"baru");
        let dest = u.fx.dir("tujuan");
        tulis(&dest.join("a.txt"), b"LAMA-JANGAN-DISENTUH");
        let j = u.journal();
        let r = pindah(vec![target(&a)], &Dest::Existing(dest.clone()), &j, opts).unwrap();
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!(r.done[0].to.as_deref(), Some(dest.join("a (2).txt").as_path()));
        assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"LAMA-JANGAN-DISENTUH", "yang sudah ada tidak berubah (byte per byte)");
        assert_eq!(fs::read(dest.join("a (2).txt")).unwrap(), b"baru");
        assert!(!a.exists());
    }
}

#[test]
fn r25_ac14_dua_sumber_senama_dan_folder() {
    let u = Uji::new();
    let a1 = u.fx.p("s1/a.txt");
    let a2 = u.fx.p("s2/a.txt");
    tulis(&a1, b"satu");
    tulis(&a2, b"dua");
    tulis(&u.fx.p("s1/d/x.txt"), b"x");
    tulis(&u.fx.p("s2/d/y.txt"), b"y");
    let dest = u.fx.dir("tujuan");
    fs::create_dir(dest.join("d")).unwrap();
    tulis(&dest.join("d/lama.txt"), b"lama");
    let j = u.journal();
    let t = vec![target(&a1), target(&a2), target(&u.fx.p("s1/d")), target(&u.fx.p("s2/d"))];
    let r = pindah(t, &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"satu");
    assert_eq!(fs::read(dest.join("a (2).txt")).unwrap(), b"dua");
    assert_eq!(fs::read(dest.join("d/lama.txt")).unwrap(), b"lama");
    assert!(dest.join("d (2)/x.txt").exists() && dest.join("d (3)/y.txt").exists());
    assert_eq!(unique_name(&dest, "a.txt"), Some(dest.join("a (3).txt")));
    assert_eq!(unique_name_folder(&dest, "d"), Some(dest.join("d (4)")));
}

#[test]
fn r23_ac15_tujuan_di_dalam_item_ditolak() {
    let u = Uji::new();
    let folder = u.fx.dir("src/folder");
    let dalam = u.fx.dir("src/folder/dalam");
    let a = u.fx.file("src/a.txt", 3);
    let j = u.journal();
    let ctx = ctx_bebas();
    let t = [target(&folder), target(&a)];

    for d in [Dest::Existing(dalam.clone()), Dest::Existing(folder.clone()), Dest::New { parent: folder.clone(), name: "baru".into() }] {
        let p = plan_move(&t, &d, &ctx);
        let b = p.blocked.expect("harus diblokir");
        assert!(b.contains("di dalam item yang dipindahkan"), "{b}");
        let e = move_items(t.to_vec(), &d, &ctx, &j, BIASA, &nop, &AtomicBool::new(false)).unwrap_err();
        assert!(matches!(e, OpError::TidakBerlaku(_)), "{e:?}");
    }
    assert!(folder.exists() && a.exists());
    assert!(!folder.join("baru").exists(), "folder baru tidak dibuat saat ditolak");
    assert!(j.list().unwrap().is_empty(), "ditolak sebelum riwayat ditulis");
    // Tujuan di luar item: boleh.
    let ok = plan_move(&t, &Dest::Existing(u.fx.dir("lain")), &ctx);
    assert!(ok.blocked.is_none(), "{ok:?}");
}

#[test]
fn r23_tujuan_terlindungi_nama_tidak_sah_dan_induk_hilang() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 3);
    let sys = u.fx.dir("sistem");
    let ctx = ctx_sistem(&sys);
    let j = u.journal();
    let t = vec![target(&a)];
    let terlindungi = Dest::Existing(sys.join("sub"));
    fs::create_dir_all(sys.join("sub")).unwrap();
    let p = plan_move(&t, &terlindungi, &ctx);
    assert_eq!(p.blocked.as_deref(), Some("Folder tujuan termasuk area terlindungi"));
    let e = move_items(t.clone(), &terlindungi, &ctx, &j, BIASA, &nop, &AtomicBool::new(false)).unwrap_err();
    assert!(matches!(e, OpError::TidakBerlaku(_)));
    assert!(a.exists());

    let ctx = ctx_bebas();
    for nama in ["CON", "a:b", "x.", "", "nul.txt"] {
        let p = plan_move(&t, &Dest::New { parent: u.fx.path().to_path_buf(), name: nama.into() }, &ctx);
        assert!(p.blocked.is_some(), "{nama:?}");
    }
    let hilang = plan_move(&t, &Dest::New { parent: u.fx.p("tidak/ada"), name: "baru".into() }, &ctx);
    assert!(hilang.blocked.unwrap().contains("Folder induk"));
    let hilang = plan_move(&t, &Dest::Existing(u.fx.p("tidak-ada")), &ctx);
    assert!(hilang.blocked.unwrap().contains("tidak ditemukan"));
    let berkas = plan_move(&t, &Dest::Existing(a.clone()), &ctx);
    assert!(berkas.blocked.is_some(), "tujuan berupa berkas");
    let rel = plan_move(&t, &Dest::Existing(PathBuf::from("relatif")), &ctx);
    assert!(rel.blocked.is_some());
    let dotdot = plan_move(&t, &Dest::Existing(u.fx.p("src/../src")), &ctx);
    assert!(dotdot.blocked.is_some());
}

#[test]
fn r26_ac15_ruang_tidak_cukup() {
    const MIB: u64 = 1 << 20;
    assert!(space_ok(0, 0), "semua rename: tidak butuh ruang");
    assert!(space_ok(10 * MIB, 8 * MIB), "margin minimal 1 MiB");
    assert!(space_ok(9 * MIB, 8 * MIB));
    assert!(!space_ok(9 * MIB - 1, 8 * MIB));
    assert!(!space_ok(8 * MIB, 8 * MIB), "tanpa margin tidak cukup");
    let gib = 1u64 << 30;
    let margin = gib / 100; // 1% > 1 MiB
    assert!(space_ok(gib + margin, gib));
    assert!(!space_ok(gib + margin - 1, gib));
    assert!(!space_ok(100, 1000));
}

#[test]
fn r26_plan_menghitung_instan_dan_perkiraan_waktu() {
    let u = Uji::new();
    let a = u.fx.file("a.bin", 1000);
    let b = u.fx.file("b.bin", 2000);
    let dest = u.fx.dir("tujuan");
    let p = plan_move(&[target(&a), target(&b)], &Dest::Existing(dest.clone()), &ctx_bebas());
    assert_eq!(p.dest_dir, dest);
    assert_eq!((p.instant, p.copy, p.copy_bytes, p.est_secs), (2, 0, 0, 0));
    assert!(p.space_ok == Some(true) && p.blocked.is_none());
    // Folder baru: tidak dibuat oleh rencana.
    let pn = plan_move(&[target(&a)], &Dest::New { parent: dest.clone(), name: "Baru".into() }, &ctx_bebas());
    assert!(pn.blocked.is_none(), "{pn:?}");
    assert_eq!(pn.dest_dir, dest.join("Baru"));
    assert!(!dest.join("Baru").exists());
    // Item yang sudah di folder tujuan tidak dihitung.
    let pd = plan_move(&[target(&a)], &Dest::Existing(u.fx.path().to_path_buf()), &ctx_bebas());
    assert_eq!((pd.instant, pd.copy), (0, 0));
}

#[test]
fn r23_folder_baru_dibuat_sesudah_begin_dan_dibersihkan_bila_kosong() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 5);
    let j = u.journal();
    let d = Dest::New { parent: u.fx.dir("induk"), name: "Hasil Pindah".into() };
    let r = pindah(vec![target(&a)], &d, &j, BIASA).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert!(u.fx.p("induk/Hasil Pindah/a.txt").exists());
    assert!(matches!(j.get(r.op_id).unwrap().unwrap().kind, OpKind::Move { dest } if dest == u.fx.p("induk/Hasil Pindah")));
    // Gagal total: folder baru yang kita buat dibuang lagi.
    let b = u.fx.file("src/b.txt", 5);
    let tb = target(&b);
    fs::write(&b, b"berubah").unwrap();
    let d2 = Dest::New { parent: u.fx.p("induk"), name: "Kosong".into() };
    let r2 = pindah(vec![tb], &d2, &j, BIASA).unwrap();
    assert!(r2.done.is_empty());
    assert!(!u.fx.p("induk/Kosong").exists());
}

#[test]
fn r34_ac19_urungkan_pindah() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let a = u.fx.p("s1/a.txt");
        tulis(&a, b"aaa");
        tulis(&u.fx.p("s2/dir/b.txt"), b"bbb");
        tulis(&u.fx.p("s2/dir/sub/c.txt"), b"ccc");
        let dir = u.fx.p("s2/dir");
        set_mtime(&a, 1_100_000_000);
        let dest = u.fx.dir("tujuan");
        let j = u.journal();
        let r = pindah(vec![target(&a), target(&dir)], &Dest::Existing(dest.clone()), &j, opts).unwrap();
        assert_eq!(r.done.len(), 2);
        assert!(!a.exists() && !dir.exists());

        let un = undo_with(r.op_id, &j, &opts).unwrap();
        assert!(un.skipped.is_empty(), "{:?}", un.skipped);
        assert_eq!(un.done.len(), 2);
        assert_eq!(fs::read(&a).unwrap(), b"aaa");
        assert_eq!(fs::read(dir.join("b.txt")).unwrap(), b"bbb");
        assert_eq!(fs::read(dir.join("sub/c.txt")).unwrap(), b"ccc");
        assert_eq!(mtime(&a), SystemTime::UNIX_EPOCH + Duration::from_secs(1_100_000_000));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0, "tujuan kosong lagi");
        assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::Diurungkan);
        assert!(undo(r.op_id, &j).is_err(), "tidak bisa diurungkan dua kali");
    }
}

#[test]
fn r34_ac19_urungkan_tidak_menimpa_dan_membuat_folder_asal() {
    let u = Uji::new();
    let a = u.fx.p("lama/a.txt");
    tulis(&a, b"asli");
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = pindah(vec![target(&a)], &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    // Asal kini terisi file lain: pulih sebagai "a (2).txt", tidak menimpa.
    tulis(&a, b"BARU-DI-ASAL");
    let un = undo(r.op_id, &j).unwrap();
    assert_eq!(fs::read(&a).unwrap(), b"BARU-DI-ASAL");
    assert_eq!(fs::read(u.fx.p("lama/a (2).txt")).unwrap(), b"asli");
    assert_eq!(un.renamed.len(), 1);

    // Folder asal sudah hilang: dibuat ulang. Item di tujuan hilang: dilaporkan, tidak gagal total.
    let b = u.fx.p("gone/b.txt");
    tulis(&b, b"b");
    let c = u.fx.p("gone/c.txt");
    tulis(&c, b"c");
    let r2 = pindah(vec![target(&b), target(&c)], &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    fs::remove_dir_all(u.fx.p("gone")).unwrap();
    fs::remove_file(dest.join("c.txt")).unwrap();
    let un2 = undo(r2.op_id, &j).unwrap();
    assert_eq!(fs::read(&b).unwrap(), b"b");
    assert_eq!(un2.done.len(), 1);
    assert_eq!(alasan(&un2.skipped, &c).unwrap().to_string(), "Item sudah tidak ada di tujuan");
}

#[cfg(windows)]
#[test]
fn r27_gagal_sebagian_dilaporkan() {
    use std::os::windows::fs::OpenOptionsExt;
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let a = u.fx.file("src/a.txt", 5);
        let b = u.fx.file("src/b.txt", 6);
        let c = u.fx.file("src/c.txt", 7);
        let dest = u.fx.dir("tujuan");
        let t = vec![target(&a), target(&b), target(&c)];
        let _kunci = fs::OpenOptions::new().read(true).share_mode(0).open(&b).unwrap();
        let j = u.journal();
        let r = pindah(t, &Dest::Existing(dest.clone()), &j, opts).unwrap();
        let s = alasan(&r.skipped, &b).expect("b dilewati");
        assert!(matches!(s, SkipReason::SedangDipakai(_)), "{s:?}");
        assert_eq!((r.skipped.len(), r.done.len()), (1, 2));
        assert!(dest.join("a.txt").exists() && dest.join("c.txt").exists() && b.exists());
        assert_eq!(j.get(r.op_id).unwrap().unwrap().items.iter().filter(|i| i.ok).count(), 2, "yang berhasil tetap tercatat di Riwayat");
    }
}

#[cfg(windows)]
#[test]
fn r27_file_terkunci_saat_salin_dilaporkan_item_lain_jalan() {
    use std::os::windows::fs::OpenOptionsExt;
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 5);
    let d = u.fx.file("src/d/dalam.txt", 6);
    let c = u.fx.file("src/c.txt", 7);
    let dest = u.fx.dir("tujuan");
    let t = vec![target(&a), target(&u.fx.p("src/d")), target(&c)];
    // Kunci eksklusif dipasang SETELAH restat (di on_progress item pertama).
    let kunci: RefCell<Option<fs::File>> = RefCell::new(None);
    let j = u.journal();
    let pasang = |_: u64, _: u64| {
        if kunci.borrow().is_none() {
            *kunci.borrow_mut() = Some(fs::OpenOptions::new().read(true).share_mode(0).open(&d).unwrap());
        }
    };
    let r = move_items(t, &Dest::Existing(dest.clone()), &ctx_bebas(), &j, SALIN, &pasang, &AtomicBool::new(false)).unwrap();
    assert_eq!(r.done.len(), 2, "{:?} / {:?}", r.done, r.skipped);
    assert_eq!(r.skipped.len(), 1);
    assert!(u.fx.p("src/d/dalam.txt").exists(), "folder yang gagal tetap utuh di sumber");
    assert!(!dest.join("d").exists() && !dest.join(".d.lega-sementara").exists(), "salinan sebagian dibersihkan");
    assert!(dest.join("a.txt").exists() && dest.join("c.txt").exists());
}

#[test]
fn rf_pindah_path_unicode_panjang() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let seg = "Fötö 😀 ñame dengan spasi";
        let rel: String = (0..8).map(|_| seg).collect::<Vec<_>>().join("/") + "/berkas é 😀.txt";
        let a = u.fx.p(&format!("src/{rel}"));
        tulis(&a, "isi é 😀".as_bytes());
        assert!(a.as_os_str().len() > 260, "{}", a.as_os_str().len());
        let dest = u.fx.dir(&format!("tujuan/{}", (0..14).map(|_| "Tujuän 😀 panjang").collect::<Vec<_>>().join("/")));
        assert!(dest.as_os_str().len() > 260);
        let folder = u.fx.p("src/Fötö 😀 ñame dengan spasi");
        let j = u.journal();
        let r = pindah(vec![target(&folder)], &Dest::Existing(dest.clone()), &j, opts).unwrap();
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert!(!folder.exists());
        let baru = dest.join("Fötö 😀 ñame dengan spasi");
        assert_eq!(fs::read(baru.join(rel.strip_prefix("Fötö 😀 ñame dengan spasi/").unwrap())).unwrap(), "isi é 😀".as_bytes());
        let un = undo_with(r.op_id, &j, &opts).unwrap();
        assert!(un.skipped.is_empty(), "{:?}", un.skipped);
        assert_eq!(fs::read(&a).unwrap(), "isi é 😀".as_bytes());
    }
}

#[test]
fn rf_sumber_hilang_di_tengah() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let a = u.fx.file("src/a.txt", 11);
        let b = u.fx.file("src/b.txt", 12);
        let dest = u.fx.dir("tujuan");
        let j = u.journal();
        let sudah = Cell::new(false);
        let hapus_b = |done: u64, _: u64| {
            if done > 0 && !sudah.replace(true) {
                fs::remove_file(&b).unwrap(); // drive dicabut: item #2 lenyap
            }
        };
        let r = move_items(vec![target(&a), target(&b)], &Dest::Existing(dest.clone()), &ctx_bebas(), &j, opts, &hapus_b, &AtomicBool::new(false)).unwrap();
        assert_eq!(r.done.len(), 1);
        assert_eq!(r.done[0].from, a);
        assert_eq!(alasan(&r.skipped, &b), Some(SkipReason::Hilang));
        let e = j.get(r.op_id).unwrap().unwrap();
        assert_eq!(e.status, OpStatus::TidakSelesai);
        assert!(e.items[0].ok && !e.items[1].ok);
        assert_eq!(e.items[1].error.as_deref(), Some("File sudah tidak ada"));
        assert!(dest.join("a.txt").exists());
        // Item yang sudah selesai tetap bisa diurungkan dari entri TidakSelesai.
        let un = undo_with(r.op_id, &j, &opts).unwrap();
        assert!(a.exists(), "{:?}", un.skipped);
        assert_eq!(un.done.len(), 1);
    }
}

#[test]
fn r24_tautan_di_dalam_folder_tidak_diikuti() {
    let u = Uji::new();
    tulis(&u.fx.p("luar/penting.txt"), b"JANGAN-HILANG-ATAU-GANDA");
    tulis(&u.fx.p("d/biasa.txt"), b"biasa");
    #[cfg(windows)]
    u.fx.junction("d\\tautan", "luar");
    let d = u.fx.p("d");
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = pindah(vec![target(&d)], &Dest::Existing(dest.clone()), &j, SALIN).unwrap();
    assert_eq!(r.done.len(), 1, "{:?}", r.skipped);
    assert_eq!(fs::read(dest.join("d/biasa.txt")).unwrap(), b"biasa");
    assert!(!dest.join("d/tautan").exists(), "isi target tautan tidak diduplikasi ke tujuan");
    assert_eq!(fs::read(u.fx.p("luar/penting.txt")).unwrap(), b"JANGAN-HILANG-ATAU-GANDA", "target tautan utuh");
    #[cfg(windows)]
    {
        let md = fs::symlink_metadata(u.fx.p("d/tautan")).expect("tautan tetap di lokasi asal");
        assert!(md.file_type().is_symlink() || std::os::windows::fs::MetadataExt::file_attributes(&md) & 0x400 != 0);
        assert!(u.fx.p("d/tautan/penting.txt").exists(), "tautan masih menunjuk ke target");
        let s = alasan(&r.skipped, &u.fx.p("d/tautan")).expect("tautan dilaporkan");
        assert_eq!(s.to_string(), "Tautan tidak ikut dipindahkan, tetap di lokasi asal");
        assert!(!u.fx.p("d/biasa.txt").exists(), "file biasa sudah pindah");
    }
}

#[cfg(windows)]
#[test]
fn r24_tautan_terpilih_tidak_disalin_antar_drive() {
    let u = Uji::new();
    tulis(&u.fx.p("luar/penting.txt"), b"x");
    let l = u.fx.junction("tautan", "luar");
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = pindah(vec![target(&l)], &Dest::Existing(dest.clone()), &j, SALIN).unwrap();
    assert!(r.done.is_empty());
    assert!(matches!(alasan(&r.skipped, &l), Some(SkipReason::Gagal(_))));
    assert!(u.fx.p("luar/penting.txt").exists() && fs::symlink_metadata(&l).is_ok());
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
}

#[test]
fn r24_batal_antar_item_item_selesai_tetap_pindah() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 11);
    let b = u.fx.file("src/b.txt", 12);
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let batal = AtomicBool::new(false);
    let cb = |done: u64, _: u64| {
        if done > 0 {
            batal.store(true, Ordering::Relaxed);
        }
    };
    let r = move_items(vec![target(&a), target(&b)], &Dest::Existing(dest.clone()), &ctx_bebas(), &j, BIASA, &cb, &batal).unwrap();
    assert!(r.dibatalkan);
    assert_eq!(r.done.len(), 1);
    assert_eq!(alasan(&r.skipped, &b).unwrap().to_string(), "Dibatalkan");
    assert!(dest.join("a.txt").exists() && b.exists());
    let e = j.get(r.op_id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::TidakSelesai);
    // Urungkan hanya memulihkan yang selesai; item yang tidak pernah pindah tidak disentuh.
    let un = undo(r.op_id, &j).unwrap();
    assert!(a.exists() && b.exists());
    assert_eq!(un.done.len(), 1);
}

#[test]
fn r24_batal_di_tengah_salinan_membuang_salinan_sumber_utuh() {
    let u = Uji::new();
    let besar = u.fx.p("src/besar.bin");
    tulis(&besar, &vec![9u8; 6 << 20]);
    let kecil = u.fx.file("src/kecil.txt", 4);
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let batal = AtomicBool::new(false);
    let cb = |_: u64, _: u64| batal.store(true, Ordering::Relaxed);
    let r = move_items(vec![target(&besar), target(&kecil)], &Dest::Existing(dest.clone()), &ctx_bebas(), &j, SALIN, &cb, &batal).unwrap();
    assert!(r.dibatalkan && r.done.is_empty());
    assert_eq!(fs::read(&besar).unwrap().len(), 6 << 20, "sumber utuh");
    assert!(kecil.exists());
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0, "salinan sementara dibuang");
    assert_eq!(j.get(r.op_id).unwrap().unwrap().status, OpStatus::TidakSelesai);
}

#[test]
fn r24_progres_dibatasi_100ms_dan_ada_panggilan_akhir() {
    let u = Uji::new();
    let n = 150usize;
    let t: Vec<Target> = (0..n).map(|i| target(&u.fx.file(&format!("src/f{i}.bin"), 3000))).collect();
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let panggilan: RefCell<Vec<(Instant, u64, u64)>> = RefCell::new(Vec::new());
    // Penerima lambat (15 ms per panggilan): tanpa throttle ada satu panggilan per item
    // dan jarak antar panggilan ~15 ms; dengan throttle jaraknya >= 100 ms.
    let cb = |d: u64, t: u64| {
        panggilan.borrow_mut().push((Instant::now(), d, t));
        std::thread::sleep(Duration::from_millis(15));
    };
    let mulai = Instant::now();
    let r = move_items(t, &Dest::Existing(dest), &ctx_bebas(), &j, SALIN, &cb, &AtomicBool::new(false)).unwrap();
    let lama = mulai.elapsed();
    assert_eq!(r.done.len(), n);
    let p = panggilan.borrow();
    assert!(p.len() >= 2, "minimal panggilan pertama dan akhir");
    let (_, d, tot) = *p.last().unwrap();
    assert_eq!((d, tot), (n as u64 * 3000, n as u64 * 3000), "panggilan akhir = selesai");
    assert!(p.windows(2).all(|w| w[1].1 >= w[0].1), "progres tidak mundur");
    for w in p[..p.len() - 1].windows(2) {
        assert!(w[1].0.duration_since(w[0].0) >= Duration::from_millis(90), "lebih sering dari 100 ms (toleransi 10 ms untuk penjadwalan)");
    }
    let batas = (lama.as_millis() / 100) as usize + 2;
    assert!(p.len() <= batas, "{} panggilan dalam {:?}", p.len(), lama);
    assert!(lama >= Duration::from_millis(150), "uji harus cukup lama agar throttle teruji: {lama:?}");
}

#[test]
fn r12_pindah_menolak_sumber_terlindungi_dan_item_di_folder_tujuan() {
    let u = Uji::new();
    let sys = u.fx.dir("sistem");
    let a = u.fx.file("sistem/a.txt", 3);
    let b = u.fx.file("tujuan/b.txt", 3);
    let ctx = ctx_sistem(&sys);
    let j = u.journal();
    let dest = Dest::Existing(u.fx.p("tujuan"));
    let r = move_items(vec![target(&a), target(&b)], &dest, &ctx, &j, BIASA, &nop, &AtomicBool::new(false)).unwrap();
    assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::Terlindungi));
    assert_eq!(alasan(&r.skipped, &b).unwrap().to_string(), "Sudah berada di folder tujuan");
    assert!(a.exists() && b.exists());
    assert_eq!(r.op_id, 0);
    assert!(j.list().unwrap().is_empty());
}

#[test]
fn rf_pindah_berubah_sejak_dipindai_dan_seleksi_tumpang_tindih() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 5);
    let d = u.fx.file("src/d/x.txt", 5);
    let ta = target(&a);
    let tdir = target(&u.fx.p("src/d"));
    let tchild = target(&d);
    fs::write(&a, b"lebih panjang dari sebelumnya").unwrap();
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = pindah(vec![ta, tchild, tdir], &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    assert_eq!(alasan(&r.skipped, &a), Some(SkipReason::BerubahSejakDipindai));
    assert_eq!(r.done.len(), 1, "folder dipindah sekali; anaknya dibuang dari seleksi");
    assert!(dest.join("d/x.txt").exists() && a.exists());
}

// ---------------------------------------------------------------------------------------
// Putaran perbaikan 1
// ---------------------------------------------------------------------------------------

fn tambah_di_sumber(p: &Path) {
    use std::io::Write;
    let tambah = |f: &Path| {
        let mut h = fs::OpenOptions::new().append(true).open(f).unwrap();
        h.write_all(b" DITAMBAH").unwrap();
    };
    if p.is_dir() {
        fs::write(p.join("BARU.txt"), b"baru-isi").unwrap();
        tambah(&p.join("b.txt"));
        fs::write(p.join("c.txt"), b"CCCC").unwrap(); // ukuran sama, hanya mtime beda
        set_mtime(&p.join("c.txt"), 1_000_000_000);
    } else {
        tambah(p);
    }
}

#[test]
fn r24_ac13_sumber_berubah_setelah_verifikasi_tidak_dihapus() {
    let u = Uji::new();
    tulis(&u.fx.p("src/d/a.txt"), b"aaaa");
    tulis(&u.fx.p("src/d/b.txt"), b"bbbb");
    tulis(&u.fx.p("src/d/c.txt"), b"cccc");
    tulis(&u.fx.p("src/d/sub/z.txt"), b"zzzz");
    tulis(&u.fx.p("src/f.txt"), b"asli");
    let (d, f) = (u.fx.p("src/d"), u.fx.p("src/f.txt"));
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let opts = MoveOpts { sesudah_verifikasi: Some(tambah_di_sumber), ..SALIN };
    let r = pindah(vec![target(&d), target(&f)], &Dest::Existing(dest.clone()), &j, opts).unwrap();
    assert_eq!(r.done.len(), 2, "item tetap dihitung sudah dipindah: {:?}", r.skipped);
    // Yang tidak berubah sudah terhapus dari sumber.
    assert!(!u.fx.p("src/d/a.txt").exists() && !u.fx.p("src/d/sub").exists());
    // Yang baru atau berubah selamat dengan isi barunya.
    assert_eq!(fs::read(d.join("BARU.txt")).unwrap(), b"baru-isi");
    assert_eq!(fs::read(d.join("b.txt")).unwrap(), b"bbbb DITAMBAH");
    assert_eq!(fs::read(d.join("c.txt")).unwrap(), b"CCCC");
    assert_eq!(fs::read(&f).unwrap(), b"asli DITAMBAH");
    for p in [d.join("BARU.txt"), d.join("b.txt"), d.join("c.txt"), f.clone()] {
        assert_eq!(alasan(&r.skipped, &p).unwrap().to_string(), "Berubah selama disalin", "{p:?}");
    }
    // Salinan di tujuan = isi saat diverifikasi.
    assert_eq!(fs::read(dest.join("d/b.txt")).unwrap(), b"bbbb");
    assert_eq!(fs::read(dest.join("f.txt")).unwrap(), b"asli");
    assert!(!dest.join("d/BARU.txt").exists());
}

#[test]
fn r12_tujuan_lewat_junction_ke_area_terlindungi_ditolak() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 3);
    let sys = u.fx.dir("sistem");
    u.fx.dir("sistem/sub");
    let l = u.fx.junction("jl", "sistem\\sub");
    let ctx = ctx_sistem(&sys);
    let j = u.journal();
    let t = vec![target(&a)];
    for d in [Dest::Existing(l.clone()), Dest::New { parent: l.clone(), name: "baru".into() }] {
        let p = plan_move(&t, &d, &ctx);
        assert_eq!(p.blocked.as_deref(), Some("Folder tujuan termasuk area terlindungi"), "{d:?}");
        let e = move_items(t.clone(), &d, &ctx, &j, BIASA, &nop, &AtomicBool::new(false)).unwrap_err();
        assert!(matches!(e, OpError::TidakBerlaku(_)));
    }
    assert!(a.exists());
    assert!(!u.fx.p("sistem/sub/baru").exists() && !u.fx.p("sistem/sub/a.txt").exists());
    assert!(j.list().unwrap().is_empty());
}

#[test]
fn r23_tujuan_lewat_junction_ke_dalam_item_ditolak() {
    let u = Uji::new();
    let folder = u.fx.dir("src/folder");
    u.fx.dir("src/folder/dalam");
    let jn = u.fx.junction("jn", "src\\folder\\dalam");
    let ctx = ctx_bebas();
    let p = plan_move(&[target(&folder)], &Dest::Existing(jn.clone()), &ctx);
    assert!(p.blocked.unwrap().contains("di dalam item yang dipindahkan"));
    let p = plan_move(&[target(&folder)], &Dest::New { parent: jn, name: "x".into() }, &ctx);
    assert!(p.blocked.is_some());
}

#[test]
fn r12_sumber_lewat_junction_ke_area_terlindungi_ditolak() {
    let u = Uji::new();
    let sys = u.fx.dir("sistem");
    let korban = u.fx.file("sistem/a.txt", 3);
    let l = u.fx.junction("jl", "sistem");
    let lewat = l.join("a.txt");
    assert!(lewat.exists());
    let ctx = ctx_sistem(&sys);
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = move_items(vec![target(&lewat)], &Dest::Existing(dest.clone()), &ctx, &j, BIASA, &nop, &AtomicBool::new(false)).unwrap();
    assert_eq!(alasan(&r.skipped, &lewat), Some(SkipReason::Terlindungi));
    let q = quarantine_in(vec![target(&lewat)], &ctx, &j, 0, u.fx.path()).unwrap();
    assert_eq!(alasan(&q.skipped, &lewat), Some(SkipReason::Terlindungi));
    assert!(korban.exists() && fs::read_dir(&dest).unwrap().count() == 0);
}

#[test]
fn r34_ac19_item_gagal_tidak_punya_tujuan_urungkan_tidak_salah_pindah() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let x = u.fx.p("s0/x.txt");
        let a1 = u.fx.p("s1/a.txt");
        let a2 = u.fx.p("s2/a.txt");
        tulis(&x, b"x");
        tulis(&a1, b"A-milik-s1");
        tulis(&a2, b"B-milik-s2");
        let dest = u.fx.dir("tujuan");
        let j = u.journal();
        let sudah = Cell::new(false);
        let cb = |done: u64, _: u64| {
            if done > 0 && !sudah.replace(true) {
                fs::remove_file(&a1).unwrap(); // A lenyap sebelum dikerjakan
            }
        };
        let r = move_items(vec![target(&x), target(&a1), target(&a2)], &Dest::Existing(dest.clone()), &ctx_bebas(), &j, opts, &cb, &AtomicBool::new(false)).unwrap();
        assert_eq!(alasan(&r.skipped, &a1), Some(SkipReason::Hilang));
        assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"B-milik-s2", "B menempati nama yang tadinya direncanakan untuk A");
        let e = j.get(r.op_id).unwrap().unwrap();
        assert_eq!(e.status, OpStatus::TidakSelesai);
        assert_eq!(e.items[1].to, None, "item gagal tidak punya tujuan");
        assert_eq!(e.items[2].to.as_deref(), Some(dest.join("a.txt").as_path()));
        let un = undo_with(r.op_id, &j, &opts).unwrap();
        assert_eq!(fs::read(&a2).unwrap(), b"B-milik-s2", "B kembali ke s2");
        assert!(!a1.exists(), "tidak ada berkas orang lain yang dipindah ke asal A");
        assert_eq!(fs::read(&x).unwrap(), b"x");
        assert_eq!(alasan(&un.skipped, &a1).unwrap().to_string(), "Lokasi tujuan tidak tercatat");
    }
}

#[test]
fn r26_ruang_tidak_terbaca_menolak_salinan_tapi_tidak_rename() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 100);
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let d = Dest::Existing(dest.clone());
    for (paksa, harus_ditolak) in [(Some(None), true), (Some(Some(0)), true), (Some(Some(1 << 40)), false)] {
        let opts = MoveOpts { paksa_ruang: paksa, ..SALIN };
        let hasil = pindah(vec![target(&a)], &d, &j, opts);
        if harus_ditolak {
            assert!(matches!(hasil, Err(OpError::TidakBerlaku(_))), "{paksa:?}");
            assert!(a.exists() && j.list().unwrap().is_empty(), "ditolak sebelum begin, tidak ada yang disentuh");
        } else {
            let r = hasil.unwrap();
            assert_eq!(r.done.len(), 1);
            fs::rename(dest.join("a.txt"), &a).unwrap();
        }
    }
    // Satu volume: tidak butuh ruang, tak terbaca pun jalan.
    let opts = MoveOpts { paksa_ruang: Some(None), ..BIASA };
    let r = pindah(vec![target(&a)], &d, &j, opts).unwrap();
    assert_eq!(r.done.len(), 1);
}

#[cfg(windows)]
fn set_offline(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, SetFileAttributesW};
    use windows::core::PCWSTR;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0x1000 | 0x80)) }.unwrap();
}

#[cfg(windows)]
#[test]
fn r24_placeholder_hanya_online_tidak_dibaca_dan_tetap_di_sumber() {
    let u = Uji::new();
    tulis(&u.fx.p("src/d/biasa.txt"), b"biasa");
    tulis(&u.fx.p("src/d/online.bin"), b"ANGGAP-HANYA-ONLINE");
    tulis(&u.fx.p("src/solo.bin"), b"solo-online");
    set_offline(&u.fx.p("src/d/online.bin"));
    set_offline(&u.fx.p("src/solo.bin"));
    let (d, solo) = (u.fx.p("src/d"), u.fx.p("src/solo.bin"));
    let dest = u.fx.dir("tujuan");
    let j = u.journal();
    let r = pindah(vec![target(&d), target(&solo)], &Dest::Existing(dest.clone()), &j, SALIN).unwrap();
    assert_eq!(r.done.len(), 1, "{:?}", r.skipped);
    assert_eq!(fs::read(dest.join("d/biasa.txt")).unwrap(), b"biasa");
    assert!(!dest.join("d/online.bin").exists() && !dest.join("solo.bin").exists(), "placeholder tidak disalin (tidak dibaca)");
    assert_eq!(fs::read(d.join("online.bin")).unwrap(), b"ANGGAP-HANYA-ONLINE", "tetap di sumber");
    assert!(solo.exists());
    for p in [d.join("online.bin"), solo.clone()] {
        assert_eq!(alasan(&r.skipped, &p).unwrap().to_string(), "Hanya tersimpan online", "{p:?}");
    }
    // Satu volume: rename tidak membaca isi, jadi placeholder ikut pindah.
    let r2 = pindah(vec![target(&solo)], &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    assert_eq!(r2.done.len(), 1);
}

#[test]
fn r25_folder_bertitik_akhiran_di_ujung_dan_tujuan_hilang_dilaporkan() {
    let u = Uji::new();
    tulis(&u.fx.p("s/v1.2 release/x.txt"), b"x");
    let dest = u.fx.dir("tujuan");
    fs::create_dir(dest.join("v1.2 release")).unwrap();
    let j = u.journal();
    let r = pindah(vec![target(&u.fx.p("s/v1.2 release"))], &Dest::Existing(dest.clone()), &j, BIASA).unwrap();
    assert!(dest.join("v1.2 release (2)/x.txt").exists(), "{:?}", r.skipped);

    // Folder tujuan hilang di tengah jalan: alasan menyebut tujuan, bukan "File sudah tidak ada".
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let a = u.fx.file("src/a.txt", 4);
        let b = u.fx.file("src/b.txt", 4);
        let dest = u.fx.dir("tujuan");
        let j = u.journal();
        let sudah = Cell::new(false);
        let d2 = dest.clone();
        let cb = move |done: u64, _: u64| {
            if done > 0 && !sudah.replace(true) {
                fs::remove_dir_all(&d2).unwrap();
            }
        };
        let r = move_items(vec![target(&a), target(&b)], &Dest::Existing(dest), &ctx_bebas(), &j, opts, &cb, &AtomicBool::new(false)).unwrap();
        assert_eq!(alasan(&r.skipped, &b).unwrap().to_string(), "Folder tujuan tidak ditemukan", "{:?}", opts.force_copy);
        assert!(b.exists());
    }
}

#[test]
fn rf_item_berubah_di_tengah_operasi_dilewati_saat_giliran_tiba() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let a = u.fx.file("src/a.txt", 4);
        let b = u.fx.file("src/b.txt", 4);
        let dest = u.fx.dir("tujuan");
        let j = u.journal();
        let sudah = Cell::new(false);
        let cb = |done: u64, _: u64| {
            if done > 0 && !sudah.replace(true) {
                fs::write(&b, b"isi baru yang lebih panjang").unwrap();
            }
        };
        let r = move_items(vec![target(&a), target(&b)], &Dest::Existing(dest.clone()), &ctx_bebas(), &j, opts, &cb, &AtomicBool::new(false)).unwrap();
        assert_eq!(alasan(&r.skipped, &b), Some(SkipReason::BerubahSejakDipindai));
        assert_eq!(fs::read(&b).unwrap(), b"isi baru yang lebih panjang");
        assert!(dest.join("a.txt").exists() && !dest.join("b.txt").exists());
    }
}

/// Alur layar Rapikan dari ujung ke ujung dengan file sintetis: pindai, cari, pindahkan yang relevan (instan, lalu
/// jalur salin seperti antar drive), dan urungkan keduanya.
#[test]
fn ac13_ac14_rapikan_cari_pindah_instan_dan_salin_lalu_urungkan() {
    let u = Uji::new();
    let a = u.fx.p("data/zeta_notulen.txt");
    let b = u.fx.p("data/Zeta Proyek/rincian.bin");
    let lain = u.fx.p("data/lain.txt");
    tulis(&a, b"notulen zeta sintetis");
    tulis(&b, &[9u8; 5000]);
    tulis(&lain, b"tidak ikut");
    let data = u.fx.p("data");
    let tujuan = u.fx.dir("tujuan");

    for (opts, nama) in [(BIASA, "instan"), (SALIN, "salin")] {
        let pohon = lega_core::scan::scan(&data, &|_| {}, &AtomicBool::new(false)).unwrap();
        let o = lega_core::search::SearchOpts { fuzzy: false, archives: false, drives: None, kind: lega_core::search::KindFilter::Semua };
        let hits = lega_core::search::search_names(&[&pohon], "zeta", &o);
        let t: Vec<Target> = hits.iter().filter(|h| h.relevant).map(|h| target(&h.path)).collect();
        assert_eq!(t.len(), 2, "{nama}: {hits:?}");
        let dest = Dest::Existing(tujuan.clone());
        let j = u.journal();
        let r = pindah(t, &dest, &j, opts).unwrap();
        assert!(r.skipped.is_empty(), "{nama}: {:?}", r.skipped);
        assert_eq!(r.done.len(), 2, "{nama}");
        assert!(tujuan.join("zeta_notulen.txt").exists() && tujuan.join("Zeta Proyek/rincian.bin").exists(), "{nama}");
        assert!(!a.exists() && !b.exists() && lain.exists(), "{nama}");

        let un = undo_with(r.op_id, &j, &opts).unwrap();
        assert!(un.skipped.is_empty(), "{nama}: {:?}", un.skipped);
        assert_eq!(fs::read(&a).unwrap(), b"notulen zeta sintetis", "{nama}");
        assert_eq!(fs::read(&b).unwrap(), vec![9u8; 5000], "{nama}");
        assert!(!tujuan.join("zeta_notulen.txt").exists() && !tujuan.join("Zeta Proyek").exists(), "{nama}");
        tidak_ada_sementara(&tujuan);
    }
}

/// Satuan progres pindah: `on_progress` menghitung byte, `on_item` menghitung item.
#[test]
fn r27_ac13_progres_pindah_dalam_byte_dan_jumlah_item() {
    for opts in [BIASA, SALIN] {
        let u = Uji::new();
        let (a, b) = (u.fx.file("src/a.bin", 5000), u.fx.file("src/b.bin", 100));
        let dest = u.fx.dir("tujuan");
        let j = u.journal();
        let (byte, item) = (std::cell::RefCell::new(Vec::new()), std::cell::RefCell::new(Vec::new()));
        move_items_berhitung(
            vec![target(&a), target(&b)], &Dest::Existing(dest), &ctx_bebas(), &j, opts,
            &|s, t| byte.borrow_mut().push((s, t)),
            &|s, t| item.borrow_mut().push((s, t)),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(byte.borrow().last(), Some(&(5100, 5100)), "byte, bukan jumlah item");
        assert_eq!(*item.borrow(), vec![(0, 2), (1, 2), (2, 2)]);
    }
}

#[test]
fn r23_folder_baru_yang_sudah_ada_dinyatakan_di_rencana() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 4);
    let induk = u.fx.dir("induk");
    u.fx.dir("induk/sudah");
    let rencana = |d: &Dest| plan_move(&[target(&a)], d, &ctx_bebas());
    let baru = |nama: &str| Dest::New { parent: induk.clone(), name: nama.into() };
    assert!(rencana(&baru("sudah")).dest_exists);
    assert!(!rencana(&baru("belum")).dest_exists);
    assert!(rencana(&Dest::Existing(induk.clone())).dest_exists);
}

#[test]
fn r23_panjang_nama_folder_dihitung_dalam_satuan_utf16() {
    let u = Uji::new();
    let a = u.fx.file("src/a.txt", 4);
    let induk = u.fx.dir("induk");
    let rencana = |nama: String| plan_move(&[target(&a)], &Dest::New { parent: induk.clone(), name: nama }, &ctx_bebas()).blocked;
    // 128 huruf di luar BMP = 256 satuan UTF-16, batas NTFS 255.
    assert_eq!(rencana("\u{1F4C1}".repeat(128)).as_deref(), Some("Nama folder baru terlalu panjang"));
    assert_eq!(rencana("\u{1F4C1}".repeat(127)), None);
}

#[test]
fn r32_item_di_karantina_tidak_bisa_dipindahkan() {
    let u = Uji::new();
    let a = u.fx.file(".lega-karantina/20000229-030405/a.txt", 5);
    let dest = u.fx.dir("tujuan");
    let r = pindah(vec![target(&a)], &Dest::Existing(dest.clone()), &u.journal(), BIASA).unwrap();
    assert!(r.done.is_empty());
    assert!(alasan(&r.skipped, &a).unwrap().to_string().contains("Riwayat"));
    assert!(a.exists());
}

/// Huruf drive yang tidak terpasang di mesin ini.
fn drive_kosong() -> PathBuf {
    ('D'..='Z').rev().map(|c| PathBuf::from(format!("{c}:\\"))).find(|p| fs::metadata(p).is_err()).expect("huruf drive bebas")
}

#[test]
fn r34_urungkan_pindah_saat_drive_dilepas_tetap_bisa_dicoba_lagi() {
    let u = Uji::new();
    let j = u.journal();
    let it = lega_core::OpItem { from: u.fx.p("a.txt"), to: Some(drive_kosong().join("x\\a.txt")), size: 1, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Move { dest: drive_kosong().join("x") }, std::slice::from_ref(&it)).unwrap();
    j.finish(id, vec![it], OpStatus::Selesai).unwrap();
    let un = undo(id, &j).unwrap();
    assert!(un.skipped[0].1.to_string().contains("tidak terpasang"), "{:?}", un.skipped);
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Selesai);
}

#[test]
fn r34_urungkan_pindah_terputus_dengan_sumber_tersisa_tidak_menutup_entri() {
    let u = Uji::new();
    let a = u.fx.p("src/album");
    tulis(&a.join("sisa.txt"), b"s");
    let to = u.fx.p("tujuan/album");
    tulis(&to.join("sisa.txt"), b"s");
    tulis(&to.join("sudah.txt"), b"d");
    let j = u.journal();
    let it = lega_core::OpItem { from: a.clone(), to: Some(to.clone()), size: 2, ok: false, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Move { dest: u.fx.p("tujuan") }, &[it]).unwrap();
    drop(j);
    let j = u.journal(); // dibuka ulang sesudah "crash": TidakSelesai
    let un = undo(id, &j).unwrap();
    let teks = un.skipped[0].1.to_string();
    assert!(teks.contains("asal dan di tujuan"), "{teks}");
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::TidakSelesai, "masih bisa dicoba lagi");
    assert!(a.join("sisa.txt").exists() && to.join("sudah.txt").exists(), "tidak ada yang disentuh");
    // Sesudah pengguna memindahkan sisa di asal, urungkan berhasil penuh.
    fs::rename(&a, u.fx.p("src/album lama")).unwrap();
    undo(id, &j).unwrap();
    assert!(a.join("sudah.txt").exists());
}
