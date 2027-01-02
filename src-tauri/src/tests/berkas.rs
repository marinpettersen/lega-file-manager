//! Operasi berkas lewat perintah: hapus, karantina, pindah, kosongkan, riwayat, urungkan.
//! `Berkas` palsu menggantikan Recycle Bin dan karantina; pindah nyata hanya di folder sementara test.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use lega_core::ops::delete::BinDiharapkan;
use lega_core::ops::{OpError, SkipReason};
use lega_core::{OpItem, OpKind, OpStatus};

use super::palsu::*;
use crate::commands as c;
use crate::dto::DestDto;
use crate::fileops::HasilKosong;

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn bytes_root(env: &Lingkungan, root: &std::path::Path) -> u64 {
    c::list_scans(&env.st).into_iter().find(|x| x.root == s(root)).unwrap().bytes
}

#[test]
fn r28_hapus_meneruskan_target_dari_pindaian_dan_melaporkan_hasil() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 100);
    let b = env.file("map/b.bin", 40);
    env.pindai_tmp();
    let r = c::delete_items(&env.st, &[s(&a), s(&b)]).unwrap();
    assert_eq!(r.done.len(), 2);
    assert_eq!(r.bytes, 140);
    assert_eq!(env.berkas.jumlah("recycle"), 1);
    let t = env.berkas.target_terakhir.lock().unwrap().clone();
    assert_eq!(t.len(), 2);
    assert!(t.iter().any(|x| x.path == a && x.size == 100));
    assert!(t.iter().any(|x| x.path == b && x.size == 40));
    assert_eq!(bytes_root(&env, env.tmp.path()), 0, "total di pohon langsung turun tanpa pindai ulang (R-30)");
}

#[test]
fn r30_hapus_sebagian_gagal_hanya_menghapus_dari_pohon_item_yang_benar_benar_hilang() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 100);
    let b = env.file("b.bin", 40);
    env.pindai_tmp();
    let b_lokal = b.clone();
    *env.berkas.recycle_fn.lock().unwrap() = Some(Arc::new(move |t| {
        let mut rep = semua_berhasil(&t[..0]);
        for x in t {
            if x.path == b_lokal {
                rep.skipped.push((x.path.clone(), SkipReason::SedangDipakai("kode 32".into())));
            } else {
                rep.done.push(OpItem { from: x.path.clone(), to: None, size: x.size, ok: true, error: None, dipulihkan: None });
                rep.bytes += x.size;
            }
        }
        Ok(rep)
    }));
    let r = c::delete_items(&env.st, &[s(&a), s(&b)]).unwrap();
    assert_eq!(r.done.len(), 1);
    assert_eq!(r.skipped.len(), 1);
    assert_eq!(r.skipped[0].kode, "dipakai");
    assert!(!r.skipped[0].pesan.is_empty());
    assert_eq!(bytes_root(&env, env.tmp.path()), 40, "yang gagal tetap dihitung");
    assert!(env.st.resolve_targets(&[s(&b)]).is_ok(), "node yang gagal dihapus tetap hidup di pohon");
    assert!(env.st.resolve_targets(&[s(&a)]).is_err());
}

