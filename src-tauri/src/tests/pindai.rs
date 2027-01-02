//! Pindai (R-2, R-5, R-6): hasil diganti hanya bila berhasil, satu pindaian sekali jalan, banyak root bersamaan.

use lega_core::Unreadable;

use super::palsu::*;
use crate::commands as c;

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn bytes_root(env: &Lingkungan, root: &str) -> Option<u64> {
    c::list_scans(&env.st).into_iter().find(|x| x.root == root).map(|x| x.bytes)
}

#[test]
fn r6_pindai_ulang_mengganti_hasil_lama_bukan_menambah() {
    let env = Lingkungan::baru();
    env.file("a.bin", 10);
    let akar = s(env.tmp.path());
    let id1 = c::start_scan(&env.st, &akar).unwrap().id;
    let d1 = env.em.tunggu("scan://done");
    assert_eq!(d1["id"], id1);
    assert_eq!(d1["ok"], true);
    assert_eq!(bytes_root(&env, &akar), Some(10));

    env.file("b.bin", 5);
    let id2 = c::start_scan(&env.st, &akar).unwrap().id;
    assert_ne!(id1, id2);
    let semua = env.em.tunggu_n("scan://done", 2);
    assert_eq!(semua[1]["id"], id2);
    let daftar = c::list_scans(&env.st);
    assert_eq!(daftar.len(), 1, "root yang sama menggantikan, tidak menambah");
    assert_eq!(daftar[0].bytes, 15);
}

#[test]
fn r6_hasil_beberapa_root_disimpan_bersamaan() {
    let env = Lingkungan::baru();
    let kedua = tempfile::tempdir().unwrap();
    env.file("a.bin", 10);
    std::fs::write(kedua.path().join("b.bin"), vec![0u8; 7]).unwrap();
    let (r1, r2) = (s(env.tmp.path()), s(kedua.path()));
    c::start_scan(&env.st, &r1).unwrap();
    env.em.tunggu_n("scan://done", 1);
    c::start_scan(&env.st, &r2).unwrap();
    env.em.tunggu_n("scan://done", 2);
    let daftar = c::list_scans(&env.st);
    assert_eq!(daftar.len(), 2);
    assert_eq!(bytes_root(&env, &r1), Some(10));
    assert_eq!(bytes_root(&env, &r2), Some(7));
    assert!(daftar.iter().all(|x| x.terluar));
}

#[test]
fn r6_ac3_pindai_dibatalkan_mempertahankan_hasil_lama_dan_membebaskan_slot() {
    let env = Lingkungan::baru();
    env.file("a.bin", 10);
    let akar = s(env.tmp.path());
    c::start_scan(&env.st, &akar).unwrap();
    env.em.tunggu_n("scan://done", 1);
    assert_eq!(bytes_root(&env, &akar), Some(10));

    env.file("b.bin", 90);
    // Batalkan dari dalam progres pertama: pindaian kedua pasti berhenti dengan Cancelled.
    let st = env.st.clone();
    env.em.pada("scan://progress", move |_| {
        c::cancel_scan(&st);
    });
    let id2 = c::start_scan(&env.st, &akar).unwrap().id;
    let semua = env.em.tunggu_n("scan://done", 2);
    assert_eq!(semua[1]["id"], id2);
    assert_eq!(semua[1]["ok"], false);
    assert_eq!(semua[1]["dibatalkan"], true);
    assert_eq!(bytes_root(&env, &akar), Some(10), "hasil lama tetap bila pindaian dibatalkan");

    // Slot bebas: pindaian berikutnya bisa langsung mulai dan menggantikan.
    env.em.pada("scan://progress", |_| {});
    assert!(c::start_scan(&env.st, &akar).is_ok());
}

