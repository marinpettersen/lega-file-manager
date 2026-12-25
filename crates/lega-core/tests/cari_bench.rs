//! Ukuran pencarian pada pohon sintetis sejuta node (R-19, R-U7). Diabaikan pada run biasa:
//! `cargo test -p lega-core --release --test cari_bench -- --ignored --nocapture`

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use lega_core::search::{KindFilter, SearchOpts, cari, search_names};
use lega_core::tree::WAKTU_TIDAK_DIKETAHUI;
use lega_core::{Category, Node, NodeId, Tree};

const KATA: [&str; 12] = ["laporan", "notulen", "foto", "data", "rencana", "anggaran", "arsip", "catatan", "video", "ekspor", "cadangan", "surel"];

fn node(name: String, parent: Option<u32>, is_dir: bool) -> Node {
    Node { name: name.into(), parent: parent.map(NodeId), is_dir, size: 10, files: 1, mtime: WAKTU_TIDAK_DIKETAHUI, created: WAKTU_TIDAK_DIKETAHUI, category: Category::Lainnya, link: false, unreadable: false }
}

/// Akar, 100 folder, tiap folder 100 subfolder, tiap subfolder 99 file: 1.000.101 node.
fn pohon() -> Tree {
    let mut v = vec![node("C:\\".into(), None, true)];
    for a in 0..100u32 {
        v.push(node(format!("Proyek {a:03}"), Some(0), true));
    }
    for a in 0..100u32 {
        for b in 0..100u32 {
            v.push(node(format!("{} {b:03}", KATA[(b % 12) as usize]), Some(1 + a), true));
        }
    }
    for s in 0..10_000u32 {
        for f in 0..99u32 {
            let i = s * 99 + f;
            let kata = KATA[((i * 7 + 3) % 12) as usize];
            v.push(node(format!("{kata}_Rapat-{i:07}.docx"), Some(101 + s), false));
        }
    }
    Tree::from_nodes(PathBuf::from("C:\\"), v, Vec::new())
}

#[test]
#[ignore = "ukuran, bukan pemeriksaan"]
fn r19_ru7_ukur_cari_sejuta_node() {
    let t = pohon();
    let o = SearchOpts { fuzzy: true, archives: false, drives: None, kind: KindFilter::Semua };
    for kw in ["a", "laporan", "rencana", "zzzz"] {
        let pohon = [&t];
        let mulai = Instant::now();
        let h = cari(&pohon, kw, &o, &AtomicBool::new(false)).unwrap();
        let pertama = h.halaman(&pohon, 0, 2000).len();
        let ms1 = mulai.elapsed().as_millis();
        let mulai = Instant::now();
        let lanjut = h.halaman(&pohon, 18_000, 2000).len();
        let ms2 = mulai.elapsed().as_millis();
        let mulai = Instant::now();
        let n = search_names(&pohon, kw, &o).len();
        println!("{kw:8} {n:>8} hasil: halaman pertama ({pertama}) {ms1:>5} ms, halaman ke-10 ({lanjut}) {ms2:>3} ms, seluruhnya sekaligus {:>5} ms", mulai.elapsed().as_millis());
    }
}