#[test]
fn r27_pindah_folder_sebagian_menandai_pohon_perlu_pindai_ulang_dan_tidak_menghapus_node() {
    let env = Lingkungan::baru();
    env.file("folder/a.bin", 10);
    let tertinggal = env.file("folder/tautan.bin", 5);
    env.file("lain.bin", 7);
    let tujuan = env.p("tujuan");
    std::fs::create_dir_all(&tujuan).unwrap();
    env.pindai_tmp();
    let folder = env.p("folder");
    let (f2, t2) = (folder.clone(), tertinggal.clone());
    *env.berkas.pindah_fn.lock().unwrap() = Some(Arc::new(move |_| {
        let mut rep = semua_berhasil(&[]);
        rep.done.push(OpItem { from: f2.clone(), to: Some(PathBuf::from("x")), size: 10, ok: true, error: None, dipulihkan: None });
        rep.skipped.push((t2.clone(), SkipReason::Gagal("Tautan tidak dipindahkan".into())));
        Ok(rep)
    }));
    let r = c::move_items(&env.st, &[s(&folder)], DestDto::Ada { path: s(&tujuan) }).unwrap();
    assert_eq!(r.perlu_pindai_ulang, vec![s(env.tmp.path())]);
    let info = c::list_scans(&env.st).into_iter().next().unwrap();
    assert!(info.perlu_pindai_ulang);
    assert_eq!(info.bytes, 22, "folder yang sebagian tertinggal tidak dikurangi dari total: akurasinya lewat pindai ulang");
    assert!(env.st.resolve_targets(&[s(&folder)]).is_ok());
}

#[test]
fn r27_pindah_menandai_pohon_tujuan_perlu_pindai_ulang_dan_mencatat_tujuan_terakhir() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    let tujuan = env.p("tujuan");
    std::fs::create_dir_all(&tujuan).unwrap();
    env.pindai_tmp();
    let r = c::move_items(&env.st, &[s(&a)], DestDto::Ada { path: s(&tujuan) }).unwrap();
    assert_eq!(r.done.len(), 1);
    // Pohon itu memuat tujuan, yang kini berisi item yang tidak ada di pohon.
    assert!(c::list_scans(&env.st)[0].perlu_pindai_ulang);
    assert_eq!(c::recent_destinations(&env.st), vec![s(&tujuan)]);
}

#[test]
fn ac13_ac14_pindah_nyata_di_folder_uji_melewati_file_yang_berubah_sejak_dipindai() {
    let env = Lingkungan::baru();
    let utuh = env.file("utuh.bin", 10);
    let berubah = env.file("berubah.bin", 10);
    let tujuan = env.p("tujuan");
    std::fs::create_dir_all(&tujuan).unwrap();
    env.pindai_tmp();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&berubah, vec![b'z'; 99]).unwrap();
    env.berkas.pindah_nyata.store(true, Ordering::SeqCst);
    let r = c::move_items(&env.st, &[s(&utuh), s(&berubah)], DestDto::Ada { path: s(&tujuan) }).unwrap();
    assert_eq!(r.done.len(), 1);
    assert_eq!(r.skipped.len(), 1);
    assert_eq!(r.skipped[0].kode, "berubah");
    assert!(berubah.exists(), "file yang berubah tidak disentuh");
    assert!(tujuan.join("utuh.bin").exists());
    assert!(!utuh.exists());
    assert!(r.op_id > 0);
    assert!(env.st.journal.as_ref().unwrap().get(r.op_id).unwrap().is_some(), "riwayat ditulis oleh lega-core");
}

#[test]
fn hanya_satu_operasi_berkas_sekali_jalan_dan_kunci_dilepas_sesudahnya() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    let b = env.file("b.bin", 10);
    env.pindai_tmp();
    let g = Gerbang::baru();
    let g2 = g.clone();
    *env.berkas.recycle_fn.lock().unwrap() = Some(Arc::new(move |t| {
        g2.tahan();
        Ok(semua_berhasil(t))
    }));
    let st = env.st.clone();
    let pa = s(&a);
    let pekerja = std::thread::spawn(move || c::delete_items(&st, &[pa]));
    g.tunggu_sampai();
    for e in [
        c::delete_items(&env.st, &[s(&b)]).unwrap_err(),
        c::quarantine_items(&env.st, &[s(&b)]).unwrap_err(),
        c::move_items(&env.st, &[s(&b)], DestDto::Ada { path: s(env.tmp.path()) }).unwrap_err(),
        c::empty_recycle_bin(&env.st, "Q:\\", &harap_q()).unwrap_err(),
        c::empty_quarantine(&env.st, 1, "").unwrap_err(),
        c::undo(&env.st, Some(1)).unwrap_err(),
    ] {
        assert_eq!(e.kode, "operasi_berjalan");
        assert!(e.pesan.contains("sedang berjalan"), "{}", e.pesan);
    }
    assert_eq!(env.berkas.jumlah("karantina") + env.berkas.jumlah("pindah") + env.berkas.jumlah("kosongkan_bin"), 0);
    g.buka();
    assert!(pekerja.join().unwrap().is_ok());
    *env.berkas.recycle_fn.lock().unwrap() = None;
    assert!(c::delete_items(&env.st, &[s(&b)]).is_ok(), "kunci harus lepas setelah operasi selesai");
}

