//! Path dari frontend tidak tepercaya: resolusi ke node pohon, area terlindungi (R-12), tampilan terbatas (R-U7).

use std::sync::atomic::Ordering;

use super::palsu::*;
use crate::commands as c;
use crate::dto::DestDto;
use lega_core::WAKTU_TIDAK_DIKETAHUI;

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn resolve_targets_menolak_path_tak_dipindai() {
    let env = Lingkungan::baru();
    env.file("a.txt", 10);
    env.pindai_tmp();
    let e = env.st.resolve_targets(&["Z:\\tidak\\ada.txt".to_string()]).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dipindai");
    // File yang ada di disk tetapi tidak di pohon (dibuat sesudah pindai) juga ditolak.
    let baru = env.file("baru.txt", 3);
    let e = env.st.resolve_targets(&[s(&baru)]).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dipindai");
}

#[test]
fn resolve_menolak_node_yang_sudah_dihapus_dari_pohon() {
    let env = Lingkungan::baru();
    let a = env.file("a.txt", 10);
    env.file("b.txt", 20);
    env.pindai_tmp();
    c::delete_items(&env.st, &[s(&a)]).unwrap();
    let e = env.st.resolve_targets(&[s(&a)]).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dipindai", "node yang sudah terhapus tidak boleh bisa dipilih lagi");
}

#[test]
fn resolve_beda_huruf_besar_kecil_dan_bentuk_path_menunjuk_node_yang_sama() {
    let env = Lingkungan::baru();
    let f = env.file("Dokumen/Laporan.TXT", 42);
    env.pindai_tmp();
    let asli = s(&f);
    let bentuk = [
        asli.to_uppercase(),
        asli.to_lowercase(),
        asli.replace('\\', "/"),
        format!("\\\\?\\{asli}"),
        format!("{asli}\\"),
    ];
    for b in bentuk {
        let t = env.st.resolve_targets(std::slice::from_ref(&b)).unwrap_or_else(|e| panic!("{b}: {e:?}"));
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].path, f, "path yang diteruskan ke lega-core memakai huruf besar-kecil dari pindaian ({b})");
        assert_eq!(t[0].size, 42);
    }
}

#[test]
fn resolve_target_memakai_ukuran_dan_mtime_dari_pindaian_bukan_dari_disk() {
    let env = Lingkungan::baru();
    let f = env.file("a.bin", 100);
    env.pindai_tmp();
    let sebelum = std::fs::metadata(&f).unwrap().modified().unwrap();
    // File berubah sesudah pindai.
    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(&f, vec![b'y'; 5000]).unwrap();
    let sesudah = std::fs::metadata(&f).unwrap().modified().unwrap();
    assert_ne!(sebelum, sesudah);
    let t = env.st.resolve_targets(&[s(&f)]).unwrap();
    assert_eq!(t[0].size, 100, "ukuran dari pohon, supaya lega-core menolak file yang berubah");
    let waktu_pindai = sebelum.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert_eq!(t[0].mtime, waktu_pindai);
}

#[test]
fn resolve_menolak_path_relatif_dan_titik_titik() {
    let env = Lingkungan::baru();
    env.file("a.txt", 1);
    env.pindai_tmp();
    let dasar = s(env.tmp.path());
    for buruk in ["a.txt".to_string(), String::new(), format!("{dasar}\\..\\a.txt"), format!("{dasar}\\.\\a.txt"), "\\\\.\\C:\\x".to_string()] {
        let e = env.st.resolve_targets(std::slice::from_ref(&buruk)).unwrap_err();
        assert_eq!(e.kode, "path_tidak_valid", "{buruk:?}");
    }
}

#[test]
fn resolve_akar_pindaian_tidak_bisa_dipilih() {
    let env = Lingkungan::baru();
    env.file("a.txt", 1);
    env.pindai_tmp();
    let e = env.st.resolve_targets(&[s(env.tmp.path())]).unwrap_err();
    assert_eq!(e.kode, "akar_pindaian");
}

