//! Kueri pohon: anak + "Lainnya", kategori dominan, urutan kolom, File Besar (R-7, R-9, R-10, R-11;
//! AC-4 sisi data, AC-5, AC-6).

mod common;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use common::Fixture;
use lega_core::tree::{SortKey, top_files};
use lega_core::{Category, FileKind, Node, NodeId, ProtectCtx, Tree, WAKTU_TIDAK_DIKETAHUI, scan};

const MB: u64 = 1024 * 1024;

fn node(name: &str, parent: Option<u32>, is_dir: bool, size: u64) -> Node {
    Node {
        name: name.into(),
        parent: parent.map(NodeId),
        is_dir,
        size,
        files: if is_dir { 0 } else { 1 },
        mtime: WAKTU_TIDAK_DIKETAHUI,
        created: WAKTU_TIDAK_DIKETAHUI,
        category: Category::Lainnya,
        link: false,
        unreadable: false,
    }
}

/// Akar `R:\data` dengan file-file `(nama, ukuran)` langsung di bawahnya; ukuran akar dijumlahkan.
fn tree_datar(files: &[(&str, u64)]) -> Tree {
    let total: u64 = files.iter().map(|f| f.1).sum();
    let mut root = node("R:\\data", None, true, total);
    root.files = files.len() as u64;
    let mut nodes = vec![root];
    for (n, s) in files {
        nodes.push(node(n, Some(0), false, *s));
    }
    Tree::from_nodes(PathBuf::from("R:\\data"), nodes, vec![])
}

fn ctx() -> ProtectCtx {
    ProtectCtx::new("C:\\".as_ref(), "C:\\Windows".as_ref(), "C:\\Users\\Saya".as_ref(), "C:\\Users".as_ref())
}

#[test]
fn r7_satu_anak_kecil_tampil_dengan_namanya_sendiri() {
    let t = tree_datar(&[("besar.bin", 1000), ("catatan.txt", 3)]);
    for (sort, desc) in [(SortKey::Size, true), (SortKey::Size, false), (SortKey::Name, true)] {
        let v = t.view_children(t.root, sort, desc);
        let k = v.last().unwrap(); // tetap di petak gabungan: selalu terakhir
        assert_eq!((k.name.as_str(), k.id, k.size, k.other_count), ("catatan.txt", Some(NodeId(2)), 3, 1));
        assert!(!k.is_dir);
    }
}

#[test]
fn r7_ac4_anak_kecil_digabung_lainnya() {
    let t = tree_datar(&[("besar.bin", 1000), ("sedang.bin", 500), ("a.bin", 4), ("b.bin", 3)]);
    let v = t.view_children(t.root, SortKey::Size, true);
    let nama: Vec<&str> = v.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nama, ["besar.bin", "sedang.bin", "Lainnya"]);
    let l = &v[2];
    assert_eq!((l.id, l.size, l.files, l.other_count, l.category), (None, 7, 2, 2, Category::Lainnya));
    assert!((l.share - 7.0 / 1507.0).abs() < 1e-6);
    assert!((v[0].share - 1000.0 / 1507.0).abs() < 1e-6);
    assert!(v[0].id.is_some());

    // Tepat 0,5% tidak digabung; di bawahnya digabung.
    let t = tree_datar(&[("a", 995), ("tepat", 5)]);
    let nama = |t: &Tree| t.view_children(t.root, SortKey::Size, true).into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(nama(&t), ["a", "tepat"]);
    let t = tree_datar(&[("a", 980), ("dua_persen", 20)]);
    assert_eq!(nama(&t), ["a", "dua_persen"]);
    let t = tree_datar(&[("a", 996), ("kurang", 4)]);
    assert_eq!(nama(&t), ["a", "kurang"]); // satu anak kecil memakai namanya sendiri
    assert_eq!(t.view_children(t.root, SortKey::Size, true).last().unwrap().other_count, 1);

    // Tanpa anak kecil: tidak ada "Lainnya". Lainnya selalu terakhir, juga saat urutan menaik.
    let t = tree_datar(&[("a", 10), ("b", 20)]);
    assert!(t.view_children(t.root, SortKey::Size, false).iter().all(|c| c.id.is_some()));
    let t = tree_datar(&[("kecil", 1), ("mungil", 1), ("b", 5000), ("c", 3000)]);
    let v = t.view_children(t.root, SortKey::Size, false);
    assert_eq!(v.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["c", "b", "Lainnya"]);

    // Total 0: share 0, tidak ada pembagian dengan nol, tidak ada penggabungan.
    let t = tree_datar(&[("kosong1", 0), ("kosong2", 0)]);
    let v = t.view_children(t.root, SortKey::Size, true);
    assert_eq!(v.len(), 2);
    assert!(v.iter().all(|c| c.share == 0.0));
}

