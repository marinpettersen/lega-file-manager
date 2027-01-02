//! Pencarian kata kunci dan nama mirip (R-19, R-20, R-22, AC-11, P-4).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use lega_core::category::Category;
use lega_core::search::{Hit, KindFilter, MatchGroup, SearchOpts, cari, name_score, normalize, search_names, tokenize};
use lega_core::tree::{Node, NodeId, Tree, WAKTU_TIDAK_DIKETAHUI};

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

fn opts() -> SearchOpts {
    SearchOpts { fuzzy: true, archives: false, drives: None, kind: KindFilter::Semua }
}

/// Pohon uji: akar `C:\zz` berisi tiga file dan dua folder.
fn pohon_zeta() -> Tree {
    let nodes = vec![
        node("C:\\zz", None, true, 0),                  // 0 akar (namanya "zz", tidak boleh jadi hit)
        node("ZETA_notulen.docx", Some(0), false, 10),  // 1
        node("Zéta.txt", Some(0), false, 20),           // 2
        node("zeta-dashboard", Some(0), true, 30),      // 3
        node("ze-ta_rekap.xlsx", Some(0), false, 40),   // 4
        node("zetta.pdf", Some(0), false, 50),          // 5
        node("laporan.pdf", Some(0), false, 60),        // 6
        node("isi.json", Some(3), false, 70),           // 7 anak folder yang cocok, tidak cocok sendiri
    ];
    Tree::from_nodes(PathBuf::from("C:\\zz"), nodes, vec![])
}

