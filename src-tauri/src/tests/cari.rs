//! Pencarian kata kunci dan pencarian isi arsip (R-19 sampai R-22, AC-11, AC-12, R-U7).

use std::sync::Arc;

use super::palsu::*;
use crate::commands as c;
use crate::dto::{KindDto, SearchOptsDto};

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn opsi() -> SearchOptsDto {
    SearchOptsDto { fuzzy: true, archives: false, drives: None, kind: KindDto::Semua }
}

#[test]
fn ac11_r19_r20_pencarian_membagi_kelompok_dan_menghitung_per_kelompok() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis(
        "Q:\\data",
        &[("ZETA_notulen.docx", 10), ("Zéta.txt", 10), ("zeta-dashboard/index.html", 5), ("ze-ta_rekap.xlsx", 10), ("zetta.pdf", 10), ("lain.txt", 1)],
    ));
    let r = c::search(&env.st, "zeta", opsi(), None, None).unwrap();
    let nama: Vec<&str> = r.hits.iter().filter(|h| h.group == "nama").map(|h| h.path.rsplit('\\').next().unwrap()).collect();
    assert!(nama.contains(&"ZETA_notulen.docx") && nama.contains(&"Zéta.txt") && nama.contains(&"zeta-dashboard"), "{nama:?}");
    let mirip: Vec<&str> = r.hits.iter().filter(|h| h.group == "mirip").map(|h| h.path.rsplit('\\').next().unwrap()).collect();
    assert!(mirip.contains(&"ze-ta_rekap.xlsx"), "{mirip:?}");
    assert_eq!(r.per_kelompok.nama, nama.len());
    assert_eq!(r.per_kelompok.mirip, mirip.len());
    assert_eq!(r.total, r.hits.len());
    assert!(r.hits.iter().filter(|h| h.group == "nama").all(|h| h.relevant), "R-22: kelompok 1 dicentang");
    assert!(r.hits.iter().filter(|h| h.group == "mirip").all(|h| !h.relevant));
    // Akar tempat hit berada ikut dikirim (NodeId hanya unik per pohon).
    assert!(r.hits.iter().all(|h| h.root == "Q:\\data"));
}

#[test]
fn ru7_hasil_cari_dibatasi_dengan_total_dan_bisa_dihalaman() {
    let env = Lingkungan::baru();
    let nama: Vec<String> = (0..700).map(|i| format!("zeta{i:04}.txt")).collect();
    let daftar: Vec<(&str, u64)> = nama.iter().map(|n| (n.as_str(), 1u64)).collect();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &daftar));
    let o = || SearchOptsDto { fuzzy: false, ..opsi() };
    let r = c::search(&env.st, "zeta", o(), None, None).unwrap();
    assert_eq!(r.total, 700);
    assert_eq!(r.hits.len(), 500);
    let sisa = c::search(&env.st, "zeta", o(), Some(500), Some(500)).unwrap();
    assert_eq!(sisa.hits.len(), 200);
    assert_eq!(sisa.total, 700);
    assert_eq!(sisa.offset, 500);
    assert_eq!(c::search(&env.st, "zeta", o(), None, Some(1_000_000)).unwrap().hits.len(), 700);
}

#[test]
fn hasil_cari_punya_id_naik_agar_hasil_lama_bisa_dibedakan() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("zeta.txt", 1)]));
    let a = c::search(&env.st, "zeta", opsi(), None, None).unwrap();
    let b = c::search(&env.st, "zet", opsi(), None, None).unwrap();
    assert!(b.id > a.id);
}

#[test]
fn pencarian_memakai_pohon_terluar_saja_tanpa_hasil_ganda() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\", &[("foo/zeta.txt", 1)]));
    env.st.pasang_pohon(pohon_sintetis("Q:\\foo", &[("zeta.txt", 1)]));
    let r = c::search(&env.st, "zeta", opsi(), None, None).unwrap();
    assert_eq!(r.total, 1);
}

#[test]
fn pencarian_membatasi_per_drive_dan_jenis() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\a", &[("zeta.txt", 1), ("zeta-folder/x.txt", 1)]));
    env.st.pasang_pohon(pohon_sintetis("R:\\b", &[("zeta.txt", 1)]));
    let hanya_r = SearchOptsDto { drives: Some(vec!["R:\\".into()]), ..opsi() };
    assert_eq!(c::search(&env.st, "zeta", hanya_r, None, None).unwrap().total, 1);
    let folder = SearchOptsDto { kind: KindDto::Folder, ..opsi() };
    let r = c::search(&env.st, "zeta", folder, None, None).unwrap();
    assert!(r.hits.iter().all(|h| h.is_dir));
    assert_eq!(c::search(&env.st, "   ", opsi(), None, None).unwrap().total, 0);
}

