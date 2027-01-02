//! Pemindai dan pohon hasil (R-2, R-3, R-4, R-5; AC-1, AC-2, AC-3; Review Focus 1).

mod common;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::Fixture;
use lega_core::{Category, NodeId, ScanError, ScanProgress, Tree, scan};

const MIB: u64 = 1024 * 1024;

fn scan_ok(root: &Path) -> Tree {
    let cancel = AtomicBool::new(false);
    scan(root, &|_| {}, &cancel).expect("pindai berhasil")
}

/// Cari node lewat path relatif berpemisah `/`.
fn find(tree: &Tree, rel: &str) -> NodeId {
    let mut cur = tree.root;
    for part in rel.split('/') {
        cur = *tree
            .children(cur)
            .iter()
            .find(|&&c| &*tree.node(c).name == part)
            .unwrap_or_else(|| panic!("{part} tidak ditemukan di {rel}"));
    }
    cur
}

#[test]
fn r2_r3_ac1_ukuran_folder_jumlah_anak() {
    let fx = Fixture::new();
    fx.file("a/x.txt", 10);
    fx.file("a/y.mp4", 20);
    fx.file("b/z.txt", 5);

    let cancel = AtomicBool::new(false);
    let last = RefCell::new(None::<ScanProgress>);
    let calls = Cell::new(0u32);
    let tree = scan(
        fx.path(),
        &|p| {
            calls.set(calls.get() + 1);
            *last.borrow_mut() = Some(p.clone());
        },
        &cancel,
    )
    .expect("pindai berhasil");

    let root = tree.node(tree.root);
    assert_eq!(root.size, 35);
    assert_eq!(root.files, 3);
    assert!(root.is_dir);
    let a = find(&tree, "a");
    assert_eq!(tree.node(a).size, 30);
    assert_eq!(tree.node(a).files, 2);
    assert_eq!(tree.node(find(&tree, "b")).size, 5);
    // Folder = jumlah anaknya, untuk setiap folder.
    for (i, n) in tree.nodes.iter().enumerate() {
        if n.is_dir {
            let sum: u64 = tree.children(NodeId(i as u32)).iter().map(|&c| tree.node(c).size).sum();
            assert_eq!(n.size, sum, "folder {} bukan jumlah anaknya", n.name);
        }
    }
    // Kategori: file dari ekstensi, folder dominan menurut byte (y.mp4 20 B > x.txt 10 B).
    assert_eq!(tree.node(find(&tree, "a/x.txt")).category, Category::Doc);
    assert_eq!(tree.node(a).category, Category::Media);
    // Waktu diketahui untuk file biasa.
    let x = tree.node(find(&tree, "a/x.txt"));
    assert!(x.mtime > 1_600_000_000 && x.created > 1_600_000_000);
    // Path lengkap disusun ulang dari akar.
    assert_eq!(tree.path_of(find(&tree, "b/z.txt")), fx.path().join("b").join("z.txt"));
    assert_eq!(tree.path_of(tree.root), fx.path());
    assert!(tree.unreadable.is_empty());
    // Progres: ada panggilan akhir dengan total yang benar.
    assert!(calls.get() >= 1);
    let last = last.borrow().clone().expect("ada progres");
    assert_eq!(last.files, 3);
    assert_eq!(last.bytes, 35);
}

#[cfg(windows)]
#[test]
fn r2_ac1_junction_tidak_diikuti() {
    let fx = Fixture::new();
    fx.file("a/x.txt", 10);
    fx.file("a/y.txt", 20);
    fx.file("b/z.txt", 5);
    fx.junction("j", "a");

    let tree = scan_ok(fx.path());
    let j = tree.node(find(&tree, "j"));
    assert!(j.link, "junction harus ditandai tautan");
    assert_eq!(j.size, 0);
    assert!(tree.children(find(&tree, "j")).is_empty(), "junction tidak boleh ditelusuri");
    assert_eq!(tree.node(tree.root).size, 35);
    assert_eq!(tree.node(tree.root).files, 3);
}

