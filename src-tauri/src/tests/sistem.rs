//! Bagian sistem: galat, throttle progres, polling drive, tujuan terakhir dipakai, riwayat/instance tunggal, konfigurasi keamanan.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::palsu::*;
use crate::commands as c;
use crate::drives::DrivePoller;
use crate::error::AppError;
use crate::events::GerbangProgres;
use crate::state::{GalatJurnal, buka_jurnal};
use crate::terakhir::Terakhir;

fn tunggu_diam(p: &DrivePoller) {
    let batas = Instant::now() + Duration::from_secs(10);
    while p.sedang_berjalan() {
        assert!(Instant::now() < batas, "polling tidak selesai");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn galat_dikirim_sebagai_kode_dan_pesan_saja() {
    let e = AppError::new("perlu_konfirmasi", "Konfirmasi dulu");
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v, serde_json::json!({ "kode": "perlu_konfirmasi", "pesan": "Konfirmasi dulu" }));
}

#[test]
fn r5_progres_dibatasi_paling_sering_tiap_100_ms() {
    let g = GerbangProgres::baru(Duration::from_millis(100));
    let t0 = Instant::now();
    assert!(g.boleh_pada(t0), "yang pertama selalu lolos");
    assert!(!g.boleh_pada(t0 + Duration::from_millis(30)));
    assert!(!g.boleh_pada(t0 + Duration::from_millis(99)));
    assert!(g.boleh_pada(t0 + Duration::from_millis(100)));
    assert!(!g.boleh_pada(t0 + Duration::from_millis(150)), "jeda dihitung dari yang terakhir lolos, bukan yang ditolak");
    assert!(g.boleh_pada(t0 + Duration::from_millis(200)));
}

#[test]
fn r1_polling_drive_memancarkan_hanya_saat_berubah() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100)], None);
    let p = DrivePoller::baru(sumber.clone(), em.clone());
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    assert_eq!(em.ambil("drives://changed").len(), 1, "daftar pertama dipancarkan");
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    assert_eq!(em.ambil("drives://changed").len(), 1, "tidak berubah, tidak dipancarkan");
    sumber.daftar.lock().unwrap().push(drive_palsu('E', 5));
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    let semua = em.ambil("drives://changed");
    assert_eq!(semua.len(), 2);
    assert_eq!(semua[1].as_array().unwrap().len(), 2);
    assert_eq!(p.terakhir().unwrap().len(), 2);
}

#[test]
fn r1_drive_dicolok_memicu_pembacaan_segera_dan_sisanya_dijarangkan() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100)], None);
    let p = DrivePoller::baru(sumber.clone(), em);
    let jalan = |n: usize| {
        for _ in 0..n {
            p.tick();
            tunggu_diam(&p);
        }
    };
    jalan(1);
    assert_eq!(sumber.total_panggilan(), 1, "tick pertama membaca info drive");
    jalan(4);
    assert_eq!(sumber.total_panggilan(), 1, "tick biasa hanya memeriksa huruf drive (murah), bukan info drive");
    jalan(1);
    assert_eq!(sumber.total_panggilan(), 2, "tiap kelima kalinya info dibaca ulang (ruang kosong dan isi Recycle Bin)");
    sumber.daftar.lock().unwrap().push(drive_palsu('E', 9)); // drive dicolok
    jalan(1);
    assert_eq!(sumber.total_panggilan(), 4, "perubahan huruf drive memicu pembacaan segera (C dan E)");
}

#[test]
fn r1_drive_macet_tidak_memblokir_perintah_lain_dan_polling_tidak_menumpuk() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("a.txt", 1)]));
    let g = Gerbang::baru();
    env.sumber.macet.lock().unwrap().insert('Q', g.clone());
    let p = env.st.drives.clone();
    let t0 = Instant::now();
    p.tick();
    g.tunggu_sampai();
    for _ in 0..10 {
        p.tick();
        assert!(!p.poll_sekali(), "selagi pembacaan drive itu macet, tidak ada pembacaan baru untuknya");
    }
    assert!(t0.elapsed() < Duration::from_secs(5), "tick tidak boleh menunggu drive yang macet");
    assert_eq!(env.sumber.panggilan_drive('Q'), 1);
    assert_eq!(env.sumber.bersamaan_maks.load(Ordering::SeqCst), 1);
    assert!(c::view_children(&env.st, "Q:\\data", None, "size", true).is_ok());
    assert!(c::top_files(&env.st, 0, None, None).is_ok());
    assert!(c::list_scans(&env.st).len() == 1);
    // Belum ada hasil: perintah menunggu sebentar lalu menjawab dengan galat jelas, tidak menggantung.
    p.atur_tunggu(Duration::from_millis(150));
    assert_eq!(c::list_drives(&env.st).unwrap_err().kode, "drive_lambat");
    g.buka();
    tunggu_diam(&p);
    assert!(p.poll_sekali(), "setelah pembacaan macet selesai, polling berikutnya boleh jalan");
    tunggu_diam(&p);
}