#[test]
fn kunci_operasi_dilepas_walau_lega_core_panik() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    let b = env.file("b.bin", 10);
    env.pindai_tmp();
    *env.berkas.recycle_fn.lock().unwrap() = Some(Arc::new(|_| panic!("panik uji")));
    let st = env.st.clone();
    let pa = s(&a);
    let hasil = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c::delete_items(&st, &[pa])));
    assert!(hasil.is_err());
    *env.berkas.recycle_fn.lock().unwrap() = None;
    assert!(c::delete_items(&env.st, &[s(&b)]).is_ok());
}

#[test]
fn r33_semua_operasi_berkas_ditolak_bila_riwayat_tidak_bisa_dibuka_tetapi_pindai_dan_tampilan_tetap_jalan() {
    let env = Lingkungan::tanpa_jurnal();
    let a = env.file("a.bin", 10);
    c::start_scan(&env.st, &s(env.tmp.path())).unwrap();
    env.em.tunggu("scan://done");
    assert!(lihat(&env.st, &s(env.tmp.path()), None, "size", true).is_ok());
    assert!(c::top_files(&env.st, 0, None, None).is_ok());
    assert!(!c::app_status(&env.st).riwayat_tersedia);
    let tujuan = DestDto::Ada { path: s(env.tmp.path()) };
    for e in [
        c::delete_items(&env.st, &[s(&a)]).unwrap_err(),
        c::quarantine_items(&env.st, &[s(&a)]).unwrap_err(),
        c::move_items(&env.st, &[s(&a)], tujuan).unwrap_err(),
        c::empty_recycle_bin(&env.st, "Q:\\", &harap_q()).unwrap_err(),
        c::empty_quarantine(&env.st, 1, "").unwrap_err(),
        c::undo(&env.st, None).unwrap_err(),
        c::history(&env.st, 0, 10).unwrap_err(),
    ] {
        assert_eq!(e.kode, "riwayat_tidak_tersedia");
        assert!(e.pesan.contains("Riwayat"), "{}", e.pesan);
    }
    assert!(env.berkas.semua().is_empty());
}

#[test]
fn ac17_karantina_meneruskan_target_dan_memperbarui_pohon() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 100);
    env.pindai_tmp();
    let r = c::quarantine_items(&env.st, &[s(&a)]).unwrap();
    assert_eq!(r.done.len(), 1);
    assert_eq!(env.berkas.jumlah("karantina"), 1);
    assert_eq!(bytes_root(&env, env.tmp.path()), 0);
}