#[test]
fn r9_ac5_kategori_dominan_menurut_byte() {
    let fx = Fixture::new();
    for i in 0..10 {
        fx.file(&format!("proyek/kode{i}.rs"), 1024);
    }
    fx.file("proyek/film.mp4", 1024 * 1024);
    // Banyak file tapi sedikit byte kalah dari satu file besar; sub-folder ikut dihitung per byte.
    fx.file("campur/a.rs", 100);
    fx.file("campur/dalam/b.mp4", 5000);
    let cancel = AtomicBool::new(false);
    let t = scan(fx.path(), &|_| {}, &cancel).expect("pindai");
    let cari = |nama: &str| *t.children(t.root).iter().find(|&&c| &*t.node(c).name == nama).unwrap();
    assert_eq!(t.node(cari("proyek")).category, Category::Media);
    assert_eq!(t.node(cari("campur")).category, Category::Media);
    assert_eq!(t.node(t.root).category, Category::Media);
    // Lewat kueri tampilan juga.
    let v = t.view_children(t.root, SortKey::Name, false);
    assert!(v.iter().filter(|c| c.name != "Lainnya").all(|c| c.category == Category::Media));
}

#[test]
fn r10_urut_kolom() {
    let t = tree_datar(&[("banana.txt", 30), ("Apel.txt", 10), ("cherry.txt", 20)]);
    let nama = |s: SortKey, desc: bool| -> Vec<String> {
        t.view_children(t.root, s, desc).into_iter().map(|c| c.name).collect()
    };
    assert_eq!(nama(SortKey::Name, false), ["Apel.txt", "banana.txt", "cherry.txt"]);
    assert_eq!(nama(SortKey::Name, true), ["cherry.txt", "banana.txt", "Apel.txt"]);
    assert_eq!(nama(SortKey::Size, true), ["banana.txt", "cherry.txt", "Apel.txt"]);
    assert_eq!(nama(SortKey::Size, false), ["Apel.txt", "cherry.txt", "banana.txt"]);

    // Jumlah file dan waktu diubah (waktu tidak diketahui paling awal saat menaik).
    let mut nodes = vec![node("R:\\data", None, true, 60)];
    nodes[0].files = 3;
    let mut d = node("d", Some(0), true, 20);
    d.files = 9;
    d.mtime = 500;
    let mut f = node("f", Some(0), false, 20);
    f.mtime = 100;
    let g = node("g", Some(0), false, 20);
    nodes.extend([d, f, g]);
    let t = Tree::from_nodes(PathBuf::from("R:\\data"), nodes, vec![]);
    let n = |s: SortKey, desc: bool| -> Vec<String> {
        t.view_children(t.root, s, desc).into_iter().map(|c| c.name).collect()
    };
    assert_eq!(n(SortKey::Files, true)[0], "d");
    assert_eq!(n(SortKey::Mtime, false), ["g", "f", "d"]);
    assert_eq!(n(SortKey::Mtime, true), ["d", "f", "g"]);
    // Ukuran sama: urutan stabil menurut nama, deterministik.
    assert_eq!(n(SortKey::Size, true), ["d", "f", "g"]);
}

fn tree_600() -> Tree {
    // 600 file 1..=600 MB; setiap 5 file pertama ber-ekstensi .zip.
    let files: Vec<(String, u64)> = (1..=600u64)
        .map(|i| (format!("f{i:03}.{}", if i % 5 == 0 { "zip" } else { "bin" }), i * MB))
        .collect();
    let refs: Vec<(&str, u64)> = files.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    tree_datar(&refs)
}

#[test]
fn r11_ac6_top_files_filter() {
    let t = tree_600();
    let c = ctx();
    let r = top_files(&[&t], 500, 100 * MB, None, &c);
    assert_eq!(r.len(), 500);
    assert!(r.windows(2).all(|w| w[0].size >= w[1].size), "menurun");
    assert_eq!(r[0].size, 600 * MB);
    assert_eq!(r.last().unwrap().size, 101 * MB);
    assert!(r.iter().all(|b| b.tree_idx == 0 && !b.protected));
    assert_eq!(r[0].path, PathBuf::from("R:\\data").join("f600.zip"));

    let a = top_files(&[&t], 500, 0, Some(FileKind::Arsip), &c);
    assert_eq!(a.len(), 120);
    assert!(a.iter().all(|b| b.kind == FileKind::Arsip && b.path.extension().unwrap() == "zip"));
    // Batas n: hanya n terbesar.
    let tiga = top_files(&[&t], 3, 0, None, &c);
    assert_eq!(tiga.iter().map(|b| b.size / MB).collect::<Vec<_>>(), [600, 599, 598]);
    assert!(top_files(&[&t], 0, 0, None, &c).is_empty());
}

