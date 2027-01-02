//! Bagian sistem: galat, throttle progres, polling drive, tujuan terakhir dipakai, riwayat/instance tunggal, konfigurasi keamanan.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::palsu::*;
use crate::commands as c;
use crate::drives::{DrivePoller, PEMILIK_GERBANG, RegistriBaca};
use crate::error::AppError;
use crate::events::GerbangProgres;
use crate::state::{GalatJurnal, buka_jurnal};
use crate::terakhir::Terakhir;

fn tunggu_diam(p: &DrivePoller) {
    let batas = Instant::now() + Duration::from_secs(10);
    // Hak baca dilepas sesaat sesudah hasilnya diterapkan.
    while p.sedang_berjalan() || p.registri().jumlah() > 0 {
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
    let p = DrivePoller::baru(sumber.clone(), em.clone(), RegistriBaca::baru());
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    let awal = em.ambil("drives://changed").len();
    assert!(awal >= 1);
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    assert_eq!(em.ambil("drives://changed").len(), awal, "tidak berubah, tidak dipancarkan");
    sumber.daftar.lock().unwrap().push(drive_palsu('E', 5));
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    let semua = em.ambil("drives://changed");
    assert!(semua.len() > awal);
    assert_eq!(semua.last().unwrap().as_array().unwrap().len(), 2);
    assert!(p.terakhir().unwrap().iter().all(|d| d.status == "siap"));
}

#[test]
fn r1_drive_dicolok_memicu_pembacaan_segera_dan_sisanya_dijarangkan() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100)], None);
    let p = DrivePoller::baru(sumber.clone(), em, RegistriBaca::baru());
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
fn r1_drive_macet_tidak_memblokir_perintah_lain_dan_daftar_langsung_menyebutnya_memeriksa() {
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
        assert!(!p.poll_sekali(), "selagi pembacaan drive itu belum kembali, tidak ada pembacaan baru untuknya");
    }
    assert!(t0.elapsed() < Duration::from_secs(5), "tick tidak boleh menunggu drive yang macet");
    assert_eq!(env.sumber.panggilan_drive('Q'), 1);
    assert!(lihat(&env.st, "Q:\\data", None, "size", true).is_ok());
    assert!(c::top_files(&env.st, 0, None, None).is_ok());
    assert!(c::list_scans(&env.st).len() == 1);
    // Daftar langsung memuat drive itu dengan status "memeriksa" (tidak terlewat, tidak menggantung, angka null).
    let d = c::list_drives(&env.st).unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].status, "memeriksa");
    assert_eq!((d[0].total, d[0].free), (None, None));
    g.buka();
    tunggu_diam(&p);
    assert_eq!(c::list_drives(&env.st).unwrap()[0].status, "siap");
    assert!(p.poll_sekali(), "setelah pembacaan selesai, polling berikutnya boleh jalan");
    tunggu_diam(&p);
}

