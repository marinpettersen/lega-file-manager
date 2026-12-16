//! Skema URI `lega`: satu file per permintaan, diperiksa ulang tiap kali (menggantikan protokol aset Tauri).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lega_core::{OpItem, OpKind, OpStatus};

use super::palsu::*;
use crate::skema::{MAKS_POTONGAN, MAKS_UTUH, Pembatas, RentangTakTerpenuhi, Respons, dekode_persen, jawab_aman, ke_http, layani, layani_dengan, mime_dari, parse_range};

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn kode(p: &Path) -> String {
    // Seperti `convertFileSrc`: seluruh path dikodekan persen jadi satu segmen.
    let mut out = String::from("/");
    for b in p.to_string_lossy().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn header<'a>(r: &'a crate::skema::Respons, k: &str) -> Option<&'a str> {
    r.headers.iter().find(|(h, _)| h.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
}

fn berkas_foto(env: &Lingkungan, nama: &str, ukuran: usize) -> std::path::PathBuf {
    let mut isi = PNG.to_vec();
    isi.extend((0..ukuran.saturating_sub(PNG.len())).map(|i| (i % 251) as u8));
    env.file_isi(nama, &isi)
}

#[test]
fn r37_parse_range_menangani_awal_akhir_sufiks_dan_rentang_tak_terpenuhi() {
    assert_eq!(parse_range("bytes=0-9", 100), Ok(Some((0, 9))));
    assert_eq!(parse_range("bytes=90-", 100), Ok(Some((90, 99))));
    assert_eq!(parse_range("bytes=-10", 100), Ok(Some((90, 99))));
    assert_eq!(parse_range("bytes=50-5000", 100), Ok(Some((50, 99))), "akhir dijepit ke ukuran");
    assert_eq!(parse_range("bytes=100-", 100), Err(RentangTakTerpenuhi));
    assert_eq!(parse_range("bytes=9-3", 100), Ok(None), "akhir < awal: sintaks rusak, diabaikan (RFC 9110)");
    assert_eq!(parse_range("bytes=-0", 100), Err(RentangTakTerpenuhi));
    assert_eq!(parse_range("bytes=abc-", 100), Ok(None), "sintaks rusak diabaikan, bukan 416");
    assert_eq!(parse_range("bytes=", 100), Ok(None));
    assert_eq!(parse_range("bytes=-", 100), Ok(None));
    assert_eq!(parse_range("bytes=1-x", 100), Ok(None));
    assert_eq!(parse_range("bytes=0-1,5-6", 100), Ok(None), "banyak rentang: layani utuh");
    assert_eq!(parse_range("items=0-1", 100), Ok(None));
    assert_eq!(parse_range("bytes=0-", 0), Err(RentangTakTerpenuhi));
}

#[test]
fn r37_dekode_persen_dan_mime_hanya_untuk_jenis_yang_dikenal() {
    assert_eq!(dekode_persen("C%3A%5Cfoto%20%C3%A9.png").as_deref(), Some("C:\\foto é.png"));
    assert_eq!(dekode_persen("%ZZ"), None);
    assert_eq!(dekode_persen("%C3"), None, "UTF-8 rusak");
    assert_eq!(mime_dari(Path::new("a.PNG")), Some("image/png"));
    assert_eq!(mime_dari(Path::new("a.pdf")), Some("application/pdf"));
    assert_eq!(mime_dari(Path::new("a.mp4")), Some("video/mp4"));
    assert_eq!(mime_dari(Path::new("a.exe")), None);
    assert_eq!(mime_dari(Path::new("a")), None);
}