#[test]
fn ac7_r12_perintah_hapus_karantina_pindah_menolak_path_terlindungi_di_backend() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\Windows", &[("System32/kernel32.dll", 1000), ("notepad.exe", 50)]));
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("aman.txt", 10), ("folder/lain.txt", 5)]));
    let terlindungi = "Q:\\Windows\\System32\\kernel32.dll".to_string();
    let aman = "Q:\\data\\aman.txt".to_string();

    let e = c::delete_items(&env.st, std::slice::from_ref(&terlindungi)).unwrap_err();
    assert_eq!(e.kode, "terlindungi");
    let e = c::quarantine_items(&env.st, std::slice::from_ref(&terlindungi)).unwrap_err();
    assert_eq!(e.kode, "terlindungi");
    let e = c::move_items(&env.st, std::slice::from_ref(&terlindungi), DestDto::Ada { path: "Q:\\data\\folder".into() }).unwrap_err();
    assert_eq!(e.kode, "terlindungi");
    // Satu item terlindungi di tengah pilihan yang aman: seluruh permintaan ditolak (gagal tertutup), tanpa menyentuh apa pun.
    let e = c::delete_items(&env.st, &[aman.clone(), terlindungi.clone()]).unwrap_err();
    assert_eq!(e.kode, "terlindungi");
    // Tujuan terlindungi.
    let e = c::move_items(&env.st, std::slice::from_ref(&aman), DestDto::Ada { path: "Q:\\Windows\\System32".into() }).unwrap_err();
    assert_eq!(e.kode, "terlindungi");
    let e = c::plan_move(&env.st, std::slice::from_ref(&aman), DestDto::Baru { induk: "Q:\\Windows".into(), nama: "x".into() }).unwrap_err();
    assert_eq!(e.kode, "terlindungi");

    assert!(env.berkas.semua().is_empty(), "lega-core tidak boleh dipanggil untuk path terlindungi: {:?}", env.berkas.semua());
    assert!(env.em.ambil("move://progress").is_empty());
}

#[test]
fn ru5_waktu_tak_dikenal_dikirim_null_bukan_angka_sentinel() {
    let env = Lingkungan::baru();
    let mut t = pohon_sintetis("Q:\\data", &[("a.txt", 10), ("b.txt", 10)]);
    t.nodes[2].mtime = WAKTU_TIDAK_DIKETAHUI; // b.txt (indeks 0 = akar, 1 = a.txt)
    env.st.pasang_pohon(t);
    let v = lihat(&env.st, "Q:\\data", None, "name", false).unwrap();
    let a = v.items.iter().find(|i| i.name == "a.txt").unwrap();
    let b = v.items.iter().find(|i| i.name == "b.txt").unwrap();
    assert_eq!(a.mtime, Some(MTIME));
    assert_eq!(b.mtime, None, "waktu tidak diketahui harus null (UI: Tidak tersedia), bukan i64::MIN");
    let json = serde_json::to_value(&v).unwrap();
    assert!(json["items"][1]["mtime"].is_null() || json["items"][0]["mtime"].is_null());
}

#[test]
fn view_children_crumbs_total_dan_tidak_bisa_dibaca_untuk_folder_yang_dilihat() {
    let env = Lingkungan::baru();
    let mut t = pohon_sintetis("Q:\\data", &[("a/b/x.txt", 100), ("a/y.txt", 300), ("z.txt", 600)]);
    t.unreadable.push(lega_core::Unreadable { path: "Q:\\data\\a\\rahasia".into(), reason: "Akses ditolak".into() });
    t.unreadable.push(lega_core::Unreadable { path: "Q:\\data\\lain".into(), reason: "Akses ditolak".into() });
    env.st.pasang_pohon(t);
    let akar = lihat(&env.st, "Q:\\data", None, "size", true).unwrap();
    assert_eq!(akar.total, 1000);
    assert_eq!(akar.unreadable, 2);
    assert_eq!(akar.crumbs.len(), 1);
    let a = akar.items.iter().find(|i| i.name == "a").unwrap();
    let dalam = lihat(&env.st, "q:\\DATA", a.id, "size", true).unwrap();
    assert_eq!(dalam.total, 400);
    assert_eq!(dalam.unreadable, 1, "hanya yang berada di folder ini");
    assert_eq!(dalam.crumbs.len(), 2);
    assert_eq!(dalam.crumbs[1].1, "a");
    assert_eq!(dalam.node, a.id.unwrap());
    // Node tidak sah.
    assert_eq!(lihat(&env.st, "Q:\\data", Some(9999), "size", true).unwrap_err().kode, "node_tidak_ada");
    assert_eq!(lihat(&env.st, "Q:\\tidak", None, "size", true).unwrap_err().kode, "tidak_ada_pindaian");
    assert_eq!(lihat(&env.st, "Q:\\data", None, "acak", true).unwrap_err().kode, "urutan_tidak_dikenal");
}