#[test]
fn r1_satu_drive_mati_dilaporkan_tidak_tersedia_dan_drive_lain_tetap_diperbarui_tanpa_menumpuk_thread() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100), drive_palsu('E', 50)], None);
    let g = Gerbang::baru();
    sumber.macet.lock().unwrap().insert('C', g.clone());
    let p = DrivePoller::baru(sumber.clone(), em.clone());
    p.atur_batas_macet(Duration::from_millis(80));
    assert!(p.poll_sekali());
    g.tunggu_sampai();
    let batas = Instant::now() + Duration::from_secs(10);
    while p.terakhir().is_none() {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
    let d = p.terakhir().unwrap();
    assert_eq!(d.len(), 1, "C belum menjawab dan belum lewat batas macet: belum tampil; E sudah");
    assert!(d[0].root.starts_with('E') && d[0].tersedia && d[0].free == Some(50));
    std::thread::sleep(Duration::from_millis(120));
    // Sudah lewat batas: C tidak tersedia (bukan 0 byte), E diperbarui, dan TIDAK ada pembacaan C yang baru.
    sumber.daftar.lock().unwrap().iter_mut().find(|d| d.root.to_string_lossy().starts_with('E')).unwrap().free = 77;
    assert!(p.poll_sekali(), "E dibaca ulang walau C macet");
    let batas = Instant::now() + Duration::from_secs(10);
    loop {
        let d = p.terakhir().unwrap();
        if d.len() == 2 && d.iter().any(|x| x.free == Some(77)) {
            break;
        }
        assert!(Instant::now() < batas, "{d:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    let d = p.terakhir().unwrap();
    let c = d.iter().find(|x| x.root.starts_with('C')).unwrap();
    assert!(!c.tersedia);
    assert_eq!((c.total, c.free, c.recycle.clone()), (None, None, None), "tidak tersedia, bukan 0 (R-U5)");
    assert_eq!(sumber.panggilan_drive('C'), 1, "pembacaan C tidak ditumpuk");
    assert_eq!(p.bacaan_hidup(), 1);
    // Hasil C yang datang terlambat dipakai (lebih baru dari apa pun yang sudah diterapkan untuk C).
    g.buka();
    let batas = Instant::now() + Duration::from_secs(10);
    while p.terakhir().unwrap().iter().any(|x| !x.tersedia) {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(p.bacaan_hidup(), 0);
}

#[test]
fn r1_hasil_pembacaan_lama_yang_terlambat_tidak_menimpa_yang_lebih_baru() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 1)], None);
    let g = Gerbang::baru();
    sumber.macet.lock().unwrap().insert('C', g.clone());
    let p = DrivePoller::baru(sumber.clone(), em);
    assert!(p.poll_sekali());
    g.tunggu_sampai();
    // Drive dicabut (entri dibuang, pembacaan lama masih menggantung), lalu dicolok lagi dengan isi baru.
    *sumber.topeng.lock().unwrap() = Some(0);
    p.poll_sekali();
    sumber.macet.lock().unwrap().clear();
    sumber.daftar.lock().unwrap()[0].free = 2;
    *sumber.topeng.lock().unwrap() = None;
    assert!(p.poll_sekali());
    let batas = Instant::now() + Duration::from_secs(10);
    while p.terakhir().is_none_or(|d| d.is_empty()) {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
    sumber.daftar.lock().unwrap()[0].free = 1; // yang lama akan mengembalikan nilai ini
    g.buka();
    let batas = Instant::now() + Duration::from_secs(10);
    while p.bacaan_hidup() > 0 {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(p.terakhir().unwrap()[0].free, Some(2), "hasil lama yang terlambat dibuang");
}

#[test]
fn r1_jumlah_pembacaan_drive_yang_hidup_dibatasi_keras() {
    let em = PemancarPalsu::baru();
    let drives: Vec<_> = ['C', 'D', 'E', 'F', 'G'].iter().map(|c| drive_palsu(*c, 1)).collect();
    let sumber = SumberPalsu::baru(drives, None);
    let g = Gerbang::baru();
    for c in ['C', 'D', 'E', 'F', 'G'] {
        sumber.macet.lock().unwrap().insert(c, g.clone());
    }
    let p = DrivePoller::baru(sumber.clone(), em);
    p.atur_maks_bacaan(3);
    p.poll_sekali();
    for _ in 0..5 {
        p.tick();
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(p.bacaan_hidup(), 3, "tidak lebih dari batas keras walau banyak drive dan banyak tick");
    assert_eq!(sumber.total_panggilan(), 3);
    g.buka();
}

#[test]
fn list_drives_mengembalikan_hasil_polling_terakhir_dari_cache() {
    let env = Lingkungan::baru();
    env.st.drives.poll_sekali();
    tunggu_diam(&env.st.drives);
    let d = c::list_drives(&env.st).unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].root, "Q:\\");
    assert!(d[0].tersedia);
}