fn nama_hit(hits: &[Hit]) -> Vec<String> {
    hits.iter().map(|h| h.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

#[test]
fn r19_r20_ac11_kata_kunci_zeta() {
    use MatchGroup::*;
    assert_eq!(name_score("ZETA_notulen.docx", "zeta"), Some((Nama, 1.0)));
    assert_eq!(name_score("Zéta.txt", "zeta"), Some((Nama, 1.0)));
    assert_eq!(name_score("zeta-dashboard", "zeta"), Some((Nama, 1.0)));
    assert_eq!(name_score("ze-ta_rekap.xlsx", "zeta"), Some((Mirip, 0.95)));
    let (g, s) = name_score("zetta.pdf", "zeta").unwrap();
    assert_eq!(g, Mirip);
    assert!((0.85..1.0).contains(&s), "skor zetta = {s}");
    assert_eq!(name_score("laporan.pdf", "zeta"), None);
}

#[test]
fn r19_tanpa_beda_huruf_dan_aksen() {
    use MatchGroup::*;
    assert_eq!(normalize("ÉCOLE Zéta"), "ecole zeta");
    assert_eq!(name_score("RÉSUMÉ.pdf", "resume"), Some((Nama, 1.0)));
    assert_eq!(name_score("resume.pdf", "RÉSUMÉ"), Some((Nama, 1.0)));
}

#[test]
fn r20_ekstensi_tidak_ikut_dinilai() {
    // ".pdf" tidak boleh membuat "pdf" cocok, dan tidak mengubah skor.
    assert_eq!(name_score("laporan.pdf", "pdf"), None);
    // File tanpa nama dasar (".gitignore") tetap dinilai utuh.
    assert_eq!(name_score(".gitignore", "gitignore"), Some((MatchGroup::Nama, 1.0)));
    // Folder: titik di nama bukan ekstensi.
    assert_eq!(name_score_dir("proyek.zeta", "zeta"), Some((MatchGroup::Nama, 1.0)));
    assert_eq!(name_score_dir("data.pdf", "pdf"), Some((MatchGroup::Nama, 1.0)));
}

fn name_score_dir(name: &str, kw: &str) -> Option<(MatchGroup, f32)> {
    lega_core::search::name_score_for(name, true, kw)
}

#[test]
fn r20_kata_kunci_kosong_atau_spasi_tanpa_hasil() {
    assert_eq!(name_score("zeta.txt", ""), None);
    assert_eq!(name_score("zeta.txt", "   "), None);
    let t = pohon_zeta();
    assert!(search_names(&[&t], "", &opts()).is_empty());
    assert!(search_names(&[&t], " \t ", &opts()).is_empty());
}

#[test]
fn r20_kata_kunci_pendek_hanya_nama() {
    use MatchGroup::*;
    assert_eq!(name_score("zeta.txt", "ze"), Some((Nama, 1.0)));
    // Kurang dari 3 karakter: tanpa fuzzy dan tanpa pemisah-dibuang.
    assert_eq!(name_score("z-e.txt", "ze"), None);
    assert_eq!(name_score("zxe.txt", "ze"), None);
    assert_eq!(name_score("zt.txt", "zt"), Some((Nama, 1.0)));
}

#[test]
fn r20_pagar_derau_token_pendek_tidak_cocok() {
    // Tanpa pagar panjang, "lap" mirip "laporan" (JW > 0,9). Dengan pagar: tidak cocok.
    for nama in ["lap.txt", "la.txt", "pola.txt", "a.txt", "of the.txt", "to and for.txt"] {
        assert_eq!(name_score(nama, "laporan"), None, "{nama} tidak boleh cocok");
    }
    // Panjang sebanding tetap cocok.
    let (g, s) = name_score("lapooran.txt", "laporan").unwrap();
    assert_eq!(g, MatchGroup::Mirip);
    assert!((0.85..1.0).contains(&s));
}

#[test]
fn r20_gabungan_dua_token_bersebelahan() {
    // Tiap token terlalu pendek terhadap kata kunci (pagar derau) dan (a) gagal karena
    // salah ketik; hanya gabungan "rekap"+"itulsi" = "rekapitulsi" yang cukup mirip.
    let (g, s) = name_score("rekap itulsi.txt", "rekapitulasi").unwrap();
    assert_eq!(g, MatchGroup::Mirip);
    assert!((0.85..1.0).contains(&s), "skor = {s}");
    assert_eq!(name_score("rekap.txt", "rekapitulasi"), None);
}

#[test]
fn r19_tanpa_fuzzy_tidak_ada_mirip() {
    let t = pohon_zeta();
    let hits = search_names(&[&t], "zeta", &SearchOpts { fuzzy: false, ..opts() });
    assert!(hits.iter().all(|h| h.group == MatchGroup::Nama));
    assert_eq!(hits.len(), 3);
}

#[test]
fn r19_r20_ac11_cari_di_pohon() {
    let t = pohon_zeta();
    let hits = search_names(&[&t], "zeta", &opts());
    // Akar dilewati, anak folder yang tidak cocok tidak ikut (folder tidak diperluas).
    assert_eq!(hits.len(), 5, "{:?}", nama_hit(&hits));
    // Urutan: kelompok, skor menurun, path.
    let urut: Vec<_> = hits.iter().map(|h| (h.group, h.path.file_name().unwrap().to_str().unwrap())).collect();
    assert_eq!(
        urut,
        vec![
            (MatchGroup::Nama, "ZETA_notulen.docx"),
            (MatchGroup::Nama, "Zéta.txt"),
            (MatchGroup::Nama, "zeta-dashboard"),
            (MatchGroup::Mirip, "zetta.pdf"), // skor ~0,96 > 0,95
            (MatchGroup::Mirip, "ze-ta_rekap.xlsx"),
        ]
    );
    assert!(hits[3].score > 0.95 && hits[3].score < 1.0 && hits[4].score == 0.95);
    let dir = &hits[2];
    assert!(dir.is_dir && dir.size == 30);
    assert_eq!(dir.path, PathBuf::from("C:\\zz").join("zeta-dashboard"));
    assert_eq!(hits[0].archive_hits, 0);
    assert_eq!(hits[0].archive_note, None);
}

#[test]
fn r22_status_awal_relevan() {
    let t = pohon_zeta();
    let hits = search_names(&[&t], "zeta", &opts());
    assert!(!hits.is_empty());
    for h in &hits {
        assert_eq!(h.relevant, h.group == MatchGroup::Nama, "{:?}", h.path);
    }
    assert!(hits.iter().any(|h| h.group == MatchGroup::Mirip && !h.relevant));
}

/// Satu file bernama `nama` di `C:\zz`; `true` bila kelompok 1 dan dicentang di awal.
fn dicentang(nama: &str, kw: &str) -> bool {
    let t = Tree::from_nodes(PathBuf::from("C:\\zz"), vec![node("C:\\zz", None, true, 0), node(nama, Some(0), false, 1)], vec![]);
    let hits = search_names(&[&t], kw, &opts());
    assert_eq!(hits.len(), 1, "{nama} / {kw}");
    assert_eq!(hits[0].group, MatchGroup::Nama, "{nama} / {kw}");
    hits[0].relevant
}

#[test]
fn r22_hanya_kata_kunci_di_awal_kata_yang_dicentang() {
    for (nama, kw) in [
        ("zeta_notulen.docx", "zeta"),
        ("rapat ZETA.docx", "zeta"),
        ("ProyekZeta.txt", "zeta"),
        ("HTMLZeta.txt", "zeta"),
        ("2024zeta.txt", "zeta"),
        ("laporan2024.xlsx", "2024"),
        ("rapat Zéta.txt", "zeta"),
        ("normalizeTailwind zeta.js", "zeta"), // kemunculan kedua di awal kata
        ("notulen rapat zeta.txt", "rapat zeta"),
        ("会議資料.pdf", "資料"),
        ("laporan.pdf", ".pdf"),
        ("laporan.pdf", "laporan.pdf"),
    ] {
        assert!(dicentang(nama, kw), "{nama} / {kw}");
    }
    for (nama, kw) in [
        ("normalizeTailwindDirectives.js", "zeta"),
        ("rapatzeta.docx", "zeta"),
        ("laporan2024.xlsx", "24"),
        ("anggaran.xlsx", "garan.xlsx"),
    ] {
        assert!(!dicentang(nama, kw), "{nama} / {kw}");
    }
}

#[test]
fn r22_isi_folder_program_tidak_dicentang_dan_tampil_sesudah_yang_dicentang() {
    let mut nodes = vec![node("C:\\zz\\node_modules", None, true, 0)]; // akar pilihan pengguna tidak dinilai
    let program = [
        "node_modules", "Node_Modules", "bower_components", "site-packages", "dist-packages", "__pycache__", "venv", ".git", ".venv",
        "AppData", "ProgramData", "Program Files", "Program Files (x86)", "$Recycle.Bin",
    ];
    for p in program {
        let induk = nodes.len() as u32;
        nodes.push(node(p, Some(0), true, 0));
        nodes.push(node("paket", Some(induk), true, 0));
        nodes.push(node("zeta.js", Some(induk + 1), false, 1));
    }
    let biasa = nodes.len() as u32;
    nodes.push(node("ventilasi", Some(0), true, 0));
    nodes.push(node("zeta.txt", Some(biasa), false, 1));
    nodes.push(node("zeta .venv.txt", Some(0), false, 1)); // file, bukan folder program
    let t = Tree::from_nodes(PathBuf::from("C:\\zz\\node_modules"), nodes, vec![]);
    let hits = search_names(&[&t], "zeta", &opts());
    assert_eq!(hits.len(), program.len() + 2);
    assert!(hits.iter().all(|h| h.group == MatchGroup::Nama));
    assert_eq!(nama_hit(&hits[..2]), ["zeta.txt", "zeta .venv.txt"]);
    assert!(hits[..2].iter().all(|h| h.relevant));
    assert!(hits[2..].iter().all(|h| !h.relevant), "{:?}", hits[2..].iter().filter(|h| h.relevant).collect::<Vec<_>>());
    // Folder programnya sendiri juga tidak dicentang.
    let hits = search_names(&[&t], "node", &opts());
    assert!(!hits.is_empty() && hits.iter().all(|h| !h.relevant));
}

#[test]
fn r19_filter_jenis_file_folder() {
    let t = pohon_zeta();
    let f = search_names(&[&t], "zeta", &SearchOpts { kind: KindFilter::File, ..opts() });
    assert!(f.iter().all(|h| !h.is_dir) && f.len() == 4);
    let d = search_names(&[&t], "zeta", &SearchOpts { kind: KindFilter::Folder, ..opts() });
    assert_eq!(nama_hit(&d), vec!["zeta-dashboard"]);
}

#[test]
fn r19_filter_drive() {
    let a = pohon_zeta();
    let nodes = vec![node("D:\\data", None, true, 0), node("zeta-d.txt", Some(0), false, 5)];
    let b = Tree::from_nodes(PathBuf::from("D:\\data"), nodes, vec![]);
    let semua = search_names(&[&a, &b], "zeta", &opts());
    assert!(semua.iter().any(|h| h.path.starts_with("D:\\data")));
    let hanya_d = search_names(&[&a, &b], "zeta", &SearchOpts { drives: Some(vec![PathBuf::from("D:\\")]), ..opts() });
    assert_eq!(nama_hit(&hanya_d), vec!["zeta-d.txt"]);
    let kosong = search_names(&[&a, &b], "zeta", &SearchOpts { drives: Some(vec![]), ..opts() });
    assert!(kosong.is_empty());
}

#[test]
fn r19_lewati_node_terhapus_dan_tautan() {
    let mut nodes = vec![node("C:\\zz", None, true, 0), node("zeta-a.txt", Some(0), false, 1), node("zeta-b.txt", Some(0), false, 2)];
    nodes.push({
        let mut n = node("zeta-tautan", Some(0), true, 0);
        n.link = true;
        n
    });
    let mut t = Tree::from_nodes(PathBuf::from("C:\\zz"), nodes, vec![]);
    t.apply_removed(&[NodeId(1)]);
    let hits = search_names(&[&t], "zeta", &opts());
    assert_eq!(nama_hit(&hits), vec!["zeta-b.txt"]);
}

#[test]
fn r19_akar_tidak_pernah_jadi_hit() {
    let nodes = vec![node("zeta", None, true, 0)];
    let t = Tree::from_nodes(PathBuf::from("C:\\zeta"), nodes, vec![]);
    assert!(search_names(&[&t], "zeta", &opts()).is_empty());
}

#[test]
fn r19_nama_unicode_dan_emoji_tidak_panik() {
    let nodes = vec![
        node("C:\\zz", None, true, 0),
        node("ＺＥＴＡ 📁 café.txt", Some(0), false, 1),
        node("日本語_zeta.md", Some(0), false, 1),
        node("e\u{301}zeta.txt", Some(0), false, 1), // 'e' + aksen gabung
    ];
    let t = Tree::from_nodes(PathBuf::from("C:\\zz"), nodes, vec![]);
    let hits = search_names(&[&t], "zeta", &opts());
    let n = nama_hit(&hits);
    assert!(n.contains(&"日本語_zeta.md".to_string()) && n.contains(&"e\u{301}zeta.txt".to_string()), "{n:?}");
}

#[test]
fn r20_camelcase_dipecah_jadi_token() {
    assert_eq!(tokenize("HTMLParser"), vec!["html", "parser"]);
    assert_eq!(tokenize("myDashbord2Go.v1"), vec!["my", "dashbord2", "go", "v1"]);
    assert_eq!(tokenize("ze-ta_rekap"), vec!["ze", "ta", "rekap"]);
    assert_eq!(tokenize("ÉcoleZéta"), vec!["ecole", "zeta"]);
    // Tanpa pemecahan camelCase "mydashbord" (10) terlalu jauh dari "dashboard".
    let (g, s) = name_score("myDashbord.txt", "dashboard").unwrap();
    assert_eq!(g, MatchGroup::Mirip);
    assert!((0.85..1.0).contains(&s), "skor = {s}");
    let (g, s) = name_score("reportMyDashbord.txt", "dashboard").unwrap();
    assert_eq!(g, MatchGroup::Mirip);
    assert!(s >= 0.85);
    // Tanpa batas camelCase satu token panjang (16) terlalu jauh dari kata kunci (9).
    assert_eq!(name_score("reportmydashbord.txt", "dashboard"), None);
}

#[test]
fn r20_skor_adalah_maks_a_dan_b() {
    // (a) cocok ("ze-ta" -> zeta, 0,95) tetapi token "zetta" lebih mirip (~0,96): (b) menang.
    let (g, s) = name_score("ze-ta zetta.txt", "zeta").unwrap();
    assert_eq!(g, MatchGroup::Mirip);
    assert!(s > 0.95 && s < 1.0, "skor = {s}");
    // (a) menang bila (b) lebih rendah.
    assert_eq!(name_score("ze-ta_rekap.xlsx", "zeta"), Some((MatchGroup::Mirip, 0.95)));
}

#[test]
fn r19_unicode_tidak_terlalu_dilipat() {
    use MatchGroup::*;
    // Hangul: NFD memecah suku kata; NFC menyusunnya kembali.
    assert_eq!(name_score("학교.txt", "하"), None);
    assert_eq!(name_score("학교.txt", "학"), Some((Nama, 1.0)));
    // Kana: dakuten tidak dibuang.
    assert_eq!(name_score("か.txt", "が"), None);
    assert_eq!(name_score("が.txt", "か"), None);
    assert_eq!(name_score("が.txt", "が"), Some((Nama, 1.0)));
    // Aksen Latin tetap dilipat; juga Sirilik dan Yunani.
    assert_eq!(name_score("Zéta.txt", "zeta"), Some((Nama, 1.0)));
    assert_eq!(normalize("Й"), "и");
    assert_eq!(normalize("Άλφα"), "αλφα");
    // CJK cocok dengan dirinya sendiri.
    assert_eq!(name_score("日本語メモ.txt", "日本語"), Some((Nama, 1.0)));
}

#[test]
fn r19_huruf_lebar_penuh_dan_turki() {
    use MatchGroup::*;
    // Tanpa NFKD: huruf lebar penuh tidak sama dengan ASCII (didokumentasikan).
    assert_eq!(name_score("ＺＥＴＡ.txt", "zeta"), None);
    assert_eq!(name_score("ＺＥＴＡ.txt", "ＺＥＴＡ"), Some((Nama, 1.0)));
    // "İ" menjadi "i"; "ı" (tanpa titik) tetap berbeda dari "i".
    assert_eq!(name_score("İstanbul.txt", "istanbul"), Some((Nama, 1.0)));
    assert_eq!(name_score("ısı.txt", "isi"), None);
    assert_eq!(name_score("ısı.txt", "ısı"), Some((Nama, 1.0)));
}

#[test]
fn r19_kata_kunci_bertitik_cocok_dengan_nama_lengkap() {
    use MatchGroup::*;
    assert_eq!(name_score("notulen.docx", "notulen.docx"), Some((Nama, 1.0)));
    assert_eq!(name_score("Laporan.PDF", ".pdf"), Some((Nama, 1.0)));
    assert_eq!(name_score("laporan.pdf", "n.pdf"), Some((Nama, 1.0)));
    // Tanpa titik, ekstensi tetap tidak dinilai.
    assert_eq!(name_score("laporan.pdf", "pdf"), None);
    assert_eq!(name_score("laporan.pdf", ".docx"), None);
    // Lewat search_names.
    let t = pohon_zeta();
    let hits = search_names(&[&t], "laporan.pdf", &opts());
    assert_eq!(nama_hit(&hits), vec!["laporan.pdf"]);
}

#[test]
fn r19_filter_drive_tanpa_beda_huruf() {
    let t = pohon_zeta(); // C:\zz
    let o = |d: &str| SearchOpts { drives: Some(vec![PathBuf::from(d)]), ..opts() };
    assert_eq!(search_names(&[&t], "zeta", &o("c:\\")).len(), 5);
    assert_eq!(search_names(&[&t], "zeta", &o("C:\\ZZ")).len(), 5);
    assert!(search_names(&[&t], "zeta", &o("D:\\")).is_empty());
    assert!(search_names(&[&t], "zeta", &o("C:\\zzz")).is_empty());
}

#[test]
#[ignore = "P-4: jalankan di release: cargo test --release -p lega-core --test search -- --ignored p4"]
fn p4_cari_sejuta_nama_di_bawah_1_detik() {
    const N: usize = 1_000_000;
    let mut nodes = Vec::with_capacity(N + 1);
    nodes.push(node("C:\\sintetis", None, true, 0));
    let kata = ["laporan", "notulen", "rekap", "foto", "draft", "final", "arsip", "unduhan", "catatan", "proyek"];
    let ekst = ["pdf", "docx", "xlsx", "jpg", "txt", "zip"];
    for i in 0..N {
        let parent = (i / 50) as u32; // pohon dangkal: folder tiap 50 anak (id < i, jadi sah)
        let nama = format!(
            "{}_{}-{}_{:06}.{}",
            kata[i % kata.len()],
            kata[(i / 7) % kata.len()],
            kata[(i / 13) % kata.len()],
            i,
            ekst[i % ekst.len()]
        );
        // ~5% nama beraksen/CJK; tepat 5.000 ZETA polos + 5.000 "Zéta" beraksen (10.000 hit).
        let nama = match i % 200 {
            7 => format!("ZETA_{nama}"),
            43 => format!("Zéta_{nama}"),
            m if m % 20 == 3 => format!("{}_{nama}", if i % 40 == 3 { "Résumé" } else { "日本語メモ" }),
            _ => nama,
        };
        let is_dir = i % 50 == 0 && i > 0;
        nodes.push(node(&nama, Some(parent), is_dir, 1));
    }
    let t = Tree::from_nodes(PathBuf::from("C:\\sintetis"), nodes, vec![]);
    let o = opts();
    let mulai = Instant::now();
    let hits = search_names(&[&t], "zeta", &o);
    let dt = mulai.elapsed();
    eprintln!("P-4: {} nama, {} hit, {:?}", t.nodes.len(), hits.len(), dt);
    assert_eq!(hits.len(), 10_000);
    assert!(dt.as_secs_f64() <= 1.0, "terlalu lambat: {dt:?}");
}

/// Pohon acak dua drive: nama pendek yang sering jadi awalan nama lain, supaya urutan path diuji di kasus sulitnya.
fn pohon_acak(akar: &str, benih: u64) -> Tree {
    let nama = ["zeta", "zeta a", "zeta-b", "Zeta", "a", "a zeta", "b", "zetta", "ze-ta", "data"];
    let mut x = benih;
    let mut acak = move |n: usize| {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (x >> 33) as usize % n
    };
    let mut nodes = vec![node(akar, None, true, 0)];
    let mut folder = vec![0u32];
    for i in 0..600u32 {
        let induk = folder[acak(folder.len())];
        let is_dir = acak(4) == 0;
        let n = format!("{}{}", nama[acak(nama.len())], i % 3);
        // Dua nama sama persis dalam satu folder tidak mungkin ada di disk.
        if nodes.iter().any(|x| x.parent == Some(NodeId(induk)) && *x.name == *n) {
            continue;
        }
        nodes.push(node(&n, Some(induk), is_dir, 1));
        if is_dir {
            folder.push(nodes.len() as u32 - 1);
        }
    }
    Tree::from_nodes(PathBuf::from(akar), nodes, Vec::new())
}

#[test]
fn r19_r20_urutan_dan_halaman_sama_dengan_mengurutkan_path_utuh() {
    let (c, d) = (pohon_acak("D:\\", 7), pohon_acak("C:\\", 11));
    let pohon = [&c, &d];
    let o = opts();
    let penuh = search_names(&pohon, "zeta", &o);
    assert!(penuh.len() > 200, "{}", penuh.len());
    let mut acuan = penuh.clone();
    acuan.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| b.score.total_cmp(&a.score)).then_with(|| a.path.cmp(&b.path)));
    assert_eq!(penuh, acuan);

    let h = cari(&pohon, "zeta", &o, &AtomicBool::new(false)).unwrap();
    assert_eq!(h.len(), penuh.len());
    assert_eq!(h.per_kelompok, [penuh.iter().filter(|x| x.group == MatchGroup::Nama).count(), penuh.iter().filter(|x| x.group == MatchGroup::Mirip).count()]);
    let halaman: Vec<Hit> = (0..h.len()).step_by(37).flat_map(|i| h.halaman(&pohon, i, 37)).collect();
    assert_eq!(halaman, penuh);
    assert!(h.halaman(&pohon, h.len(), 10).is_empty());
}

#[test]
fn r19_pencarian_yang_dibatalkan_tidak_menghasilkan_apa_pun() {
    let t = pohon_acak("C:\\", 3);
    assert!(cari(&[&t], "zeta", &opts(), &AtomicBool::new(true)).is_none());
}