#[test]
fn ru7_view_children_mengirim_per_halaman_dengan_total_sebenarnya() {
    let env = Lingkungan::baru();
    let nama: Vec<String> = (0..1500).map(|i| format!("f{i:04}.txt")).collect();
    let daftar: Vec<(&str, u64)> = nama.iter().map(|n| (n.as_str(), 0u64)).collect();
    env.st.pasang_pohon(pohon_sintetis("Q:\\besar", &daftar));
    let v = lihat(&env.st, "Q:\\besar", None, "name", false).unwrap();
    assert_eq!((v.items.len(), v.offset, v.items_total, v.peta.len()), (200, 0, 1500, 0));
    let hal = |offset, limit, pilih: Option<&str>| c::view_children(&env.st, "Q:\\besar", None, None, "name", false, offset, limit, pilih).unwrap();
    assert_eq!(hal(0, Some(9000), None).items.len(), 1000, "batas atas satu halaman");
    let akhir = hal(1400, Some(200), None);
    assert_eq!((akhir.items.len(), akhir.items[0].name.as_str(), akhir.items[0].indeks), (100, "f1400.txt", Some(1400)));
    // `pilih` mencari item menurut nama dan mengembalikan halaman yang memuatnya.
    let p = hal(0, Some(200), Some("f0999.txt"));
    assert_eq!((p.pilih, p.offset, p.items[199].name.as_str()), (Some(999), 800, "f0999.txt"));
    let hilang = hal(0, None, Some("tidak-ada"));
    assert_eq!((hilang.pilih, hilang.offset), (None, 0));
}

#[test]
fn ru7_top_files_dibatasi_dengan_total_dan_batas_500_dari_r11() {
    let env = Lingkungan::baru();
    let nama: Vec<String> = (0..700).map(|i| format!("f{i:04}.bin")).collect();
    let daftar: Vec<(&str, u64)> = nama.iter().enumerate().map(|(i, n)| (n.as_str(), 1000 + i as u64)).collect();
    env.st.pasang_pohon(pohon_sintetis("Q:\\besar", &daftar));
    let r = c::top_files(&env.st, 0, None, None).unwrap();
    assert_eq!(r.total, 700);
    assert_eq!(r.items.len(), 500, "R-11: 500 terbesar");
    assert_eq!(r.items[0].size, 1699);
    let kecil = c::top_files(&env.st, 0, None, Some(10)).unwrap();
    assert_eq!(kecil.items.len(), 10);
    assert_eq!(kecil.total, 700);
    // Batas atas tetap 500 walau diminta lebih.
    assert_eq!(c::top_files(&env.st, 0, None, Some(9000)).unwrap().items.len(), 500);
    // Filter ukuran memengaruhi total.
    assert_eq!(c::top_files(&env.st, 1600, None, None).unwrap().total, 100);
    assert_eq!(c::top_files(&env.st, 0, Some("tidak_ada_jenis"), None).unwrap_err().kode, "jenis_tidak_dikenal");
}

#[test]
fn ac6_r11_top_files_hanya_pohon_terluar_tanpa_hitung_ganda() {
    for urutan_terbalik in [false, true] {
        let env = Lingkungan::baru();
        let luar = pohon_sintetis("Q:\\", &[("foo/besar.iso", 5000), ("lain.iso", 300)]);
        let dalam = pohon_sintetis("Q:\\foo", &[("besar.iso", 5000)]);
        if urutan_terbalik {
            env.st.pasang_pohon(dalam);
            env.st.pasang_pohon(luar);
        } else {
            env.st.pasang_pohon(luar);
            env.st.pasang_pohon(dalam);
        }
        let r = c::top_files(&env.st, 0, None, None).unwrap();
        assert_eq!(r.total, 2, "besar.iso tidak boleh terhitung dua kali (terbalik={urutan_terbalik})");
        assert_eq!(r.items.len(), 2);
        let scans = c::list_scans(&env.st);
        assert_eq!(scans.len(), 2);
        assert!(scans.iter().find(|x| x.root == "Q:\\").unwrap().terluar);
        assert!(!scans.iter().find(|x| x.root == "Q:\\foo").unwrap().terluar);
    }
}