#[test]
fn r23_terakhir_dipakai_tersimpan_di_folder_data_maks_lima_dan_tahan_file_rusak() {
    let dir = tempfile::tempdir().unwrap();
    let t = Terakhir::buka(dir.path());
    assert!(t.daftar().is_empty());
    for i in 0..7 {
        t.tambah(&format!("D:\\Tujuan\\t{i}"));
    }
    t.tambah("d:\\tujuan\\T3");
    let d = t.daftar();
    assert_eq!(d.len(), 5);
    assert_eq!(d[0], "d:\\tujuan\\T3", "yang terakhir dipakai di atas, dengan penulisan terakhir");
    assert_eq!(d.iter().filter(|x| x.to_lowercase() == "d:\\tujuan\\t3").count(), 1);
    // Instance baru membaca file yang sama.
    let t2 = Terakhir::buka(dir.path());
    assert_eq!(t2.daftar(), d);
    // File rusak: daftar kosong, tidak panik, dan bisa ditulis ulang.
    std::fs::write(dir.path().join("terakhir.json"), b"{ bukan json").unwrap();
    let t3 = Terakhir::buka(dir.path());
    assert!(t3.daftar().is_empty());
    t3.tambah("D:\\x");
    assert_eq!(Terakhir::buka(dir.path()).daftar(), vec!["D:\\x".to_string()]);
    // Folder data tidak bisa ditulis: tidak panik, daftar tetap di memori.
    let tak_ada = Terakhir::buka(&dir.path().join("file.txt\\bukan_folder"));
    std::fs::write(dir.path().join("file.txt"), b"x").unwrap();
    tak_ada.tambah("D:\\y");
    assert_eq!(tak_ada.daftar(), vec!["D:\\y".to_string()]);
}

#[test]
fn r33_buka_jurnal_membedakan_sudah_terbuka_di_jendela_lain_dan_kegagalan_lain() {
    let dir = tempfile::tempdir().unwrap();
    let pertama = buka_jurnal(dir.path()).expect("jurnal pertama terbuka");
    match buka_jurnal(dir.path()) {
        Err(GalatJurnal::SudahTerbuka) => {}
        lain => panic!("harusnya SudahTerbuka: {:?}", lain.err()),
    }
    drop(pertama);
    assert!(buka_jurnal(dir.path()).is_ok(), "kunci dilepas saat jurnal dilepas");
    // Folder data berupa file biasa: gagal karena sebab lain.
    let berkas = dir.path().join("berkas");
    std::fs::write(&berkas, b"x").unwrap();
    match buka_jurnal(&berkas.join("dalam")) {
        Err(GalatJurnal::Lain(pesan)) => assert!(!pesan.is_empty()),
        lain => panic!("harusnya Lain: {:?}", lain.err()),
    }
    assert_eq!(GalatJurnal::SudahTerbuka.pesan(), "Lega sudah terbuka di jendela lain");
}

#[test]
fn status_aplikasi_melaporkan_riwayat_tersedia_atau_tidak_beserta_pesan() {
    let ok = Lingkungan::baru();
    let st = c::app_status(&ok.st);
    assert!(st.riwayat_tersedia);
    assert!(st.riwayat_pesan.is_none());
    assert!(!st.versi.is_empty());
    let rusak = Lingkungan::tanpa_jurnal();
    let st = c::app_status(&rusak.st);
    assert!(!st.riwayat_tersedia);
    assert!(st.riwayat_pesan.unwrap().contains("Riwayat"));
}

fn json(teks: &str) -> serde_json::Value {
    serde_json::from_str(teks).unwrap()
}

