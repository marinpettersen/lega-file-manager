use lega_core::{Journal, OpItem, OpKind, OpStatus};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

fn item(n: &str, size: u64) -> OpItem {
    OpItem { from: PathBuf::from(format!("C:\\data\\{n}")), to: None, size, ok: false, error: None, dipulihkan: None }
}

#[test]
fn r33_ac18_ditulis_sebelum_operasi() {
    let d = tempfile::tempdir().unwrap();
    let j = Journal::open(d.path()).unwrap();
    let id = j.begin(OpKind::Recycle, &[item("a.txt", 10), item("b.txt", 5)]).unwrap();
    // Dibaca langsung dari file, belum ada finish: catatan sudah di disk.
    let teks = fs::read_to_string(d.path().join("riwayat.jsonl")).unwrap();
    assert_eq!(teks.lines().count(), 1);
    assert!(teks.ends_with('\n'));
    assert!(teks.contains("Berjalan") && teks.contains("a.txt") && teks.contains("b.txt"));
    let e = j.get(id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::Berjalan);
    assert_eq!(e.size, 15);
    assert_eq!(e.items.len(), 2);
}

#[test]
fn r33_ac18_terputus_jadi_tidak_selesai() {
    let d = tempfile::tempdir().unwrap();
    let id = {
        let j = Journal::open(d.path()).unwrap();
        j.begin(OpKind::Move { dest: PathBuf::from("D:\\tujuan") }, &[item("x", 1)]).unwrap()
        // drop tanpa finish
    };
    let j = Journal::open(d.path()).unwrap();
    let l = j.list().unwrap();
    assert_eq!(l[0].id, id);
    assert_eq!(l[0].status, OpStatus::TidakSelesai);
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::TidakSelesai);
    // open tidak menulis ulang riwayat.
    assert_eq!(fs::read_to_string(&j.path).unwrap().lines().count(), 1);
}

#[test]
fn r33_entri_sesi_ini_tetap_berjalan() {
    let d = tempfile::tempdir().unwrap();
    {
        let j = Journal::open(d.path()).unwrap();
        j.begin(OpKind::Recycle, &[item("lama", 1)]).unwrap();
    }
    let j = Journal::open(d.path()).unwrap();
    let baru = j.begin(OpKind::Recycle, &[item("baru", 1)]).unwrap();
    let l = j.list().unwrap();
    assert_eq!(l[0].id, baru);
    assert_eq!(l[0].status, OpStatus::Berjalan);
    assert_eq!(l[1].status, OpStatus::TidakSelesai);
    // Selesai di sesi ini menang atas Berjalan lama bila entri lama diselesaikan.
    j.finish(l[1].id, vec![], OpStatus::Selesai).unwrap();
    assert_eq!(j.get(l[1].id).unwrap().unwrap().status, OpStatus::Selesai);
}

#[test]
fn journal_urutan_terbaru_di_atas() {
    let d = tempfile::tempdir().unwrap();
    let j = Journal::open(d.path()).unwrap();
    let a = j.begin(OpKind::Recycle, &[item("1", 1)]).unwrap();
    let b = j.begin(OpKind::Karantina { root: PathBuf::from("D:\\.lega-karantina") }, &[item("2", 2)]).unwrap();
    let c = j.begin(OpKind::Recycle, &[item("3", 3)]).unwrap();
    assert!(a < b && b < c);
    let ids: Vec<u64> = j.list().unwrap().iter().map(|e| e.id).collect();
    assert_eq!(ids, vec![c, b, a]);
}

#[test]
fn journal_finish_dan_set_status_baris_terakhir_menang() {
    let d = tempfile::tempdir().unwrap();
    let j = Journal::open(d.path()).unwrap();
    let id = j.begin(OpKind::Recycle, &[item("a", 10), item("b", 20)]).unwrap();
    let akhir = vec![
        OpItem { ok: true, to: Some(PathBuf::from("T\\a")), ..item("a", 10) },
        OpItem { ok: false, error: Some("terkunci".into()), ..item("b", 20) },
    ];
    j.finish(id, akhir.clone(), OpStatus::Selesai).unwrap();
    let e = j.get(id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::Selesai);
    assert_eq!(e.items, akhir);
    assert_eq!(e.size, 10);
    j.set_status(id, OpStatus::TidakBisaDiurungkan { alasan: "Recycle Bin sudah dikosongkan".into() }).unwrap();
    let e = j.get(id).unwrap().unwrap();
    assert_eq!(e.status, OpStatus::TidakBisaDiurungkan { alasan: "Recycle Bin sudah dikosongkan".into() });
    assert_eq!(e.items, akhir);
    assert_eq!(j.list().unwrap().len(), 1);
    assert_eq!(fs::read_to_string(&j.path).unwrap().lines().count(), 3);
    assert!(j.finish(999, vec![], OpStatus::Selesai).is_err());
    assert!(j.set_status(999, OpStatus::Diurungkan).is_err());
    assert!(j.get(999).unwrap().is_none());
}