#[test]
fn ac17b_pengosongan_recycle_bin_mengembalikan_selisih_ruang_atau_tidak_diketahui_bukan_nol() {
    let env = Lingkungan::baru();
    let r = c::empty_recycle_bin(&env.st, "Q:\\", &harap_q()).unwrap();
    assert_eq!(r.freed, Some(1234));
    assert_eq!(env.berkas.jumlah("kosongkan_bin"), 1);

    *env.berkas.hasil_kosong_bin.lock().unwrap() =
        Ok(HasilKosong { freed: None, bytes: None, peringatan: Some("Recycle Bin sudah dikosongkan, tetapi ruang kosong drive tidak bisa diukur".into()) });
    let r = c::empty_recycle_bin(&env.st, "q:\\", &harap_q()).unwrap();
    assert_eq!(r.freed, None);
    let json = serde_json::to_value(&r).unwrap();
    assert!(json["freed"].is_null(), "tidak diketahui harus null, bukan 0 (R-U5)");
    assert!(json["peringatan"].as_str().unwrap().contains("tidak bisa diukur"));

    // Bukan root drive: ditolak sebelum menyentuh apa pun.
    let sebelum = env.berkas.jumlah("kosongkan_bin");
    for buruk in ["C:\\Users", "C:\\Windows\\Temp", "relatif", "", "\\\\server\\share\\x"] {
        assert_eq!(c::empty_recycle_bin(&env.st, buruk, &harap_q()).unwrap_err().kode, "path_tidak_valid", "{buruk:?}");
    }
    assert_eq!(env.berkas.jumlah("kosongkan_bin"), sebelum);
}

#[test]
fn r31_kosongkan_karantina_melaporkan_byte_dan_ruang_yang_diukur() {
    let env = Lingkungan::baru();
    let a = env.file("q/.lega-karantina/w/a.bin", 10);
    let j = env.st.journal.as_ref().unwrap();
    let item = OpItem { from: env.p("q/a.bin"), to: Some(a), size: 10, ok: true, error: None, dipulihkan: None };
    let kar = j.begin(OpKind::Karantina { root: env.p("q/.lega-karantina/w") }, std::slice::from_ref(&item)).unwrap();
    j.finish(kar, vec![item], OpStatus::Selesai).unwrap();
    let sidik = c::operation_contents(&env.st, kar, 1).unwrap().sidik;
    let r = c::empty_quarantine(&env.st, kar, &sidik).unwrap();
    assert_eq!(r.freed, Some(55));
    assert_eq!(r.bytes, Some(60));
    // Jenis galat lega-core dipertahankan sampai ke `kode` (dulu `clone_hasil` palsu meratakan semuanya jadi `os`).
    for (galat, kode) in [
        (GalatPalsu::TidakBisaDiurungkan("Karantina sudah dikosongkan".into()), "tidak_bisa_diurungkan"),
        (GalatPalsu::TidakBerlaku("Entri ini bukan karantina".into()), "tidak_berlaku"),
        (GalatPalsu::Os("Windows menolak".into()), "os"),
    ] {
        *env.berkas.hasil_kosong_karantina.lock().unwrap() = Err(galat);
        let e = c::empty_quarantine(&env.st, kar, &sidik).unwrap_err();
        assert_eq!(e.kode, kode, "galat dari lega-core diterjemahkan menjadi {{ kode, pesan }}");
    }
    *env.berkas.hasil_urungkan.lock().unwrap() = Some(Err(GalatPalsu::TidakBisaDiurungkan("Recycle Bin sudah dikosongkan".into())));
    let id = tambah_entri(&env, OpKind::Recycle, "Q:\\data\\a.txt", true, OpStatus::Selesai);
    assert_eq!(c::undo(&env.st, Some(id)).unwrap_err().kode, "tidak_bisa_diurungkan");
}

fn tambah_entri(env: &Lingkungan, kind: OpKind, from: &str, ok: bool, status: OpStatus) -> u64 {
    let j = env.st.journal.as_ref().unwrap();
    let item = OpItem { from: PathBuf::from(from), to: None, size: 5, ok, error: None, dipulihkan: None };
    let id = j.begin(kind, std::slice::from_ref(&item)).unwrap();
    let mut akhir = item;
    akhir.ok = ok;
    j.finish(id, vec![akhir], status).unwrap();
    id
}