#[test]
fn csp_ketat_lingkup_aset_kosong_dan_izin_minimal() {
    let conf = json(include_str!("../../tauri.conf.json"));
    let csp = conf["app"]["security"]["csp"].as_str().expect("CSP harus diisi (bukan null)");
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("lega:") && csp.contains("http://lega.localhost"), "gambar/media/PDF lewat skema lega");
    assert!(!csp.contains("asset:") && !csp.contains("asset.localhost"), "protokol aset Tauri tidak dipakai lagi");
    for arah in csp.split(';') {
        let a = arah.trim_start();
        if a.starts_with("frame-src") || a.starts_with("object-src") {
            assert!(!a.contains("data:"), "data: tidak boleh di frame/object: {a}");
        }
        if a.starts_with("object-src") || a.starts_with("frame-src") || a.starts_with("media-src") {
            assert!(a.contains("blob:"), "PDF/media inline lewat Blob URL: {a}");
        }
    }
    assert!(csp.contains("ipc:") && csp.contains("http://ipc.localhost"));
    assert!(!csp.contains('*'), "tanpa wildcard: {csp}");
    assert!(!csp.contains("unsafe-eval"));
    for arah in csp.split(';') {
        if arah.trim_start().starts_with("script-src") {
            assert!(!arah.contains("unsafe-inline"), "skrip inline tidak diizinkan di produksi: {arah}");
        }
    }
    for token in csp.split_whitespace().map(|t| t.trim_end_matches(';')).filter(|t| t.starts_with("http://") || t.starts_with("https://") || t.starts_with("ws")) {
        assert!(token == "http://lega.localhost" || token == "http://ipc.localhost", "host luar di CSP: {token}");
    }
    // Mode dev tetap bisa memuat Vite, tanpa host jauh.
    assert_eq!(conf["build"]["devUrl"], "http://localhost:1420");
    let dev = conf["app"]["security"]["devCsp"].as_str().expect("devCsp untuk Vite");
    assert!(dev.contains("ws://localhost:1420") && dev.contains("http://localhost:1420"));
    assert!(!dev.contains('*'));
    for token in dev.split_whitespace().map(|t| t.trim_end_matches(';')).filter(|t| t.contains("://") && !t.starts_with("lega:") && !t.starts_with("ipc:")) {
        assert!(token.contains("localhost"), "host luar di devCsp: {token}");
    }
    let aset = &conf["app"]["security"]["assetProtocol"];
    assert!(aset.is_null() || aset["enable"] != true, "protokol aset Tauri mati: file dilayani skema lega per permintaan");
}

#[test]
fn kapabilitas_hanya_mendengarkan_event_tanpa_izin_berkas_atau_dialog_untuk_frontend() {
    let cap = json(include_str!("../../capabilities/default.json"));
    assert_eq!(cap["permissions"], serde_json::json!(["core:event:allow-listen", "core:event:allow-unlisten"]));
    assert_eq!(cap["windows"], serde_json::json!(["main"]));
}

#[test]
fn manifes_mensyaratkan_rust_189_dan_plugin_resmi() {
    let kita = include_str!("../../Cargo.toml");
    assert!(kita.contains("rust-version = \"1.89\""));
    assert!(!kita.contains("protocol-asset"), "protokol aset diganti skema lega");
    assert!(kita.contains("tauri-plugin-single-instance") && kita.contains("tauri-plugin-dialog"));
    let inti = include_str!("../../../crates/lega-core/Cargo.toml");
    assert!(inti.contains("rust-version = \"1.89\""));
}

#[allow(dead_code)]
fn _pakai(_: Arc<()>) {}

#[test]
fn r28a_gerbang_kapasitas_hanya_membaca_drive_target_dan_menolak_bila_lambat() {
    use crate::fileops::baca_drive_target;
    use lega_core::ops::Target;
    let t = |p: &str| Target { path: p.into(), size: 1, mtime: 0 };
    let dipanggil = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let d2 = dipanggil.clone();
    let baca = Arc::new(move |r: &std::path::Path| {
        d2.lock().unwrap().push(r.to_string_lossy().into_owned());
        Some(drive_palsu('Q', 1))
    });
    let hasil = baca_drive_target(&[t("Q:\\a\\x.bin"), t("q:\\b\\y.bin")], baca, Duration::from_secs(5), &Arc::new(AtomicUsize::new(0)), 4).unwrap();
    assert_eq!(hasil.len(), 1);
    assert_eq!(*dipanggil.lock().unwrap(), vec!["Q:\\".to_string()], "drive lain (R:) tidak dibaca");

    // Drive yang menggantung: ditolak dengan pesan jelas dalam batas waktu, tidak menunggu selamanya.
    let g = Gerbang::baru();
    let g2 = g.clone();
    let macet = Arc::new(move |_: &std::path::Path| {
        g2.tahan();
        None
    });
    let t0 = Instant::now();
    let e = baca_drive_target(&[t("R:\\a.bin")], macet, Duration::from_millis(150), &Arc::new(AtomicUsize::new(0)), 4).unwrap_err();
    assert!(t0.elapsed() < Duration::from_secs(5));
    assert!(e.to_string().contains("tidak menjawab") && e.to_string().contains("Tidak ada yang dihapus"), "{e}");
    g.buka();
}