#[test]
fn r6_pindai_gagal_mempertahankan_hasil_lama() {
    let env = Lingkungan::baru();
    let sub = env.p("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("x.bin"), vec![0u8; 33]).unwrap();
    c::start_scan(&env.st, &s(&sub)).unwrap();
    env.em.tunggu_n("scan://done", 1);
    assert_eq!(bytes_root(&env, &s(&sub)), Some(33));

    std::fs::remove_dir_all(&sub).unwrap(); // folder uji milik test ini
    c::start_scan(&env.st, &s(&sub)).unwrap();
    let d = env.em.tunggu_n("scan://done", 2).remove(1);
    assert_eq!(d["ok"], false);
    assert_eq!(d["dibatalkan"], false);
    assert!(d["pesan"].as_str().is_some_and(|p| !p.is_empty()), "pesan galat Indonesia untuk UI");
    assert_eq!(bytes_root(&env, &s(&sub)), Some(33), "hasil lama tetap bila pindaian gagal");
}

#[test]
fn hanya_satu_pindaian_berjalan_dan_yang_kedua_ditolak_dengan_jelas() {
    let env = Lingkungan::baru();
    env.file("a.bin", 10);
    let g = Gerbang::baru();
    let g2 = g.clone();
    env.em.pada("scan://progress", move |_| g2.tahan());
    let akar = s(env.tmp.path());
    c::start_scan(&env.st, &akar).unwrap();
    g.tunggu_sampai();
    let e = c::start_scan(&env.st, &akar).unwrap_err();
    assert_eq!(e.kode, "pindai_berjalan");
    assert!(!e.pesan.is_empty());
    g.buka();
    env.em.tunggu("scan://done");
    assert!(c::start_scan(&env.st, &akar).is_ok(), "slot dilepas setelah pindaian selesai");
}

#[test]
fn start_scan_menolak_path_bukan_absolut() {
    let env = Lingkungan::baru();
    for buruk in ["", "relatif\\folder", "\\\\.\\C:", "C:folder"] {
        assert_eq!(c::start_scan(&env.st, buruk).unwrap_err().kode, "path_tidak_valid", "{buruk:?}");
    }
}

#[test]
fn pindaian_yang_tumpang_tindih_dengan_operasi_berkas_ditandai_perlu_pindai_ulang() {
    let env = Lingkungan::baru();
    env.file("a.bin", 10);
    env.st.pasang_pohon(pohon_sintetis("Q:\\lain", &[("x.txt", 5), ("y.txt", 6)]));
    let g = Gerbang::baru();
    let g2 = g.clone();
    env.em.pada("scan://progress", move |_| g2.tahan());
    let akar = s(env.tmp.path());
    c::start_scan(&env.st, &akar).unwrap();
    g.tunggu_sampai();
    // Operasi berkas selesai selagi pindaian berjalan: hasil pindaian itu bisa sudah usang.
    c::delete_items(&env.st, &["Q:\\lain\\x.txt".to_string()]).unwrap();
    g.buka();
    env.em.tunggu("scan://done");
    let info = c::list_scans(&env.st).into_iter().find(|x| x.root == akar).unwrap();
    assert!(info.perlu_pindai_ulang);
}

#[test]
fn r4_ac2_daftar_tidak_bisa_dibaca_berisi_path_dan_alasan_per_folder() {
    let env = Lingkungan::baru();
    let mut pohon = pohon_sintetis("R:\\data", &[("a/x.bin", 10), ("b/y.bin", 20)]);
    pohon.unreadable = vec![
        Unreadable { path: "R:\\data\\a\\rahasia".into(), reason: "Akses ditolak".into() },
        Unreadable { path: "R:\\data\\b\\kunci".into(), reason: "Sedang dipakai".into() },
    ];
    env.st.pasang_pohon(pohon);

    let semua = c::unreadable_list(&env.st, "R:\\data", None, None).unwrap();
    assert_eq!(semua.total, 2);
    assert_eq!((semua.items[0].path.as_str(), semua.items[0].reason.as_str()), ("R:\\data\\a\\rahasia", "Akses ditolak"));

    // Dibatasi ke folder yang sedang dibuka, sama dengan hitungan di kepala Peta Disk.
    let view = lihat(&env.st, "R:\\data", None, "name", false).unwrap();
    let b = view.items.iter().find(|i| i.name == "b").unwrap().id.unwrap();
    let hanya_b = c::unreadable_list(&env.st, "R:\\data", Some(b), Some(view.versi)).unwrap();
    assert_eq!(hanya_b.total, 1);
    assert_eq!(hanya_b.items[0].reason, "Sedang dipakai");

    // Daftar panjang dipotong, jumlahnya tetap jujur.
    let mut banyak = pohon_sintetis("R:\\banyak", &[("x.bin", 1)]);
    banyak.unreadable = (0..1500).map(|i| Unreadable { path: format!("R:\\banyak\\{i}").into(), reason: "Akses ditolak".into() }).collect();
    env.st.pasang_pohon(banyak);
    let l = c::unreadable_list(&env.st, "R:\\banyak", None, None).unwrap();
    assert_eq!((l.total, l.items.len()), (1500, 1000));
}

#[test]
fn r6_id_folder_dari_pohon_yang_sudah_diganti_ditolak() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("R:\\data", &[("a/x.bin", 10)]));
    env.st.pasang_pohon(pohon_sintetis("R:\\data\\a", &[("dalam/x.bin", 10)]));
    let lama = lihat(&env.st, "R:\\data", None, "size", true).unwrap();
    let a = lama.items[0].id.unwrap();
    let minta = |versi| c::view_children(&env.st, "R:\\data", Some(a), versi, "size", true, 0, None, None);
    assert!(minta(Some(lama.versi)).is_ok());
    assert_eq!(minta(None).unwrap_err().kode, "pohon_berganti", "id tanpa versi tidak diterima");
    // Pindaian bersarang yang diganti tidak membatalkan id pohon luar.
    env.st.pasang_pohon(pohon_sintetis("R:\\data\\a", &[("lain/x.bin", 10)]));
    assert!(minta(Some(lama.versi)).is_ok());
    // Pohon yang sama diganti: id lama menunjuk folder lain, jadi ditolak.
    env.st.pasang_pohon(pohon_sintetis("R:\\data", &[("z/x.bin", 10)]));
    assert_eq!(minta(Some(lama.versi)).unwrap_err().kode, "pohon_berganti");
    assert_eq!(c::unreadable_list(&env.st, "R:\\data", Some(a), Some(lama.versi)).unwrap_err().kode, "pohon_berganti");
    assert_ne!(lihat(&env.st, "R:\\data", None, "size", true).unwrap().versi, lama.versi);
}