#[test]
fn r30_hapus_memperbarui_total_di_semua_pohon_yang_memuat_path_tanpa_pindai_ulang() {
    let env = Lingkungan::baru();
    let f = env.file("sub/besar.bin", 700);
    env.file("sub/kecil.bin", 100);
    env.file("lain.bin", 50);
    env.pindai_tmp();
    env.pindai(&env.p("sub")); // pohon dalam yang tumpang tindih dengan pohon luar
    let sebelum = c::list_scans(&env.st);
    assert_eq!(sebelum.iter().map(|x| x.bytes).collect::<Vec<_>>().len(), 2);
    let r = c::delete_items(&env.st, &[s(&f)]).unwrap();
    assert_eq!(r.done.len(), 1);
    let sesudah = c::list_scans(&env.st);
    let luar = sesudah.iter().find(|x| x.root == s(env.tmp.path())).unwrap();
    let dalam = sesudah.iter().find(|x| x.root == s(&env.p("sub"))).unwrap();
    assert_eq!(luar.bytes, 150, "total pohon luar turun tanpa pindai ulang");
    assert_eq!(dalam.bytes, 100, "total pohon dalam juga turun");
    assert!(!luar.perlu_pindai_ulang && !dalam.perlu_pindai_ulang);
    assert_eq!(c::top_files(&env.st, 0, None, None).unwrap().total, 2);
}

#[test]
fn kunci_state_tidak_dipegang_saat_memancarkan_event() {
    let env = Lingkungan::baru();
    env.file("a.bin", 10);
    let gagal = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for ev in ["scan://progress", "scan://done"] {
        let (st, gagal) = (env.st.clone(), gagal.clone());
        env.em.pada(ev, move |_| {
            if !st.kunci_bebas() {
                gagal.store(true, Ordering::SeqCst);
            }
        });
    }
    let id = c::start_scan(&env.st, &s(env.tmp.path())).unwrap().id;
    let selesai = env.em.tunggu("scan://done");
    assert_eq!(selesai["id"], id);
    assert!(!gagal.load(Ordering::SeqCst), "event dipancarkan sambil memegang kunci state");
}

fn sarang(env: &Lingkungan, luar_dulu: bool) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let f = env.file("x/y/data.bin", 100);
    env.file("x/lain.bin", 7);
    let x = env.p("x");
    let y = x.join("y");
    if luar_dulu {
        env.pindai(&x);
        env.pindai(&y);
    } else {
        env.pindai(&y);
        env.pindai(&x);
    }
    (x, y, f)
}

fn root_ada(env: &Lingkungan, root: &std::path::Path) -> bool {
    c::list_scans(&env.st).iter().any(|x| x.root == s(root))
}

#[test]
fn r30_pindaian_bersarang_dibuang_bila_folder_induknya_dihapus_sepenuhnya_di_kedua_urutan_pindai() {
    for luar_dulu in [true, false] {
        let env = Lingkungan::baru();
        let (x, y, _f) = sarang(&env, luar_dulu);
        // Menghapus x\y lewat pohon x tetap boleh walau x\y sendiri adalah akar pindaian lain.
        let r = c::delete_items(&env.st, &[s(&y)]).unwrap();
        assert_eq!(r.done.len(), 1, "luar_dulu={luar_dulu}");
        assert_eq!(r.pohon_dibuang, vec![s(&y)], "UI harus tahu pohon mana yang hilang");
        assert!(!root_ada(&env, &y));
        assert_eq!(c::list_scans(&env.st).iter().find(|i| i.root == s(&x)).unwrap().bytes, 7);
        assert!(r.perlu_pindai_ulang.is_empty());
    }
}