#[test]
fn r35_urungkan_tanpa_id_memilih_entri_terbaru_yang_masih_bisa_diurungkan() {
    let env = Lingkungan::baru();
    let a = tambah_entri(&env, OpKind::Recycle, "Q:\\data\\a.txt", true, OpStatus::Selesai);
    let b = tambah_entri(&env, OpKind::Recycle, "Q:\\data\\b.txt", true, OpStatus::Selesai);
    tambah_entri(&env, OpKind::Recycle, "Q:\\data\\c.txt", true, OpStatus::Diurungkan);
    tambah_entri(&env, OpKind::Recycle, "Q:\\data\\d.txt", true, OpStatus::TidakBisaDiurungkan { alasan: "Recycle Bin sudah dikosongkan".into() });
    c::undo(&env.st, None).unwrap();
    assert_eq!(*env.berkas.id_urungkan.lock().unwrap(), vec![b], "entri terbaru yang Selesai, bukan yang sudah diurungkan atau tidak bisa");
    // Setelah b diurungkan (di sini: ditandai manual), berikutnya a.
    env.st.journal.as_ref().unwrap().set_status(b, OpStatus::Diurungkan).unwrap();
    c::undo(&env.st, None).unwrap();
    assert_eq!(env.berkas.id_urungkan.lock().unwrap().last(), Some(&a));
    env.st.journal.as_ref().unwrap().set_status(a, OpStatus::Diurungkan).unwrap();
    assert_eq!(c::undo(&env.st, None).unwrap_err().kode, "tidak_ada_yang_diurungkan");
}

#[test]
fn r34_ac19_urungkan_menandai_pohon_yang_memuat_path_pulih_perlu_pindai_ulang() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    env.pindai_tmp();
    let id = tambah_entri(&env, OpKind::Recycle, &s(&a), true, OpStatus::Selesai);
    assert!(!c::list_scans(&env.st)[0].perlu_pindai_ulang);
    let pulih = a.clone();
    *env.berkas.hasil_urungkan.lock().unwrap() = Some(Ok(lega_core::ops::OpReport {
        op_id: id,
        done: vec![OpItem { from: PathBuf::from("id"), to: Some(pulih), size: 10, ok: true, error: None, dipulihkan: None }],
        ..Default::default()
    }));
    let r = c::undo(&env.st, Some(id)).unwrap();
    assert_eq!(r.done.len(), 1);
    assert_eq!(r.perlu_pindai_ulang, vec![s(env.tmp.path())]);
    assert!(c::list_scans(&env.st)[0].perlu_pindai_ulang);
}

#[test]
fn riwayat_dibatasi_per_halaman_dengan_total_dan_urutan_terbaru_dulu() {
    let env = Lingkungan::baru();
    for i in 0..7 {
        tambah_entri(&env, OpKind::Recycle, &format!("Q:\\data\\f{i}.txt"), true, OpStatus::Selesai);
    }
    let h = c::history(&env.st, 0, 3).unwrap();
    assert_eq!(h.total, 7);
    assert_eq!(h.items.len(), 3);
    assert_eq!(h.items[0].id, 7);
    let h2 = c::history(&env.st, 6, 3).unwrap();
    assert_eq!(h2.items.len(), 1);
    assert_eq!(h2.items[0].id, 1);
    assert_eq!(h.items[0].status, "selesai");
    assert!(h.items[0].bisa_diurungkan);
    assert_eq!(h.items[0].jenis, "recycle");
    assert_eq!(h.items[0].item_total, 1);
    let rinci = c::history_items(&env.st, 7, 0, 10).unwrap();
    assert_eq!(rinci.total, 1);
    assert_eq!(rinci.items[0].from, "Q:\\data\\f6.txt");
    assert_eq!(c::history_items(&env.st, 99, 0, 10).unwrap_err().kode, "entri_tidak_ada");
}