#[test]
fn r1_drive_mati_tidak_menghabiskan_jatah_drive_sehat_dan_dilaporkan_tidak_tersedia_bukan_nol() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100), drive_palsu('E', 50), drive_palsu('F', 1), drive_palsu('G', 1)], None);
    let g = Gerbang::baru();
    for c in ['E', 'F', 'G'] {
        sumber.macet.lock().unwrap().insert(c, g.clone());
    }
    let reg = RegistriBaca::baru();
    let p = DrivePoller::baru(sumber.clone(), em, reg.clone());
    p.atur_batas_macet(Duration::from_millis(80));
    assert!(p.poll_sekali());
    let batas = Instant::now() + Duration::from_secs(10);
    while p.terakhir().unwrap().iter().find(|d| d.root.starts_with('C')).unwrap().status != "siap" {
        assert!(Instant::now() < batas, "C (sehat) harus tetap terbaca walau tiga drive lain mati");
        std::thread::sleep(Duration::from_millis(5));
    }
    // Hak baca dilepas sesaat SESUDAH hasilnya diterapkan, jadi ditunggu.
    tunggu_jumlah_baca(&reg, 3, "satu pembacaan tertahan per huruf yang mati");
    std::thread::sleep(Duration::from_millis(120));
    sumber.daftar.lock().unwrap()[0].free = 77;
    assert!(p.poll_sekali(), "C dibaca ulang walau E, F, G macet");
    let batas = Instant::now() + Duration::from_secs(10);
    loop {
        let d = p.terakhir().unwrap();
        let c = d.iter().find(|x| x.root.starts_with('C')).unwrap();
        if c.free == Some(77) {
            assert!(d.iter().filter(|x| x.status == "tidak_tersedia").count() == 3, "{d:?}");
            let e = d.iter().find(|x| x.root.starts_with('E')).unwrap();
            assert_eq!((e.total, e.free, e.recycle.clone()), (None, None, None), "tidak tersedia, bukan 0 (R-U5)");
            break;
        }
        assert!(Instant::now() < batas, "{d:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    for c in ['E', 'F', 'G'] {
        assert_eq!(sumber.panggilan_drive(c), 1, "pembacaan {c} tidak ditumpuk");
    }
    assert!(reg.jumlah() <= 26);
    g.buka();
    let batas = Instant::now() + Duration::from_secs(10);
    while reg.jumlah() > 0 {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(p.terakhir().unwrap().iter().all(|d| d.status == "siap"), "hasil terlambat dari insersi yang sama dipakai");
}

#[test]
fn r1_huruf_yang_dicabut_lalu_dipakai_ulang_tidak_menampilkan_hasil_insersi_lama() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 1)], None);
    let g = Gerbang::baru();
    sumber.macet.lock().unwrap().insert('C', g.clone());
    let reg = RegistriBaca::baru();
    let p = DrivePoller::baru(sumber.clone(), em, reg.clone());
    assert!(p.poll_sekali());
    g.tunggu_sampai(); // pembacaan insersi 1 menggantung, membawa free = 1
    // Dicabut.
    *sumber.topeng.lock().unwrap() = Some(0);
    p.poll_sekali();
    assert!(p.terakhir().unwrap().is_empty());
    // Huruf yang sama dipakai drive lain (free = 2) selagi pembacaan lama masih tertahan.
    sumber.macet.lock().unwrap().clear();
    sumber.daftar.lock().unwrap()[0].free = 2;
    *sumber.topeng.lock().unwrap() = None;
    assert!(!p.poll_sekali(), "huruf itu masih terkunci oleh pembacaan lama: tidak ada pembacaan baru");
    let d = p.terakhir().unwrap();
    assert_eq!(d[0].status, "tidak_tersedia", "terkunci sampai pembacaan lama kembali, bukan angka drive lama");
    assert_eq!(d[0].free, None);
    // Pembacaan lama kembali: hasilnya milik insersi sebelumnya, dibuang.
    g.buka();
    let batas = Instant::now() + Duration::from_secs(10);
    while reg.jumlah() > 0 {
        assert!(Instant::now() < batas);
        std::thread::sleep(Duration::from_millis(5));
    }
    let d = p.terakhir().unwrap();
    assert_ne!(d[0].status, "siap", "tidak boleh menampilkan hasil drive sebelumnya: {d:?}");
    assert_eq!(d[0].free, None);
    // Pembacaan berikutnya milik insersi baru.
    assert!(p.poll_sekali());
    tunggu_diam(&p);
    let d = p.terakhir().unwrap();
    assert_eq!((d[0].status, d[0].free), ("siap", Some(2)));
}

#[test]
fn ru5_drive_yang_macet_dibaca_gerbang_kapasitas_tidak_lagi_tampil_siap_dengan_angka_lama() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100)], None);
    let reg = RegistriBaca::baru();
    let p = DrivePoller::baru(sumber, em.clone(), reg.clone());
    assert!(p.poll_sekali());
    tunggu_jumlah_baca(&reg, 0, "pembacaan tidak selesai");
    assert_eq!(p.terakhir().unwrap()[0].status, "siap");
    // Gerbang kapasitas memegang huruf ini dan pembacaannya tidak kembali.
    let tiket = reg.coba('C', PEMILIK_GERBANG).expect("huruf bebas");
    assert!(!p.poll_sekali());
    assert_eq!(p.terakhir().unwrap()[0].status, "siap", "pembacaan gerbang yang masih muda tidak mengubah status");
    p.atur_batas_macet(Duration::ZERO); // berapa pun umurnya kini melewati batas
    assert!(!p.poll_sekali());
    let d = p.terakhir().unwrap();
    assert_eq!(d[0].status, "tidak_tersedia");
    assert_eq!((d[0].total, d[0].free, d[0].recycle.clone()), (None, None, None), "angka lama tidak boleh tertinggal (R-U5)");
    assert_eq!(em.ambil("drives://changed").last().unwrap()[0]["status"], "tidak_tersedia", "UI diberi tahu");
    // Pembacaan gerbang akhirnya kembali: pembacaan poller berikutnya memulihkan drive.
    drop(tiket);
    assert!(p.poll_sekali());
    tunggu_jumlah_baca(&reg, 0, "pembacaan tidak selesai");
    assert_eq!(p.terakhir().unwrap()[0].status, "siap");
}