#[test]
fn r3_ac1_hardlink_dihitung_sekali() {
    let fx = Fixture::new();
    let asli = fx.file("asli.bin", (2 * MIB) as usize);
    std::fs::create_dir_all(fx.p("lain")).unwrap();
    std::fs::hard_link(&asli, fx.p("lain/kembar.bin")).expect("buat hardlink");

    let tree = scan_ok(fx.path());
    assert_eq!(tree.node(tree.root).size, 2 * MIB);
    let total: u64 = ["asli.bin", "lain/kembar.bin"].iter().map(|r| tree.node(find(&tree, r)).size).sum();
    assert_eq!(total, 2 * MIB);
}

/// Mencabut deny ACE saat test selesai, termasuk saat panik, agar tempdir bisa dihapus.
#[cfg(windows)]
struct BukaAkses(PathBuf);

#[cfg(windows)]
impl Drop for BukaAkses {
    fn drop(&mut self) {
        let _ = std::process::Command::new("icacls").arg(&self.0).args(["/remove:d", "*S-1-1-0"]).output();
    }
}

#[cfg(windows)]
#[test]
fn r4_ac2_folder_tak_terbaca_dicatat() {
    let fx = Fixture::new();
    fx.file("biasa/a.txt", 7);
    fx.file("terkunci/rahasia.txt", 100);
    let terkunci = fx.p("terkunci");

    let out = std::process::Command::new("icacls")
        .arg(&terkunci)
        .args(["/deny", "*S-1-1-0:(OI)(CI)(RX)"])
        .output()
        .expect("jalankan icacls");
    let _guard = BukaAkses(terkunci.clone());
    assert!(out.status.success(), "icacls gagal: {}", String::from_utf8_lossy(&out.stderr));
    if std::fs::read_dir(&terkunci).is_ok() {
        // Lingkungan ini mengabaikan deny ACE, jadi skenario tidak bisa dibuat.
        eprintln!("LEWATI r4_ac2: deny ACE tidak memblokir read_dir di lingkungan ini");
        return;
    }

    let tree = scan_ok(fx.path());
    assert!(
        tree.unreadable.iter().any(|u| u.path == terkunci && !u.reason.is_empty()),
        "folder terkunci harus tercatat: {:?}",
        tree.unreadable
    );
    assert!(tree.unreadable.iter().any(|u| u.reason == "Akses ditolak"));
    let id = find(&tree, "terkunci");
    assert!(tree.node(id).is_dir);
    assert!(tree.node(id).unreadable, "folder tak terbaca tidak boleh tampil sebagai folder 0 B biasa");
    assert!(!tree.node(find(&tree, "biasa")).unreadable);
    assert_eq!(tree.node(tree.root).size, 7);
}

#[test]
fn r5_ac3_batal() {
    let fx = Fixture::new();
    for d in 0..20 {
        for f in 0..25 {
            fx.file(&format!("d{d}/f{f}.txt"), 1);
        }
    }
    let cancel = AtomicBool::new(false);
    let t0 = Instant::now();
    let res = scan(fx.path(), &|_| cancel.store(true, Ordering::Relaxed), &cancel);
    assert!(matches!(res, Err(ScanError::Cancelled)), "harus Err(Cancelled), dapat {:?}", res.map(|t| t.nodes.len()));
    assert!(t0.elapsed() < Duration::from_secs(1), "pembatalan lambat: {:?}", t0.elapsed());
}

#[test]
fn r5_akar_tak_terbaca_error() {
    let fx = Fixture::new();
    let cancel = AtomicBool::new(false);
    let res = scan(&fx.p("tidak-ada"), &|_| {}, &cancel);
    assert!(matches!(res, Err(ScanError::RootUnreadable(_))));
}

#[test]
fn rf_path_panjang_dan_unicode() {
    let fx = Fixture::new();
    let segs: Vec<String> = (0..9).map(|i| format!("folder é 😀 cukup panjang nomor {i:02}")).collect();
    let mut rel = segs.join("/");
    rel.push_str("/berkas é 😀.bin");

    let mut full = fx.path().to_path_buf();
    for s in &segs {
        full.push(s);
    }
    // Buat lewat path verbatim `\\?\` agar lolos batas MAX_PATH.
    let verbatim = PathBuf::from(format!(r"\\?\{}", full.display()));
    std::fs::create_dir_all(&verbatim).expect("buat folder panjang");
    std::fs::write(verbatim.join("berkas é 😀.bin"), vec![1u8; 1234]).expect("tulis file panjang");
    let file_path = full.join("berkas é 😀.bin");
    assert!(file_path.as_os_str().len() > 300);

    let tree = scan_ok(fx.path());
    let id = find(&tree, &rel);
    assert_eq!(tree.node(id).size, 1234);
    assert_eq!(tree.path_of(id), file_path);
    assert_eq!(tree.node(tree.root).size, 1234);
    assert!(tree.unreadable.is_empty(), "{:?}", tree.unreadable);
}

