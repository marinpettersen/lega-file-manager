//! Bagian sistem: galat, throttle progres, polling drive, tujuan terakhir dipakai, riwayat/instance tunggal, konfigurasi keamanan.

use std::sync::Arc;
use std::sync::atomic::Ordering;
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
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100)], 1);
    let p = DrivePoller::baru(sumber.clone(), em.clone());
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    assert_eq!(em.ambil("drives://changed").len(), 1, "daftar pertama dipancarkan");
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    assert_eq!(em.ambil("drives://changed").len(), 1, "tidak berubah, tidak dipancarkan");
    *sumber.daftar.lock().unwrap() = vec![drive_palsu('C', 100), drive_palsu('E', 5)];
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    let semua = em.ambil("drives://changed");
    assert_eq!(semua.len(), 2);
    assert_eq!(semua[1].as_array().unwrap().len(), 2);
    assert_eq!(p.terakhir().unwrap().len(), 2);
}

#[test]
fn r1_drive_dicolok_memicu_daftar_penuh_segera_dan_sisanya_dijarangkan() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100)], 0b100);
    let p = DrivePoller::baru(sumber.clone(), em);
    let jalan = |n: usize| {
        for _ in 0..n {
            p.tick();
            tunggu_diam(&p);
        }
    };
    jalan(1);
    assert_eq!(sumber.panggilan_daftar.load(Ordering::SeqCst), 1, "tick pertama membaca daftar penuh");
    jalan(4);
    assert_eq!(sumber.panggilan_daftar.load(Ordering::SeqCst), 1, "tick biasa hanya memeriksa daftar huruf drive (murah), bukan Recycle Bin");
    jalan(1);
    assert_eq!(sumber.panggilan_daftar.load(Ordering::SeqCst), 2, "tiap kelima kalinya daftar penuh dibaca ulang (ruang kosong dan isi Recycle Bin)");
    *sumber.topeng.lock().unwrap() = 0b1100; // drive dicolok
    jalan(1);
    assert_eq!(sumber.panggilan_daftar.load(Ordering::SeqCst), 3, "perubahan huruf drive memicu pembacaan penuh segera");
}

#[test]
fn r1_drive_macet_tidak_memblokir_perintah_lain_dan_polling_tidak_menumpuk() {
    let env = Lingkungan::baru();
    env.st.pasang_pohon(pohon_sintetis("Q:\\data", &[("a.txt", 1)]));
    let g = Gerbang::baru();
    *env.sumber.macet.lock().unwrap() = Some(g.clone());
    let p = env.st.drives.clone();
    let t0 = Instant::now();
    p.tick();
    g.tunggu_sampai();
    for _ in 0..10 {
        p.tick();
        assert!(!p.poll_sekali(), "selagi satu pembacaan macet, tidak ada yang baru dimulai");
    }
    assert!(t0.elapsed() < Duration::from_secs(5), "tick tidak boleh menunggu drive yang macet");
    assert_eq!(env.sumber.panggilan_daftar.load(Ordering::SeqCst), 1);
    assert_eq!(env.sumber.bersamaan_maks.load(Ordering::SeqCst), 1);
    // Perintah lain tetap lancar selagi drive macet.
    assert!(c::view_children(&env.st, "Q:\\data", None, "size", true).is_ok());
    assert!(c::top_files(&env.st, 0, None, None).is_ok());
    assert!(c::list_scans(&env.st).len() == 1);
    // Belum ada hasil di cache: perintah menunggu sebentar lalu menjawab dengan galat jelas, tidak menggantung.
    p.atur_tunggu(Duration::from_millis(150));
    assert_eq!(c::list_drives(&env.st).unwrap_err().kode, "drive_lambat");
    g.buka();
    tunggu_diam(&p);
    assert!(p.poll_sekali(), "setelah pembacaan macet selesai, polling berikutnya boleh jalan");
    tunggu_diam(&p);
}

#[test]
fn list_drives_mengembalikan_hasil_polling_terakhir_dari_cache() {
    let env = Lingkungan::baru();
    env.st.drives.poll_sekali();
    tunggu_diam(&env.st.drives);
    let d = c::list_drives(&env.st).unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].root.to_string_lossy(), "Q:\\");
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
    assert!(csp.contains("asset:") && csp.contains("http://asset.localhost"), "gambar/media/PDF lewat protokol aset");
    assert!(csp.contains("ipc:") && csp.contains("http://ipc.localhost"));
    assert!(!csp.contains('*'), "tanpa wildcard: {csp}");
    assert!(!csp.contains("unsafe-eval"));
    for arah in csp.split(';') {
        if arah.trim_start().starts_with("script-src") {
            assert!(!arah.contains("unsafe-inline"), "skrip inline tidak diizinkan di produksi: {arah}");
        }
    }
    for token in csp.split_whitespace().map(|t| t.trim_end_matches(';')).filter(|t| t.starts_with("http://") || t.starts_with("https://") || t.starts_with("ws")) {
        assert!(token == "http://asset.localhost" || token == "http://ipc.localhost", "host luar di CSP: {token}");
    }
    // Mode dev tetap bisa memuat Vite, tanpa host jauh.
    assert_eq!(conf["build"]["devUrl"], "http://localhost:1420");
    let dev = conf["app"]["security"]["devCsp"].as_str().expect("devCsp untuk Vite");
    assert!(dev.contains("ws://localhost:1420") && dev.contains("http://localhost:1420"));
    assert!(!dev.contains('*'));
    for token in dev.split_whitespace().map(|t| t.trim_end_matches(';')).filter(|t| t.contains("://") && !t.starts_with("asset:") && !t.starts_with("ipc:")) {
        assert!(token.contains("localhost"), "host luar di devCsp: {token}");
    }
    let aset = &conf["app"]["security"]["assetProtocol"];
    assert_eq!(aset["enable"], true);
    assert_eq!(aset["scope"], serde_json::json!([]), "lingkup aset dimulai kosong; file diizinkan satu per satu saat pratinjau");
}

#[test]
fn kapabilitas_hanya_core_default_tanpa_izin_berkas_atau_dialog_untuk_frontend() {
    let cap = json(include_str!("../../capabilities/default.json"));
    assert_eq!(cap["permissions"], serde_json::json!(["core:default"]));
    assert_eq!(cap["windows"], serde_json::json!(["main"]));
}

#[test]
fn manifes_mensyaratkan_rust_189_dan_fitur_aset_serta_plugin_resmi() {
    let kita = include_str!("../../Cargo.toml");
    assert!(kita.contains("rust-version = \"1.89\""));
    assert!(kita.contains("protocol-asset"));
    assert!(kita.contains("tauri-plugin-single-instance") && kita.contains("tauri-plugin-dialog"));
    let inti = include_str!("../../../crates/lega-core/Cargo.toml");
    assert!(inti.contains("rust-version = \"1.89\""));
}

#[allow(dead_code)]
fn _pakai(_: Arc<()>) {}