#[test]
fn r26_plan_move_memakai_target_dari_pindaian_dan_menolak_path_tak_dikenal() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    let tujuan = env.p("tujuan");
    std::fs::create_dir_all(&tujuan).unwrap();
    env.pindai_tmp();
    let rencana = c::plan_move(&env.st, &[s(&a)], DestDto::Ada { path: s(&tujuan) }).unwrap();
    assert_eq!(rencana.instant, 1);
    assert_eq!(rencana.copy, 0);
    assert!(rencana.blocked.is_none());
    assert_eq!(c::plan_move(&env.st, &["Z:\\x\\y.bin".to_string()], DestDto::Ada { path: s(&tujuan) }).unwrap_err().kode, "path_tidak_dipindai");
    assert!(env.berkas.semua().is_empty(), "rencana hanya membaca");
}

#[test]
fn pemindahan_dapat_dibatalkan_dan_bendera_sampai_ke_lega_core() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 10);
    let tujuan = env.p("tujuan");
    std::fs::create_dir_all(&tujuan).unwrap();
    env.pindai_tmp();
    assert!(!c::cancel_move(&env.st), "tidak ada pemindahan yang berjalan");
    let g = Gerbang::baru();
    let g2 = g.clone();
    *env.berkas.pindah_fn.lock().unwrap() = Some(Arc::new(move |_| {
        g2.tahan();
        Ok(semua_berhasil(&[]))
    }));
    let st = env.st.clone();
    let (pa, pt) = (s(&a), s(&tujuan));
    let pekerja = std::thread::spawn(move || c::move_items(&st, &[pa], DestDto::Ada { path: pt }));
    g.tunggu_sampai();
    assert!(c::cancel_move(&env.st));
    g.buka();
    pekerja.join().unwrap().unwrap();
    assert!(env.berkas.cancel_terlihat.load(Ordering::SeqCst), "bendera batal harus sampai ke move_items");
    assert!(!c::cancel_move(&env.st));
}

#[test]
fn r23_tujuan_terakhir_dipakai_maksimal_lima_terbaru_dulu_tanpa_dobel_dan_hanya_bila_berhasil() {
    let env = Lingkungan::baru();
    let berkas: Vec<PathBuf> = (0..10).map(|i| env.file(&format!("a{i}.bin"), 1)).collect();
    env.pindai_tmp();
    let dirs: Vec<PathBuf> = (0..7).map(|i| env.p(&format!("t{i}"))).collect();
    for d in &dirs {
        std::fs::create_dir_all(d).unwrap();
    }
    for (i, d) in dirs.iter().enumerate() {
        c::move_items(&env.st, &[s(&berkas[i])], DestDto::Ada { path: s(d) }).unwrap();
    }
    let daftar = c::recent_destinations(&env.st);
    assert_eq!(daftar.len(), 5);
    assert_eq!(daftar[0], s(&dirs[6]));
    assert_eq!(daftar[4], s(&dirs[2]));
    // Memakai tujuan lama dengan huruf besar-kecil berbeda: naik ke atas tanpa dobel.
    c::move_items(&env.st, &[s(&berkas[7])], DestDto::Ada { path: s(&dirs[3]).to_uppercase() }).unwrap();
    let daftar = c::recent_destinations(&env.st);
    assert_eq!(daftar.len(), 5);
    assert_eq!(daftar[0].to_lowercase(), s(&dirs[3]).to_lowercase());
    assert_eq!(daftar.iter().filter(|x| x.to_lowercase() == s(&dirs[3]).to_lowercase()).count(), 1);
    // Pindah yang tidak memindahkan apa pun tidak mengubah daftar.
    *env.berkas.pindah_fn.lock().unwrap() = Some(Arc::new(|_| Ok(lega_core::ops::OpReport::default())));
    c::move_items(&env.st, &[s(&berkas[8])], DestDto::Ada { path: s(&dirs[0]) }).unwrap();
    assert_eq!(c::recent_destinations(&env.st), daftar);
    // Folder baru: yang dicatat adalah folder jadinya.
    *env.berkas.pindah_fn.lock().unwrap() = None;
    c::move_items(&env.st, &[s(&berkas[8])], DestDto::Baru { induk: s(&dirs[1]), nama: "baru".into() }).unwrap();
    assert_eq!(c::recent_destinations(&env.st)[0], s(&dirs[1].join("baru")));
}