#[test]
fn r11_top_files_banyak_pohon_seri_dan_terlindungi() {
    let a = tree_datar(&[("seri.bin", 50), ("a.bin", 10)]);
    let nodes = vec![node("C:\\Windows", None, true, 50 + 80), node("sys.dll", Some(0), false, 80), node("seri.bin", Some(0), false, 50)];
    let b = Tree::from_nodes(PathBuf::from("C:\\Windows"), nodes, vec![]);
    let r = top_files(&[&a, &b], 10, 0, None, &ctx());
    let ringkas: Vec<(String, usize, bool)> =
        r.iter().map(|x| (x.path.display().to_string(), x.tree_idx, x.protected)).collect();
    assert_eq!(
        ringkas,
        [
            ("C:\\Windows\\sys.dll".to_string(), 1, true),
            // Ukuran sama (50): urut menurut path, "C:\Windows\..." < "R:\data\...".
            ("C:\\Windows\\seri.bin".to_string(), 1, true),
            ("R:\\data\\seri.bin".to_string(), 0, false),
            ("R:\\data\\a.bin".to_string(), 0, false),
        ]
    );
    // Seri di batas n: yang terpilih ditentukan path, bukan urutan simpul.
    let r = top_files(&[&a, &b], 2, 0, None, &ctx());
    assert_eq!(r[1].path, PathBuf::from("C:\\Windows\\seri.bin"));
}

#[test]
fn apply_removed_mengurangi_leluhur() {
    // R -> d -> {x (100), e -> {y (40)}}, z (10)
    let mut nodes = vec![
        node("R:\\data", None, true, 150),
        node("d", Some(0), true, 140),
        node("z", Some(0), false, 10),
        node("x", Some(1), false, 100),
        node("e", Some(1), true, 40),
        node("y", Some(4), false, 40),
    ];
    nodes[0].files = 3;
    nodes[1].files = 2;
    nodes[4].files = 1;
    let mut t = Tree::from_nodes(PathBuf::from("R:\\data"), nodes, vec![]);
    t.apply_removed(&[NodeId(3)]);
    assert_eq!((t.node(NodeId(1)).size, t.node(NodeId(1)).files), (40, 1));
    assert_eq!((t.node(t.root).size, t.node(t.root).files), (50, 2));
    let v = t.view_children(NodeId(1), SortKey::Size, true);
    assert_eq!(v.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["e"]);
    let r = top_files(&[&t], 10, 0, None, &ctx());
    assert!(r.iter().all(|b| b.path.file_name().unwrap() != "x"));

    // Folder dihapus: isinya ikut hilang dari File Besar; id ganda dan anak dari folder
    // yang ikut dihapus tidak mengurangi dua kali.
    t.apply_removed(&[NodeId(4), NodeId(5), NodeId(4)]);
    assert_eq!((t.node(NodeId(1)).size, t.node(NodeId(1)).files), (0, 0));
    assert_eq!((t.node(t.root).size, t.node(t.root).files), (10, 1));
    let r = top_files(&[&t], 10, 0, None, &ctx());
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].path.file_name().unwrap(), "z");
    assert!(t.view_children(NodeId(1), SortKey::Size, true).is_empty());
}

#[test]
fn r4_tak_lengkap_menandai_folder_yang_tidak_terbaca_dan_semua_leluhurnya() {
    let mut nodes = vec![node("R:\\data", None, true, 10), node("a", Some(0), true, 10), node("b", Some(1), true, 0), node("c", Some(0), true, 0), node("x", Some(1), false, 10)];
    nodes[2].unreadable = true;
    let t = Tree::from_nodes(PathBuf::from("R:\\data"), nodes, vec![]);
    let tl: Vec<bool> = (0..5).map(|i| t.tak_lengkap(NodeId(i))).collect();
    assert_eq!(tl, [true, true, true, false, false]);
    // Petak gabungan yang memuat folder tak lengkap ikut ditandai.
    let mut nodes = vec![node("R:\\data", None, true, 1003), node("besar", Some(0), false, 1000), node("k1", Some(0), true, 2), node("k2", Some(0), false, 1)];
    nodes[2].unreadable = true;
    let t = Tree::from_nodes(PathBuf::from("R:\\data"), nodes, vec![]);
    let v = t.view_children(t.root, SortKey::Size, true);
    assert_eq!((v[1].id, v[1].tak_lengkap, v[0].tak_lengkap), (None, true, false));
}

#[test]
fn r7_r10_anak_terurut_memuat_semua_anak_termasuk_yang_kecil() {
    let t = tree_datar(&[("besar.bin", 1000), ("a.bin", 4), ("B.bin", 3), ("nol.bin", 0)]);
    let nama = |s, d| t.anak_terurut(t.root, s, d).into_iter().map(|i| t.node(i).name.to_string()).collect::<Vec<_>>();
    assert_eq!(nama(SortKey::Size, true), ["besar.bin", "a.bin", "B.bin", "nol.bin"]);
    assert_eq!(nama(SortKey::Name, false), ["a.bin", "B.bin", "besar.bin", "nol.bin"]);
}