fn siapkan_arsip(env: &Lingkungan) {
    env.file_isi("arsip/proyek.tar", &tar_sederhana(&[("x/zeta/a.json", b"{}"), ("x/lain.txt", b"hai")]));
    env.file_isi("arsip/tanpa.tar", &tar_sederhana(&[("x/lain.txt", b"hai")]));
    env.pindai_tmp();
}

#[test]
fn ac12_r21_pencarian_arsip_mengalir_membawa_id_dan_selesai_dengan_done() {
    let env = Lingkungan::baru();
    siapkan_arsip(&env);
    let o = SearchOptsDto { archives: true, fuzzy: false, ..opsi() };
    let id = c::start_archive_search(&env.st, "zeta", o).unwrap().id;
    let d = env.em.tunggu("archive://done");
    assert_eq!(d["id"], id);
    assert_eq!(d["ok"], true);
    assert_eq!(d["total"], 1);
    let hit = env.em.ambil("archive://hit");
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0]["id"], id);
    let hits = hit[0]["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["group"], "arsip");
    assert_eq!(hits[0]["archive_hits"], 1);
    assert_eq!(hits[0]["relevant"], false);
    assert!(hits[0]["path"].as_str().unwrap().ends_with("proyek.tar"));
    assert!(!env.em.ambil("archive://progress").is_empty());
}

#[test]
fn pencarian_arsip_dibatalkan_pengguna_tetap_mengirim_hit_yang_sudah_ketemu_ditandai_tidak_lengkap() {
    let env = Lingkungan::baru();
    siapkan_arsip(&env);
    let st = env.st.clone();
    env.em.pada("archive://progress", move |_| {
        c::cancel_archive_search(&st);
    });
    let o = SearchOptsDto { archives: true, fuzzy: false, ..opsi() };
    let id = c::start_archive_search(&env.st, "zeta", o).unwrap().id;
    let d = env.em.tunggu("archive://done");
    assert_eq!(d["id"], id);
    assert_eq!(d["ok"], false);
    assert_eq!(d["dibatalkan"], true);
    assert_eq!(d["tidak_lengkap"], true);
    assert_eq!(d["total"], 1);
    let hit = env.em.ambil("archive://hit");
    assert_eq!(hit.len(), 1, "hit yang sudah ketemu sebelum dibatalkan tidak dibuang");
    assert_eq!(hit[0]["id"], id);
    assert!(!c::cancel_archive_search(&env.st), "tidak ada pencarian yang berjalan");
}

#[test]
fn pencarian_arsip_baru_membatalkan_yang_lama_dan_hasil_lama_bisa_dibedakan_dari_id() {
    let env = Lingkungan::baru();
    siapkan_arsip(&env);
    let g = Gerbang::baru();
    let g2 = g.clone();
    let pertama = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let p2 = pertama.clone();
    env.em.pada("archive://progress", move |v| {
        // Hanya pencarian pertama yang ditahan.
        if v["id"].as_u64() == Some(p2.load(std::sync::atomic::Ordering::SeqCst)) {
            g2.tahan();
        }
    });
    let o = || SearchOptsDto { archives: true, fuzzy: false, ..opsi() };
    let id1 = c::start_archive_search(&env.st, "zeta", o()).unwrap().id;
    pertama.store(id1, std::sync::atomic::Ordering::SeqCst);
    g.tunggu_sampai();
    let id2 = c::start_archive_search(&env.st, "zeta", o()).unwrap().id;
    assert!(id2 > id1);
    g.buka();
    let selesai = env.em.tunggu_n("archive://done", 2);
    let d1 = selesai.iter().find(|d| d["id"] == id1).unwrap();
    let d2 = selesai.iter().find(|d| d["id"] == id2).unwrap();
    assert_eq!(d1["dibatalkan"], true, "pencarian lama dibatalkan oleh yang baru");
    assert_eq!(d1["total"], 0, "yang digantikan tidak membawa hasil");
    assert_eq!(d2["ok"], true);
    let hit = env.em.ambil("archive://hit");
    assert!(hit.iter().all(|h| h["id"] == id2), "tidak ada hasil dari pencarian lama");
    assert!(!hit.is_empty());
    let _ = s(env.tmp.path());
}

#[test]
fn pencarian_arsip_tanpa_opsi_arsip_atau_tanpa_pindaian_ditolak_jelas() {
    let env = Lingkungan::baru();
    assert_eq!(c::start_archive_search(&env.st, "zeta", SearchOptsDto { archives: true, ..opsi() }).unwrap_err().kode, "tidak_ada_pindaian");
    siapkan_arsip(&env);
    assert_eq!(c::start_archive_search(&env.st, "zeta", opsi()).unwrap_err().kode, "opsi_arsip_mati");
}