#[test]
fn ac17b_hasil_pengosongan_lega_core_diterjemahkan_tanpa_menjadikan_tak_terukur_sebagai_nol() {
    use crate::fileops::terjemahkan_kosong;
    let ok = terjemahkan_kosong(Ok(777)).unwrap();
    assert_eq!((ok.freed, ok.peringatan), (Some(777), None));
    let m = "Recycle Bin sudah dikosongkan, tetapi ruang kosong drive tidak bisa diukur";
    let tak_terukur = terjemahkan_kosong(Err(OpError::SudahKosong(m.into()))).unwrap();
    assert_eq!(tak_terukur.freed, None);
    assert_eq!(tak_terukur.peringatan.as_deref(), Some(m));
    // Varian bertipe, bukan awalan teks: Os dengan teks yang sama tetap galat.
    assert!(terjemahkan_kosong(Err(OpError::Os(m.into()))).is_err());
    // Kegagalan lain tetap galat.
    assert!(terjemahkan_kosong(Err(OpError::Os("Windows menolak mengosongkan".into()))).is_err());
    assert!(terjemahkan_kosong(Err(OpError::TidakBerlaku("x".into()))).is_err());
}

#[test]
fn r5_progres_pindah_selalu_mengirim_panggilan_akhir_walau_dibatasi_100_ms() {
    let env = Lingkungan::baru();
    let a = env.file("a.bin", 1);
    let tujuan = env.p("tujuan");
    std::fs::create_dir_all(&tujuan).unwrap();
    env.pindai_tmp();
    *env.berkas.progres_palsu.lock().unwrap() = vec![(1, 5), (2, 5), (3, 5), (4, 5)];
    c::move_items(&env.st, &[s(&a)], DestDto::Ada { path: s(&tujuan) }).unwrap();
    let p = env.em.ambil("move://progress");
    assert_eq!(p.first().unwrap()["selesai"], 1);
    assert_eq!((p.last().unwrap()["selesai"].as_u64(), p.last().unwrap()["total"].as_u64()), (Some(1), Some(1)), "panggilan akhir (selesai == total) tidak boleh ikut dibuang pembatas");
    assert_eq!(p.len(), 2, "yang di tengah dibatasi: {p:?}");
    assert!(p.iter().all(|x| x["item_selesai"].is_u64() && x["item_total"].is_u64()), "jumlah item ikut dikirim: {p:?}");
}

/// Cocok dengan `info_bin` bawaan `BerkasPalsu`.
fn harap_q() -> BinDiharapkan {
    BinDiharapkan { volume: Some("vol-Q".into()), bytes: Some(0), items: Some(0) }
}

#[test]
fn r31a_bin_yang_berbeda_dari_dialog_ditolak_sebelum_dikosongkan() {
    let env = Lingkungan::baru();
    let mut lain = drive_palsu('Q', 100);
    lain.volume = Some("flashdisk-lain".into());
    let mut tambah = drive_palsu('Q', 100);
    tambah.recycle.items = 1;
    for info in [Some(lain), Some(tambah), None] {
        *env.berkas.info_bin.lock().unwrap() = info;
        let e = c::empty_recycle_bin(&env.st, "Q:\\", &harap_q()).unwrap_err();
        assert_eq!(e.kode, "isi_berubah");
    }
    assert_eq!(env.berkas.jumlah("kosongkan_bin"), 0, "tidak ada yang dikosongkan");
}

