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