#[test]
fn r4_r2_folder_tidak_terbaca_dan_tautan_tetap_terlihat_dengan_penandanya() {
    let env = Lingkungan::baru();
    let mut t = pohon_sintetis("R:\\data", &[("besar/x.bin", 10_000), ("sebagian/y.bin", 4), ("terkunci/z", 0), ("tautan", 0)]);
    let cari = |t: &lega_core::Tree, n: &str| t.nodes.iter().position(|x| &*x.name == n).unwrap();
    let (s, k, z, l) = (cari(&t, "sebagian"), cari(&t, "terkunci"), cari(&t, "z"), cari(&t, "tautan"));
    let mut nodes = t.nodes.clone();
    nodes[s].unreadable = true;
    nodes[k].unreadable = true;
    nodes[l].link = true;
    nodes[l].is_dir = true;
    nodes[z].parent = Some(lega_core::NodeId(l as u32));
    t = lega_core::Tree::from_nodes("R:\\data".into(), nodes, vec![Unreadable { path: "R:\\data\\terkunci".into(), reason: "Akses ditolak".into() }]);
    env.st.pasang_pohon(t);
    let v = lihat(&env.st, "R:\\data", None, "size", true).unwrap();
    let item = |n: &str| v.items.iter().find(|i| i.name == n).unwrap_or_else(|| panic!("{n} tidak ada di tabel"));
    let terkunci = item("terkunci");
    assert_eq!((terkunci.unreadable, terkunci.tidak_lengkap, terkunci.alasan.as_deref()), (true, false, Some("Akses ditolak")));
    let sebagian = item("sebagian");
    assert_eq!((sebagian.unreadable, sebagian.tidak_lengkap), (false, true));
    assert!(item("tautan").link);
    // Petak gabungan memuat folder yang tak lengkap: ditandai, dan jumlahnya hanya untuk peta.
    let lain = v.peta.iter().find(|i| i.id.is_none()).unwrap();
    assert_eq!((lain.other_count, lain.tidak_lengkap), (3, true));
    // Tautan tidak pernah bisa dibuka.
    let id = item("tautan").id;
    assert_eq!(lihat(&env.st, "R:\\data", id, "size", true).unwrap_err().kode, "node_tidak_ada");
}