#[test]
fn r31_karantina_yang_berubah_sejak_dialog_ditolak_sebelum_dikosongkan() {
    let env = Lingkungan::baru();
    let a = env.file("q/.lega-karantina/w/a.bin", 10);
    let b = env.file("q/.lega-karantina/w/b.bin", 20);
    let j = env.st.journal.as_ref().unwrap();
    let item = |to: &PathBuf, size| OpItem { from: env.p("q").join(to.file_name().unwrap()), to: Some(to.clone()), size, ok: true, error: None, dipulihkan: None };
    let items = [item(&a, 10), item(&b, 20)];
    let id = j.begin(OpKind::Karantina { root: env.p("q/.lega-karantina/w") }, &items).unwrap();
    j.finish(id, items.to_vec(), OpStatus::Selesai).unwrap();

    let isi = c::operation_contents(&env.st, id, 1).unwrap();
    assert_eq!((isi.jumlah, isi.bytes, isi.sampel.len()), (2, 30, 2));
    std::fs::remove_file(&a).unwrap();
    assert_eq!(c::empty_quarantine(&env.st, id, &isi.sidik).unwrap_err().kode, "isi_berubah");
    assert_eq!(env.berkas.jumlah("kosongkan_karantina"), 0);

    let baru = c::operation_contents(&env.st, id, 1).unwrap();
    assert_eq!((baru.jumlah, baru.bytes), (1, 20));
    c::empty_quarantine(&env.st, id, &baru.sidik).unwrap();
    assert_eq!(env.berkas.jumlah("kosongkan_karantina"), 1);
    assert_eq!(c::operation_contents(&env.st, 999, 1).unwrap_err().kode, "entri_tidak_ada");
}

#[test]
fn r30_pengosongan_karantina_yang_gagal_sebagian_menandai_pohon_perlu_pindai_ulang() {
    let env = Lingkungan::baru();
    let a = env.file("q/a.bin", 10);
    env.pindai_tmp();
    let j = env.st.journal.as_ref().unwrap();
    let items = [OpItem { from: PathBuf::from("Q:\\asal"), to: Some(a), size: 10, ok: true, error: None, dipulihkan: None }];
    let id = j.begin(OpKind::Karantina { root: env.p("q") }, &items).unwrap();
    j.finish(id, items.to_vec(), OpStatus::Selesai).unwrap();
    let isi = c::operation_contents(&env.st, id, 1).unwrap();
    assert!(!c::list_scans(&env.st)[0].perlu_pindai_ulang);
    *env.berkas.hasil_kosong_karantina.lock().unwrap() = Err(GalatPalsu::SebagianGagal("sedang dipakai".into()));
    assert!(c::empty_quarantine(&env.st, id, &isi.sidik).is_err());
    assert!(c::list_scans(&env.st)[0].perlu_pindai_ulang);
}

#[test]
fn r31_penghitungan_isi_bisa_dibatalkan_dan_menyebut_yang_ditambahkan() {
    let env = Lingkungan::baru();
    env.file("q/.lega-karantina/w/d/a.bin", 10);
    let j = env.st.journal.as_ref().unwrap();
    let to = env.p("q/.lega-karantina/w/d");
    let item = OpItem { from: env.p("q/d"), to: Some(to.clone()), size: 10, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Karantina { root: env.p("q/.lega-karantina/w") }, std::slice::from_ref(&item)).unwrap();
    j.finish(id, vec![item], OpStatus::Selesai).unwrap();

    // Pembatalan yang datang lebih dulu tetap berlaku; token lain tidak terpengaruh.
    c::cancel_operation_contents(&env.st, 7);
    assert_eq!(c::operation_contents(&env.st, id, 7).unwrap_err().kode, "dibatalkan");
    env.file("q/.lega-karantina/w/d/baru.bin", 5);
    let x = c::operation_contents(&env.st, id, 8).unwrap();
    assert_eq!((x.bytes, x.berkas, x.ukuran_beda), (15, 2, true));
    let json = serde_json::to_value(&x).unwrap();
    for k in ["tak_terbaca", "ditambah", "hilang", "ubah_di"] {
        assert!(json.get(k).is_some(), "{k}");
    }
}