#[test]
fn operasi_yang_ditolak_lebih_awal_tidak_menaikkan_epoch_dan_yang_berjalan_menaikkannya() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    env.st.pasang_pohon(pohon_sintetis("Q:\\Windows", &[("x.dll", 5)]));
    env.pindai_tmp();
    let e0 = env.st.epoch_sekarang();
    assert!(c::delete_items(&env.st, &["Z:\\tidak\\ada".to_string()]).is_err());
    assert!(c::delete_items(&env.st, &["Q:\\Windows\\x.dll".to_string()]).is_err());
    assert!(c::empty_recycle_bin(&env.st, "relatif").is_err());
    assert_eq!(env.st.epoch_sekarang(), e0, "penolakan dini tidak boleh membuat pindaian lain dianggap usang");
    c::delete_items(&env.st, &[a.to_string_lossy().into_owned()]).unwrap();
    assert!(env.st.epoch_sekarang() > e0);
}

#[test]
fn operasi_yang_panik_sesudah_mulai_mengubah_menandai_pohon_perlu_pindai_ulang() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    env.pindai_tmp();
    *env.berkas.recycle_fn.lock().unwrap() = Some(Arc::new(|_| panic!("panik uji")));
    let st = env.st.clone();
    let pa = a.to_string_lossy().into_owned();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c::delete_items(&st, &[pa]))).is_err());
    assert!(c::list_scans(&env.st)[0].perlu_pindai_ulang, "berkas mungkin sudah berubah");
}

#[test]
fn r28a_drive_target_yang_infonya_tak_terbaca_menolak_penghapusan_tanpa_pemeriksaan_kapasitas() {
    use crate::fileops::baca_drive_target;
    use lega_core::ops::{OpError, Target};
    let t = Target { path: "Q:\\a.bin".into(), size: 1, mtime: 0 };
    let baca = Arc::new(|_: &std::path::Path| None);
    let e = baca_drive_target(&[t], baca, Duration::from_secs(5), &Arc::new(AtomicUsize::new(0)), 4).unwrap_err();
    match e {
        OpError::TidakBerlaku(m) => assert!(m.contains("tidak bisa dibaca") && m.contains("Tidak ada yang dihapus"), "{m}"),
        lain => panic!("harusnya ditolak: {lain}"),
    }
}

#[test]
fn r28a_pembacaan_drive_target_yang_menggantung_tidak_menumpuk_thread_dan_drive_lain_tetap_dibaca() {
    use crate::fileops::baca_drive_target;
    use lega_core::ops::Target;
    let tg = |p: &str| Target { path: p.into(), size: 1, mtime: 0 };
    let aktif = Arc::new(AtomicUsize::new(0));
    let g = Gerbang::baru();
    let g2 = g.clone();
    let baca: crate::fileops::PembacaDrive = Arc::new(move |r: &std::path::Path| {
        if r.to_string_lossy().starts_with('R') {
            g2.tahan();
            return None;
        }
        Some(drive_palsu('Q', 1))
    });
    // Dua drive: R menggantung. Drive Q tetap dibaca sendiri-sendiri, tetapi seluruh penghapusan ditolak.
    let e = baca_drive_target(&[tg("Q:\\a"), tg("R:\\b")], baca.clone(), Duration::from_millis(150), &aktif, 2).unwrap_err();
    assert!(e.to_string().contains("tidak menjawab"));
    // R masih menggantung (thread hidup, terhitung): permintaan berikutnya yang butuh 2 slot ditolak seketika, tanpa thread baru.
    assert_eq!(aktif.load(Ordering::SeqCst), 1);
    let t0 = Instant::now();
    let e = baca_drive_target(&[tg("R:\\b"), tg("S:\\c")], baca.clone(), Duration::from_secs(30), &aktif, 2).unwrap_err();
    assert!(t0.elapsed() < Duration::from_secs(2), "ditolak seketika");
    assert!(e.to_string().contains("Tidak ada yang dihapus"));
    assert_eq!(aktif.load(Ordering::SeqCst), 1, "tidak ada thread baru");
    g.buka();
    let batas = Instant::now() + Duration::from_secs(10);
    while aktif.load(Ordering::SeqCst) > 0 {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
}