/// Pasang reparse point pihak ketiga (bukan name surrogate, tag 0x00000123) pada
/// file biasa lewat `FSCTL_SET_REPARSE_POINT`. Tidak butuh hak Administrator.
#[cfg(windows)]
fn pasang_reparse_bukan_tautan(path: &Path) {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            h: *mut core::ffi::c_void,
            code: u32,
            inbuf: *const u8,
            insize: u32,
            outbuf: *mut u8,
            outsize: u32,
            returned: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const TAG: u32 = 0x0000_0123; // bit Microsoft (31) dan name surrogate (29) mati

    let data = [7u8; 8];
    // REPARSE_GUID_DATA_BUFFER: tag u32, panjang data u16, cadangan u16, GUID 16 byte, data.
    let mut buf = Vec::new();
    buf.extend_from_slice(&TAG.to_le_bytes());
    buf.extend_from_slice(&(data.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&[0x4c, 0x65, 0x67, 0x61, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    buf.extend_from_slice(&data);

    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .expect("buka file");
    let mut ret = 0u32;
    // SAFETY: handle valid selama `f` hidup; buffer masukan milik kita.
    let ok = unsafe {
        DeviceIoControl(
            f.as_raw_handle(),
            FSCTL_SET_REPARSE_POINT,
            buf.as_ptr(),
            buf.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut ret,
            std::ptr::null_mut(),
        )
    };
    assert!(ok != 0, "FSCTL_SET_REPARSE_POINT gagal: {}", std::io::Error::last_os_error());
}

#[cfg(windows)]
#[test]
fn r2_reparse_bukan_tautan_tetap_dihitung() {
    use std::os::windows::fs::MetadataExt;
    let fx = Fixture::new();
    let f = fx.file("awan/placeholder.docx", 4321);
    fx.file("awan/biasa.txt", 9);
    pasang_reparse_bukan_tautan(&f);
    let attrs = std::fs::symlink_metadata(&f).unwrap().file_attributes();
    assert!(attrs & 0x400 != 0, "file harus punya atribut reparse point");

    let tree = scan_ok(fx.path());
    let n = tree.node(find(&tree, "awan/placeholder.docx"));
    assert!(!n.link, "reparse point bukan name surrogate tidak boleh dianggap tautan");
    assert_eq!(n.size, 4321);
    assert_eq!(n.files, 1);
    assert_eq!(tree.node(tree.root).size, 4321 + 9);
}

#[test]
fn r5_ac3_batal_sebelum_mulai_penelusur_berhenti() {
    // Deterministik: flag sudah menyala sebelum pindai, jadi penelusur sendiri
    // (cek per folder) harus berhenti sebelum membaca isi folder mana pun.
    let fx = Fixture::new();
    for f in 0..10 {
        fx.file(&format!("f{f}.txt"), 3);
        fx.file(&format!("sub/g{f}.txt"), 3);
    }
    let cancel = AtomicBool::new(true);
    let last = RefCell::new(None::<ScanProgress>);
    let res = scan(fx.path(), &|p| *last.borrow_mut() = Some(p.clone()), &cancel);
    assert!(matches!(res, Err(ScanError::Cancelled)));
    let last = last.borrow().clone().expect("ada progres akhir");
    assert_eq!(last.files, 0, "penelusur tetap membaca folder setelah dibatalkan");
    assert_eq!(last.bytes, 0);
}

#[test]
fn r4_alasan_berbahasa_indonesia() {
    use lega_core::scan::alasan_tak_terbaca as alasan;
    use std::io::{Error, ErrorKind};
    assert_eq!(alasan(&Error::from_raw_os_error(5)), "Akses ditolak");
    assert_eq!(alasan(&Error::from_raw_os_error(32)), "Sedang dipakai");
    assert_eq!(alasan(&Error::from_raw_os_error(33)), "Sedang dipakai");
    assert_eq!(alasan(&Error::from_raw_os_error(2)), "Tidak ditemukan");
    assert_eq!(alasan(&Error::from_raw_os_error(3)), "Tidak ditemukan");
    // Kode lain tidak boleh membocorkan teks OS (bisa berbahasa Inggris).
    assert_eq!(alasan(&Error::from_raw_os_error(1117)), "Tidak bisa dibaca (kode 1117)");
    assert_eq!(alasan(&Error::new(ErrorKind::PermissionDenied, "denied")), "Akses ditolak");
    assert_eq!(alasan(&Error::other("some english text")), "Tidak bisa dibaca");
    let e = ScanError::RootUnreadable(Error::from_raw_os_error(1117));
    assert_eq!(e.to_string(), "Folder tidak bisa dibaca: Tidak bisa dibaca (kode 1117)");
}

#[test]
fn r3_placeholder_cloud_dihitung_nol() {
    use lega_core::scan::ukuran_lokal;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const OFFLINE: u32 = 0x1000;
    const ARCHIVE: u32 = 0x20;
    const REPARSE: u32 = 0x400;
    const PINNED: u32 = 0x0008_0000;
    // Hanya-online: tidak memakai ruang lokal.
    assert_eq!(ukuran_lokal(ARCHIVE | REPARSE | RECALL_ON_DATA_ACCESS, 5000), 0);
    assert_eq!(ukuran_lokal(RECALL_ON_OPEN, 5000), 0);
    assert_eq!(ukuran_lokal(OFFLINE | ARCHIVE, 5000), 0);
    // Sudah terunduh (OneDrive, reparse tanpa bit recall): ukuran logis.
    assert_eq!(ukuran_lokal(ARCHIVE | REPARSE | PINNED, 5000), 5000);
    assert_eq!(ukuran_lokal(ARCHIVE, 5000), 5000);
    assert_eq!(ukuran_lokal(0, 0), 0);
}

#[test]
fn r17_rincian_file_membedakan_nama_kedua_hardlink_dari_file_kosong_dan_yang_tak_terbuka() {
    use lega_core::scan::{IdentitasFile, identitas_file, rincian_file};
    let dir = tempfile::tempdir().unwrap();
    let (asli, kembar, kosong) = (dir.path().join("asli.bin"), dir.path().join("kembar.bin"), dir.path().join("kosong.txt"));
    std::fs::write(&asli, vec![1u8; 5000]).unwrap();
    std::fs::hard_link(&asli, &kembar).unwrap();
    std::fs::write(&kosong, b"").unwrap();
    let a = rincian_file(&asli);
    assert!(a.id.is_some());
    assert_eq!((a, a.panjang, a.id), (rincian_file(&kembar), Some(5000), identitas_file(&asli)));
    assert_eq!(rincian_file(&kosong).panjang, Some(0));
    assert_ne!(rincian_file(&kosong).id, a.id);
    assert_eq!(rincian_file(&dir.path().join("tidak-ada")), IdentitasFile::default());
}

#[test]
fn r5_r4_akar_yang_hilang_di_tengah_pindaian_adalah_galat_bukan_pohon_sebagian() {
    // Meniru drive yang dicabut: akar lenyap sebelum pindaian selesai. Hasil sebagian tidak boleh dianggap berhasil.
    let fx = Fixture::new();
    for f in 0..20 {
        fx.file(&format!("sub{f}/g.txt"), 3);
    }
    let akar = fx.path().join("drive");
    std::fs::rename(fx.path().join("sub0"), fx.path().join("cadangan")).unwrap();
    std::fs::create_dir(&akar).unwrap();
    std::fs::write(akar.join("a.txt"), b"abc").unwrap();
    let dihapus = Cell::new(false);
    let cancel = AtomicBool::new(false);
    let res = scan(
        &akar,
        &|_| {
            if !dihapus.replace(true) {
                // Tunggu penelusur selesai dan melepas handle, baru akarnya dihilangkan.
                std::thread::sleep(Duration::from_millis(200));
                std::fs::remove_dir_all(&akar).unwrap();
            }
        },
        &cancel,
    );
    assert!(matches!(res, Err(ScanError::RootUnreadable(_))), "{res:?}");
}