#[test]
fn r27_pindaian_bersarang_ditandai_bila_folder_hanya_sebagian_hilang_dan_tak_berubah_bila_dilewati() {
    for luar_dulu in [true, false] {
        let env = Lingkungan::baru();
        let (x, y, f) = sarang(&env, luar_dulu);
        // Dilewati seluruhnya: tidak ada yang berubah.
        *env.berkas.recycle_fn.lock().unwrap() = Some(std::sync::Arc::new({
            let y = y.clone();
            move |_| {
                let mut rep = semua_berhasil(&[]);
                rep.skipped.push((y.clone(), lega_core::ops::SkipReason::SedangDipakai("kode 32".into())));
                Ok(rep)
            }
        }));
        let r = c::delete_items(&env.st, &[s(&y)]).unwrap();
        assert!(r.pohon_dibuang.is_empty() && r.perlu_pindai_ulang.is_empty());
        assert!(c::list_scans(&env.st).iter().all(|i| !i.perlu_pindai_ulang));
        // Sebagian: folder y selesai tetapi ada item di dalamnya yang tertinggal.
        *env.berkas.recycle_fn.lock().unwrap() = Some(std::sync::Arc::new({
            let (y, f) = (y.clone(), f.clone());
            move |_| {
                let mut rep = semua_berhasil(&[]);
                rep.done.push(lega_core::OpItem { from: y.clone(), to: None, size: 100, ok: true, error: None, dipulihkan: None });
                rep.skipped.push((f.clone(), lega_core::ops::SkipReason::Gagal("tertinggal".into())));
                Ok(rep)
            }
        }));
        let r = c::delete_items(&env.st, &[s(&y)]).unwrap();
        assert!(r.pohon_dibuang.is_empty(), "sebagian: pohon tidak dibuang (luar_dulu={luar_dulu})");
        let mut harap = vec![s(&x), s(&y)];
        harap.sort();
        assert_eq!(r.perlu_pindai_ulang, harap, "pohon luar dan pohon bersarang sama-sama ditandai");
        assert!(root_ada(&env, &y));
    }
}

#[test]
fn akar_dari_satu_satunya_pohon_tetap_ditolak_walau_ada_pohon_bersarang_di_bawah_lain() {
    let env = Lingkungan::baru();
    let (x, y, _f) = sarang(&env, true);
    assert_eq!(c::delete_items(&env.st, &[s(&x)]).unwrap_err().kode, "akar_pindaian", "x adalah akar pohon luar dan tidak ada pohon yang memuatnya");
    let env2 = Lingkungan::baru();
    let (_x2, y2, _f2) = sarang(&env2, true);
    // Hapus pohon luar dari state lewat jalur lain tidak ada; y2 dimuat x2, jadi boleh. Bila hanya pohon y yang ada: ditolak.
    let env3 = Lingkungan::baru();
    env3.file("x/y/data.bin", 1);
    env3.pindai(&env3.p("x/y"));
    assert_eq!(c::delete_items(&env3.st, &[s(&env3.p("x/y"))]).unwrap_err().kode, "akar_pindaian");
    let _ = (y, y2);
}

#[test]
fn r34_laporan_urungkan_bukan_penghapusan_pohon_tidak_dibuang_dan_node_tidak_dikeluarkan() {
    use lega_core::{OpKind, OpStatus};
    for luar_dulu in [true, false] {
        let env = Lingkungan::baru();
        let (x, y, f) = sarang(&env, luar_dulu);
        let j = env.st.journal.as_ref().unwrap();
        let item = lega_core::OpItem { from: y.clone(), to: None, size: 1, ok: true, error: None, dipulihkan: None };
        let id = j.begin(OpKind::Recycle, std::slice::from_ref(&item)).unwrap();
        j.finish(id, vec![item], OpStatus::Selesai).unwrap();
        // Laporan urungkan: `from` = lokasi sebelum dipulihkan (di sini kebetulan path yang ada di pohon), `to` = path pulih.
        *env.berkas.hasil_urungkan.lock().unwrap() = Some(Ok(lega_core::ops::OpReport {
            op_id: id,
            done: vec![lega_core::OpItem { from: y.clone(), to: Some(f.clone()), size: 100, ok: true, error: None, dipulihkan: None }],
            ..Default::default()
        }));
        let hitung = c::list_scans(&env.st).iter().map(|i| i.bytes).sum::<u64>();
        let r = c::undo(&env.st, Some(id)).unwrap();
        assert!(r.pohon_dibuang.is_empty(), "urungkan tidak boleh membuang pohon (luar_dulu={luar_dulu})");
        assert!(root_ada(&env, &y) && root_ada(&env, &x));
        assert_eq!(c::list_scans(&env.st).iter().map(|i| i.bytes).sum::<u64>(), hitung, "tidak ada node yang dikeluarkan");
        assert!(env.st.resolve_targets(&[s(&f)]).is_ok());
        assert!(!r.perlu_pindai_ulang.is_empty(), "hanya ditandai perlu dipindai ulang");
    }
}