#[test]
fn ru7_urutan_folder_dihitung_sekali_per_versi_folder_dan_kolom() {
    let env = Lingkungan::baru();
    let nama: Vec<String> = (0..500).map(|i| format!("f{i:03}")).collect();
    let daftar: Vec<(&str, u64)> = nama.iter().map(|n| (n.as_str(), 5u64)).collect();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &daftar));
    let hal = |sort: &str, offset| c::view_children(&env.st, "Q:\\data", None, None, sort, false, offset, None, None).unwrap();
    hal("name", 0);
    hal("name", 200);
    hal("name", 400);
    assert_eq!(env.st.urutan.dihitung(), 1, "halaman berikutnya tidak mengurutkan ulang");
    for s in ["size", "files", "mtime", "name"] {
        hal(s, 0);
    }
    assert_eq!(env.st.urutan.dihitung(), 4);
    for d in [false, true] {
        for s in ["size", "files", "mtime", "name"] {
            c::view_children(&env.st, "Q:\\data", None, None, s, d, 0, None, None).unwrap();
        }
    }
    assert!(env.st.urutan.jumlah() <= 4, "cache dibatasi");
    // Pohon diganti: urutan lama ikut dibuang.
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("baru", 1)]));
    assert_eq!(env.st.urutan.jumlah(), 0);
    assert_eq!(hal("name", 0).items[0].name, "baru");
}

#[test]
fn ru7_urutan_tersimpan_tidak_dipakai_sesudah_isi_pohon_berubah() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("a.txt", 5), ("b.txt", 6)]));
    let lihat_semua = || lihat(&env.st, "Q:\\data", None, "name", false).unwrap();
    assert_eq!(lihat_semua().items.len(), 2);
    c::delete_items(&env.st, &["Q:\\data\\a.txt".to_string()]).unwrap();
    let v = lihat_semua();
    assert_eq!((v.items.len(), v.items[0].name.as_str(), v.peta.len()), (1, "b.txt", 1));
}

#[test]
fn r4_view_children_menyertakan_sebab_bila_ada_yang_tidak_terbaca() {
    let env = Lingkungan::baru();
    let mut t = pohon_sintetis("R:\\data", &[("x.txt", 0)]);
    assert!(t.unreadable.is_empty());
    env.st.pasang_pohon(t.clone());
    assert_eq!(lihat(&env.st, "R:\\data", None, "size", true).unwrap().sebab_tak_terbaca, None);
    t.unreadable = vec![Unreadable { path: "R:\\data\\kunci".into(), reason: "Sedang dipakai".into() }];
    env.st.pasang_pohon(t);
    assert_eq!(lihat(&env.st, "R:\\data", None, "size", true).unwrap().sebab_tak_terbaca.as_deref(), Some("Sedang dipakai"));
}

/// Pengukuran, bukan pemeriksaan: `cargo test -p lega ukur_100 -- --ignored --nocapture`.
#[test]
#[ignore]
fn ru7_ukur_100_ribu_anak() {
    let env = Lingkungan::baru();
    let nama: Vec<String> = (0..100_000).map(|i| format!("berkas-{:06}.tmp", (i * 7919) % 100_000)).collect();
    let daftar: Vec<(&str, u64)> = nama.iter().enumerate().map(|(i, n)| (n.as_str(), (i % 977) as u64 + 1)).collect();
    env.st.pasang_pohon(pohon_sintetis("Q:\\besar", &daftar));
    for sort in ["size", "name"] {
        for offset in [0usize, 200, 99_800] {
            let t = std::time::Instant::now();
            let v = c::view_children(&env.st, "Q:\\besar", None, None, sort, false, offset, None, None).unwrap();
            println!("{sort} offset {offset}: {:?} ({} baris)", t.elapsed(), v.items.len());
        }
    }
}