#[test]
fn r37_skema_melayani_file_utuh_dengan_mime_nosniff_dan_nama_yang_dikodekan() {
    let env = Lingkungan::baru();
    let f = berkas_foto(&env, "foto liburan é.png", 5000);
    env.pindai_tmp();
    let r = layani(&env.st, &kode(&f), None);
    assert_eq!(r.status, 200);
    assert_eq!(r.body.len(), 5000);
    assert_eq!(header(&r, "Content-Type"), Some("image/png"));
    assert_eq!(header(&r, "X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(header(&r, "Accept-Ranges"), Some("none"), "foto dilayani utuh, tanpa Range");
    assert_eq!(header(&r, "Content-Length"), Some("5000"));
}

#[test]
fn r37_skema_mendukung_range_dengan_potongan_terbatas() {
    let env = Lingkungan::baru();
    let f = berkas_foto(&env, "klip.mp4", 6 * 1024 * 1024);
    env.pindai_tmp();
    let asli = std::fs::read(&f).unwrap();
    let r = layani(&env.st, &kode(&f), Some("bytes=10-19"));
    assert_eq!(r.status, 206);
    assert_eq!(r.body, asli[10..20]);
    assert_eq!(header(&r, "Content-Range").map(String::from), Some(format!("bytes 10-19/{}", asli.len())));
    assert_eq!(header(&r, "Content-Type"), Some("video/mp4"));
    // Rentang terbuka dibatasi satu potongan, bukan seluruh 6 MiB.
    let r = layani(&env.st, &kode(&f), Some("bytes=0-"));
    assert_eq!(r.status, 206);
    assert_eq!(r.body.len() as u64, MAKS_POTONGAN);
    assert_eq!(r.body, asli[..MAKS_POTONGAN as usize]);
    // Sufiks.
    let r = layani(&env.st, &kode(&f), Some("bytes=-4"));
    assert_eq!(r.body, asli[asli.len() - 4..]);
    // Tak terpenuhi.
    let r = layani(&env.st, &kode(&f), Some("bytes=999999999-"));
    assert_eq!(r.status, 416);
    assert_eq!(header(&r, "Content-Range").map(String::from), Some(format!("bytes */{}", asli.len())));
}

#[test]
fn r37_skema_tidak_pernah_206_tanpa_range_foto_besar_413_dan_range_rusak_diabaikan() {
    let env = Lingkungan::baru();
    let foto = berkas_foto(&env, "besar.png", (MAKS_UTUH + 1024) as usize);
    let kecil = berkas_foto(&env, "kecil.png", 2000);
    let video = berkas_foto(&env, "klip.mp4", 3000);
    let video_besar = berkas_foto(&env, "besar.mp4", (MAKS_UTUH + 1024) as usize);
    env.pindai_tmp();
    // Foto/PDF di atas plafon: 413, bukan 206 terpotong.
    assert_eq!(layani(&env.st, &kode(&foto), None).status, 413);
    // Range pada foto diabaikan (hanya media yang butuh): tetap 200 utuh, dan Accept-Ranges none.
    let r = layani(&env.st, &kode(&kecil), Some("bytes=0-9"));
    assert_eq!((r.status, r.body.len()), (200, 2000));
    assert_eq!(header(&r, "Accept-Ranges"), Some("none"));
    assert_eq!(layani(&env.st, &kode(&foto), Some("bytes=0-9")).status, 413);
    // Media: Accept-Ranges bytes; Range rusak diabaikan -> 200 utuh bila muat.
    let r = layani(&env.st, &kode(&video), Some("bytes=abc-"));
    assert_eq!((r.status, r.body.len()), (200, 3000));
    assert_eq!(header(&r, "Accept-Ranges"), Some("bytes"));
    assert!(header(&r, "Content-Range").is_none());
    // Media besar: Range sah mulai (206 potongan pertama, pemutar bisa jalan); tanpa Range tidak ada 206 palsu.
    let r = layani(&env.st, &kode(&video_besar), Some("bytes=0-"));
    assert_eq!(r.status, 206);
    assert_eq!(r.body.len() as u64, MAKS_POTONGAN);
    assert_eq!(layani(&env.st, &kode(&video_besar), None).status, 413);
    assert_eq!(layani(&env.st, &kode(&video_besar), Some("bytes=zzz")).status, 413, "range rusak = tanpa range");
}

#[test]
fn r37_skema_permintaan_melebihi_slot_menunggu_giliran_dan_semuanya_berhasil() {
    let env = Lingkungan::baru();
    let f = berkas_foto(&env, "besar.png", 8 * 1024 * 1024);
    env.pindai_tmp();
    let pembatas = Arc::new(Pembatas::baru(2));
    let url = kode(&f);
    let st = env.st.clone();
    let pekerja: Vec<_> = (0..10)
        .map(|_| {
            let (p, st, url) = (pembatas.clone(), st.clone(), url.clone());
            std::thread::spawn(move || layani_dengan(&p, Duration::from_secs(30), &st, &url, None))
        })
        .collect();
    for h in pekerja {
        let r = h.join().unwrap();
        assert_eq!(r.status, 200, "semua permintaan harus berhasil, bukan 503");
        assert_eq!(r.body.len(), 8 * 1024 * 1024);
    }
    assert!(pembatas.puncak() <= 2, "tidak pernah lebih dari 2 pembacaan sekaligus: {}", pembatas.puncak());
}

#[test]
fn r37_skema_503_hanya_sesudah_menunggu_batas_dan_izin_dikembalikan() {
    let env = Lingkungan::baru();
    let f = berkas_foto(&env, "a.png", 100);
    env.pindai_tmp();
    let nol = Pembatas::baru(0);
    let t0 = Instant::now();
    assert_eq!(layani_dengan(&nol, Duration::from_millis(200), &env.st, &kode(&f), None).status, 503);
    assert!(t0.elapsed() >= Duration::from_millis(190), "menunggu dulu, bukan menolak seketika");
    let satu = Pembatas::baru(1);
    {
        let _izin = satu.ambil_tunggu(Duration::ZERO).unwrap();
        assert!(satu.ambil_tunggu(Duration::from_millis(30)).is_none());
    }
    assert_eq!(layani_dengan(&satu, Duration::from_millis(30), &env.st, &kode(&f), None).status, 200, "izin dikembalikan");
    // Panik tetap dijawab, dan respons yang tak bisa dibangun menjadi 500.
    assert_eq!(jawab_aman(|| panic!("panik uji")).status, 500);
    let rusak = Respons { status: 200, headers: vec![("Content-Type", "a\nb".to_string())], body: b"x".to_vec() };
    assert_eq!(ke_http(rusak).status().as_u16(), 500);
    let baik = Respons { status: 206, headers: vec![("Content-Type", "image/png".to_string())], body: b"x".to_vec() };
    assert_eq!(ke_http(baik).status().as_u16(), 206);
}

#[test]
fn r37_skema_menolak_path_di_luar_pohon_folder_jenis_asing_dan_alamat_rusak() {
    let env = Lingkungan::baru();
    berkas_foto(&env, "a.png", 100);
    let teks = env.file_isi("catatan.txt", b"halo");
    let folder = env.dir_uji("folder.png");
    env.pindai_tmp();
    let luar = berkas_foto(&env, "luar.png", 100); // dibuat sesudah pindai
    assert_eq!(layani(&env.st, &kode(&luar), None).status, 403, "bukan node pindaian dan tidak di Riwayat");
    assert_eq!(layani(&env.st, &kode(Path::new("C:\\Windows\\System32\\drivers\\etc\\hosts")), None).status, 403);
    assert_eq!(layani(&env.st, &kode(&teks), None).status, 415, "bukan jenis foto/PDF/media");
    assert_eq!(layani(&env.st, &kode(&folder), None).status, 403, "folder tidak dilayani");
    assert_eq!(layani(&env.st, "/%ZZ", None).status, 400);
    assert_eq!(layani(&env.st, "/relatif.png", None).status, 403);
}

#[test]
fn r37_skema_hanya_node_hidup_riwayat_saja_tidak_cukup() {
    let env = Lingkungan::baru();
    let a = berkas_foto(&env, "a.png", 100);
    let b = berkas_foto(&env, "lain/b.png", 100);
    env.pindai(&env.p("lain"));
    assert_eq!(layani(&env.st, &kode(&a), None).status, 403, "a.png tidak ada di pohon");
    let j = env.st.journal.as_ref().unwrap();
    let item = OpItem { from: env.p("asal/a.png"), to: Some(a.clone()), size: 100, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Move { dest: env.tmp.path().to_path_buf() }, std::slice::from_ref(&item)).unwrap();
    j.finish(id, vec![item], OpStatus::Selesai).unwrap();
    assert_eq!(layani(&env.st, &kode(&a), None).status, 403, "tercatat di Riwayat tetap bukan node pindaian (seperti preview)");
    assert_eq!(layani(&env.st, &kode(&b), None).status, 200);
    crate::commands::delete_items(&env.st, &[b.to_string_lossy().into_owned()]).unwrap();
    assert_eq!(layani(&env.st, &kode(&b), None).status, 403, "node yang sudah dihapus dari pohon");
}

#[test]
fn r37_skema_menolak_tautan_junction() {
    let env = Lingkungan::baru();
    berkas_foto(&env, "asli/a.png", 100);
    let j = {
        let l = env.p("tautan");
        let st = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&l).arg(env.p("asli")).output().unwrap();
        assert!(st.status.success());
        l
    };
    env.pindai_tmp();
    // Pohon tidak mengikuti junction, jadi path lewat junction bukan node pindaian: ditolak.
    assert_eq!(layani(&env.st, &kode(&j.join("a.png")), None).status, 403);
}

#[test]
fn r37_skema_tanpa_header_cors_dan_tidak_pernah_mengaku_utuh_bila_bacaan_kurang() {
    let env = Lingkungan::baru();
    let f = berkas_foto(&env, "a.png", 300);
    env.pindai_tmp();
    let r = layani(&env.st, &kode(&f), None);
    assert!(r.headers.iter().all(|(k, _)| !k.to_ascii_lowercase().starts_with("access-control")), "tanpa CORS dan tanpa wildcard");
    assert_eq!(r.body.len(), 300);
    // File menyusut sesudah pindai: Content-Length tidak boleh melebihi isi yang terkirim.
    std::fs::write(&f, &PNG[..8]).unwrap();
    let r = layani(&env.st, &kode(&f), Some("bytes=0-299"));
    assert_eq!(r.status, 200, "Range pada foto diabaikan; file yang menyusut dilayani apa adanya");
    assert_eq!(header(&r, "Content-Length"), Some(r.body.len().to_string().as_str()));
    assert_eq!(r.body.len(), 8);
}