#[test]
fn r12_hasil_cari_menandai_item_terlindungi() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\", &[("System Volume Information/zeta.txt", 1), ("data/zeta.txt", 1)]));
    let r = c::search(&env.st, "zeta", opsi(), None, None).unwrap();
    assert_eq!(r.hits.len(), 2);
    for h in &r.hits {
        assert_eq!(h.protected, h.path.contains("System Volume Information"), "{}", h.path);
    }
}

#[test]
fn r19_ru7_halaman_dilayani_dari_satu_pencarian_sampai_pohon_berubah() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("zeta1.txt", 1), ("zeta2.txt", 1), ("zeta3.txt", 1)]));
    let satu = |o: usize| c::search(&env.st, "zeta", opsi(), Some(o), Some(1)).unwrap();
    let (a, b) = (satu(0), satu(1));
    assert_eq!((a.hasil, env.st.cari.dihitung()), (b.hasil, 1));
    // Kata kunci atau opsi lain dihitung sendiri; cache dibatasi.
    for kw in ["zet", "ze", "z"] {
        c::search(&env.st, kw, opsi(), None, None).unwrap();
    }
    assert_eq!(env.st.cari.jumlah(), 2);
    let sebelum = env.st.cari.dihitung();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("zeta9.txt", 1)]));
    assert_eq!(env.st.cari.jumlah(), 0, "hasil lama dilepas bersama pohonnya");
    let r = satu(0);
    assert!(r.hasil != a.hasil && r.total == 1 && r.hits[0].path.ends_with("zeta9.txt"), "{:?}", r.hits);
    assert_eq!(env.st.cari.dihitung(), sebelum + 1);
}

#[test]
fn ru5_hasil_cari_menandai_folder_yang_tidak_terbaca() {
    use lega_core::tree::WAKTU_TIDAK_DIKETAHUI;
    use lega_core::{Category, Node, NodeId, Tree};
    let n = |nama: &str, induk: Option<u32>, is_dir: bool, unreadable: bool| Node {
        name: nama.into(), parent: induk.map(NodeId), is_dir, size: 0, files: 0,
        mtime: WAKTU_TIDAK_DIKETAHUI, created: WAKTU_TIDAK_DIKETAHUI, category: Category::Lainnya, link: false, unreadable,
    };
    let env = Lingkungan::baru();
    let nodes = vec![n("Q:\\", None, true, false), n("zeta induk", Some(0), true, false), n("zeta tertutup", Some(1), true, true), n("zeta biasa", Some(0), true, false)];
    env.st.pasang_pohon(Tree::from_nodes("Q:\\".into(), nodes, Vec::new()));
    let r = c::search(&env.st, "zeta", opsi(), None, None).unwrap();
    let tanda = |akhir: &str| r.hits.iter().find(|h| h.path.ends_with(akhir)).map(|h| (h.unreadable, h.tidak_lengkap)).unwrap();
    assert_eq!(tanda("zeta tertutup"), (true, true));
    assert_eq!(tanda("zeta induk"), (false, true));
    assert_eq!(tanda("zeta biasa"), (false, false));
}

/// Waktu satu halaman lewat perintah (termasuk penanda terlindungi per hit). Diabaikan pada run biasa:
/// `cargo test -p lega --release r19_ru7_ukur -- --ignored --nocapture`
#[test]
#[ignore = "ukuran, bukan pemeriksaan"]
fn r19_ru7_ukur_halaman_perintah_cari_sejuta_node() {
    use lega_core::tree::WAKTU_TIDAK_DIKETAHUI;
    use lega_core::{Category, Node, NodeId, Tree};
    let n = |nama: String, induk: Option<u32>, is_dir: bool| Node {
        name: nama.into(), parent: induk.map(NodeId), is_dir, size: 10, files: 1,
        mtime: WAKTU_TIDAK_DIKETAHUI, created: WAKTU_TIDAK_DIKETAHUI, category: Category::Lainnya, link: false, unreadable: false,
    };
    let mut v = vec![n("Q:\\".into(), None, true)];
    v.extend((0..10_000).map(|i| n(format!("laporan {i:05}"), Some(0), true)));
    v.extend((0..990_000u32).map(|i| n(format!("catatan_Rapat-{i:07}.docx"), Some(1 + i / 99), false)));
    let env = Lingkungan::baru();
    env.st.pasang_pohon(Tree::from_nodes("Q:\\".into(), v, Vec::new()));
    for kw in ["a", "laporan"] {
        for offset in [0, 2000, 18_000] {
            let mulai = std::time::Instant::now();
            let r = c::search(&env.st, kw, opsi(), Some(offset), Some(2000)).unwrap();
            println!("{kw:<8} total {:>7}, halaman di {offset:>5}: {:>4} hit, {} ms", r.total, r.hits.len(), mulai.elapsed().as_millis());
        }
    }
}