fn tunggu_jumlah_baca(reg: &RegistriBaca, n: usize, pesan: &str) {
    let batas = Instant::now() + Duration::from_secs(10);
    while reg.jumlah() != n {
        assert!(Instant::now() < batas, "{pesan}: {}", reg.jumlah());
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn r1_pembacaan_drive_yang_panik_melepas_hurufnya_dan_drive_ditandai_tidak_tersedia() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 1)], None);
    sumber.panik.lock().unwrap().insert('C');
    let reg = RegistriBaca::baru();
    let p = DrivePoller::baru(sumber.clone(), em, reg.clone());
    assert!(p.poll_sekali());
    let batas = Instant::now() + Duration::from_secs(10);
    while reg.jumlah() > 0 || p.terakhir().unwrap()[0].status == "memeriksa" {
        assert!(Instant::now() < batas, "huruf harus dilepas walau pembacaan panik");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(p.terakhir().unwrap()[0].status, "tidak_tersedia");
    sumber.panik.lock().unwrap().clear();
    assert!(p.poll_sekali(), "huruf bebas, pembacaan baru bisa mulai");
    tunggu_diam(&p);
    assert_eq!(p.terakhir().unwrap()[0].status, "siap");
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
fn operasi_yang_ditolak_lebih_awal_tidak_menaikkan_epoch_dan_yang_berjalan_menaikkannya() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    env.st.pasang_pohon(pohon_sintetis("Q:\\Windows", &[("x.dll", 5)]));
    env.pindai_tmp();
    let e0 = env.st.epoch_sekarang();
    assert!(c::delete_items(&env.st, &["Z:\\tidak\\ada".to_string()]).is_err());
    assert!(c::delete_items(&env.st, &["Q:\\Windows\\x.dll".to_string()]).is_err());
    assert!(c::empty_recycle_bin(&env.st, "relatif", &lega_core::ops::delete::BinDiharapkan { volume: None, bytes: None, items: None }).is_err());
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



fn tg(p: &str) -> lega_core::ops::Target {
    lega_core::ops::Target { path: p.into(), size: 1, mtime: 0 }
}

#[test]
fn r28a_gerbang_kapasitas_hanya_membaca_drive_target_dan_menolak_bila_lambat_atau_tak_terbaca() {
    use crate::fileops::baca_drive_target;
    use lega_core::ops::OpError;
    let dipanggil = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let d2 = dipanggil.clone();
    let baca: crate::fileops::PembacaDrive = Arc::new(move |r: &std::path::Path| {
        d2.lock().unwrap().push(r.to_string_lossy().into_owned());
        Some(drive_palsu('Q', 1))
    });
    let reg = RegistriBaca::baru();
    let hasil = baca_drive_target(&[tg("Q:\\a\\x.bin"), tg("q:\\b\\y.bin")], baca, Duration::from_secs(5), &reg, Duration::from_secs(3)).unwrap();
    assert_eq!(hasil.len(), 1);
    assert_eq!(*dipanggil.lock().unwrap(), vec!["Q:\\".to_string()], "drive lain tidak dibaca");
    tunggu_jumlah_baca(&reg, 0, "hak baca dilepas setelah selesai");

    // Drive yang menggantung: ditolak dengan pesan jelas dalam batas waktu.
    let g = Gerbang::baru();
    let g2 = g.clone();
    let macet: crate::fileops::PembacaDrive = Arc::new(move |_| {
        g2.tahan();
        None
    });
    let t0 = Instant::now();
    let e = baca_drive_target(&[tg("R:\\a.bin")], macet, Duration::from_millis(150), &reg, Duration::from_secs(3)).unwrap_err();
    assert!(t0.elapsed() < Duration::from_secs(5));
    assert!(e.to_string().contains("tidak menjawab") && e.to_string().contains("Tidak ada yang dihapus"), "{e}");
    g.buka();

    // Info tak terbaca: ditolak, tidak lanjut tanpa pemeriksaan kapasitas (R-28a).
    let kosong: crate::fileops::PembacaDrive = Arc::new(|_| None);
    match baca_drive_target(&[tg("Q:\\a.bin")], kosong, Duration::from_secs(5), &RegistriBaca::baru(), Duration::from_secs(3)).unwrap_err() {
        OpError::TidakBerlaku(m) => assert!(m.contains("tidak bisa dibaca") && m.contains("Tidak ada yang dihapus"), "{m}"),
        lain => panic!("harusnya ditolak: {lain}"),
    }
}

#[test]
fn r28a_huruf_dengan_pembacaan_macet_ditolak_seketika_menyebut_drive_dan_drive_lain_tidak_terpengaruh() {
    use crate::fileops::baca_drive_target;
    let reg = RegistriBaca::baru();
    let baca: crate::fileops::PembacaDrive = Arc::new(|_| Some(drive_palsu('Q', 1)));
    // Pembacaan lama milik R yang tak kunjung kembali.
    let _tahan = reg.coba('R', 1).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    let t0 = Instant::now();
    let e = baca_drive_target(&[tg("R:\\b.bin")], baca.clone(), Duration::from_secs(30), &reg, Duration::from_millis(100)).unwrap_err();
    assert!(t0.elapsed() < Duration::from_secs(2), "ditolak seketika");
    let m = e.to_string();
    assert!(m.contains("R:\\") && m.contains("Tidak ada yang dihapus"), "{m}");
    // Drive lain tetap bisa.
    assert!(baca_drive_target(&[tg("Q:\\a.bin")], baca.clone(), Duration::from_secs(5), &reg, Duration::from_millis(100)).is_ok());
    // Pembacaan lama yang masih muda ditunggu sampai selesai (poller sedang membaca), lalu pembacaan baru dimulai.
    let reg2 = RegistriBaca::baru();
    let t = reg2.coba('Q', 1).unwrap();
    let pelepas = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(t);
    });
    assert!(baca_drive_target(&[tg("Q:\\a.bin")], baca, Duration::from_secs(5), &reg2, Duration::from_secs(3)).is_ok());
    pelepas.join().unwrap();
    // Pembacaan gerbang yang panik melepas hurufnya.
    let panik: crate::fileops::PembacaDrive = Arc::new(|_| panic!("panik uji"));
    assert!(baca_drive_target(&[tg("S:\\a.bin")], panik, Duration::from_secs(5), &reg2, Duration::from_secs(3)).is_err());
    let batas = Instant::now() + Duration::from_secs(5);
    while reg2.jumlah() > 0 {
        assert!(Instant::now() < batas, "huruf harus dilepas walau pembacaan panik");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn r31a_baca_ulang_satu_drive_menunggu_jawaban_drive_itu() {
    let em = PemancarPalsu::baru();
    let sumber = SumberPalsu::baru(vec![drive_palsu('C', 100), drive_palsu('D', 50)], None);
    let p = DrivePoller::baru(sumber.clone(), em, RegistriBaca::baru());
    p.atur_tunggu(Duration::from_secs(20));
    p.poll_sekali();
    tunggu_diam(&p);
    let g = Gerbang::baru();
    sumber.macet.lock().unwrap().insert('C', g.clone());
    sumber.daftar.lock().unwrap()[0].free = 7;
    let ini = p.clone();
    let pekerja = std::thread::spawn(move || ini.segarkan_drive('c').unwrap());
    g.tunggu_sampai();
    // D sudah menjawab; hasil belum boleh kembali sebelum C.
    std::thread::sleep(Duration::from_millis(200));
    assert!(!pekerja.is_finished(), "jangan kembali hanya karena drive lain menjawab");
    g.buka();
    let c = pekerja.join().unwrap().into_iter().find(|d| d.root.starts_with('C')).unwrap();
    assert_eq!(c.free, Some(7));
}