#[test]
fn r33_baris_rusak_dilewati_dan_id_lanjut() {
    let d = tempfile::tempdir().unwrap();
    let id = {
        let j = Journal::open(d.path()).unwrap();
        let id = j.begin(OpKind::Recycle, &[item("a", 1)]).unwrap();
        j.finish(id, vec![item("a", 1)], OpStatus::Selesai).unwrap();
        id
    };
    let p = d.path().join("riwayat.jsonl");
    let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
    f.write_all(b"ini bukan json\n\n{\"id\": 7, \"time\": 1, \"kind\": {\"jenis\": \"Recy").unwrap(); // terpotong, tanpa \n
    drop(f);
    let j = Journal::open(d.path()).unwrap();
    let l = j.list().unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].id, id);
    assert_eq!(l[0].status, OpStatus::Selesai);
    // Append sesudah baris terpotong tidak menempel padanya.
    let baru = j.begin(OpKind::Recycle, &[item("b", 2)]).unwrap();
    assert_eq!(baru, id + 1);
    drop(j);
    let l = Journal::open(d.path()).unwrap().list().unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].id, baru);
}

#[test]
fn r33_id_monotonik_lintas_buka_dan_dir_dibuat() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("dalam").join("Lega");
    let j = Journal::open(&dir).unwrap();
    assert!(dir.is_dir());
    assert_eq!(j.begin(OpKind::Recycle, &[]).unwrap(), 1);
    assert_eq!(j.begin(OpKind::Recycle, &[]).unwrap(), 2);
    drop(j);
    let j2 = Journal::open(&dir).unwrap();
    assert_eq!(j2.begin(OpKind::Recycle, &[]).unwrap(), 3);
}

#[test]
fn r33_begin_paralel_id_unik_dan_journal_send_sync() {
    fn butuh<T: Send + Sync>() {}
    butuh::<Journal>();
    let d = tempfile::tempdir().unwrap();
    let j = Arc::new(Journal::open(d.path()).unwrap());
    let hs: Vec<_> = (0..8)
        .map(|t| {
            let j = j.clone();
            std::thread::spawn(move || (0..10).map(|i| j.begin(OpKind::Recycle, &[item(&format!("{t}-{i}"), 1)]).unwrap()).collect::<Vec<_>>())
        })
        .collect();
    let mut ids: Vec<u64> = hs.into_iter().flat_map(|h| h.join().unwrap()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 80);
    assert_eq!(j.list().unwrap().len(), 80);
}

#[test]
fn r33_path_unicode_dan_panjang_bolak_balik() {
    let d = tempfile::tempdir().unwrap();
    let j = Journal::open(d.path()).unwrap();
    let panjang = format!("C:\\{}\\café 😀 \"kutip\" \\n.txt", "a".repeat(300));
    let it = OpItem { from: PathBuf::from(&panjang), to: Some(PathBuf::from("D:\\é")), size: 1, ok: true, error: Some("baris\nbaru".into()), dipulihkan: None };
    let id = j.begin(OpKind::Recycle, std::slice::from_ref(&it)).unwrap();
    assert_eq!(j.get(id).unwrap().unwrap().items[0], it);
}

#[test]
fn r33_open_kedua_ditolak_dan_lepas_setelah_drop() {
    let d = tempfile::tempdir().unwrap();
    let j = Journal::open(d.path()).unwrap();
    let id = j.begin(OpKind::Recycle, &[item("a", 1)]).unwrap();
    let Err(e) = Journal::open(d.path()) else { panic!("open kedua seharusnya gagal") };
    assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock);
    // Journal pertama tetap utuh dan masih Berjalan (bukan TidakSelesai palsu).
    assert_eq!(j.get(id).unwrap().unwrap().status, OpStatus::Berjalan);
    drop(j);
    let j2 = Journal::open(d.path()).unwrap();
    assert_eq!(j2.begin(OpKind::Recycle, &[]).unwrap(), id + 1);
}

#[cfg(windows)]
#[test]
fn r33_path_bukan_utf8_ditolak_invalid_data() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    let d = tempfile::tempdir().unwrap();
    let j = Journal::open(d.path()).unwrap();
    let buruk = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x61]); // surrogate tak berpasangan
    let it = OpItem { from: PathBuf::from(buruk), to: None, size: 1, ok: false, error: None, dipulihkan: None };
    let e = j.begin(OpKind::Recycle, &[it]).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    assert!(j.list().unwrap().is_empty());
}

#[test]
fn r33_baris_lama_tanpa_field_dipulihkan_tetap_terbaca() {
    let d = tempfile::tempdir().unwrap();
    let lama = r#"{"id":7,"time":100,"kind":{"jenis":"Recycle"},"items":[{"from":"C:\\data\\a.txt","to":null,"size":3,"ok":true,"error":null}],"size":3,"status":{"status":"Selesai"}}"#;
    fs::write(d.path().join("riwayat.jsonl"), format!("{lama}\n")).unwrap();
    let j = Journal::open(d.path()).unwrap();
    let e = j.get(7).unwrap().expect("baris lama terbaca");
    assert_eq!(e.items[0].dipulihkan, None);
    // Field kosong tidak ditulis: format baris tetap sama dengan versi lama.
    let id = j.begin(OpKind::Recycle, &[item("b", 1)]).unwrap();
    let teks = fs::read_to_string(d.path().join("riwayat.jsonl")).unwrap();
    assert!(!teks.contains("dipulihkan"), "{teks}");
    assert_eq!(id, 8);
}
