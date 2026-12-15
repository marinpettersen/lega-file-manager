//! Pemeriksaan isi arsip (R-20, R-21, AC-12). Semua fixture dibuat dalam kode di folder sementara.

mod common;

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use common::Fixture;
use lega_core::archive::{
    ArchiveError, ArchiveStatus, BOM_DEKOMPRESI_BAWAAN, MAKS_BYTE_PATH, TGZ_LIMIT_BAWAAN, list_entries, list_entries_batas, read_entry,
    read_entry_batas, search_archives, search_archives_batas,
};
use lega_core::search::{Hit, KindFilter, MatchGroup, SearchOpts};
use lega_core::{Tree, scan};

const BOM: u64 = BOM_DEKOMPRESI_BAWAAN;

const ISI: &[(&str, &str)] = &[("x/zeta/a.json", "{\"a\":1}"), ("x/b.txt", "halo b"), ("x/zeta-sum.csv", "1,2,3")];

fn tak_batal() -> AtomicBool {
    AtomicBool::new(false)
}

fn opsi() -> SearchOpts {
    SearchOpts { fuzzy: true, archives: true, drives: None, kind: KindFilter::Semua }
}

fn tulis_zip(path: &Path, isi: &[(&str, &str)]) {
    let mut w = zip::ZipWriter::new(File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, d) in isi {
        w.start_file(*n, o).unwrap();
        w.write_all(d.as_bytes()).unwrap();
    }
    w.finish().unwrap();
}

fn bangun_tar<W: Write>(w: W, isi: &[(&str, &[u8])]) -> W {
    let mut b = tar::Builder::new(w);
    for (n, d) in isi {
        let mut h = tar::Header::new_gnu();
        h.set_size(d.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, n, *d).unwrap();
    }
    b.into_inner().unwrap()
}

fn tulis_tar(path: &Path, isi: &[(&str, &str)]) {
    let v: Vec<(&str, &[u8])> = isi.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    bangun_tar(File::create(path).unwrap(), &v);
}

fn tulis_tgz(path: &Path, isi: &[(&str, &[u8])]) {
    let gz = flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::default());
    bangun_tar(gz, isi).finish().unwrap();
}

fn tulis_7z(path: &Path, isi: &[(&str, &str)]) {
    let mut w = sevenz_rust2::ArchiveWriter::create(path).unwrap();
    for (n, d) in isi {
        w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(n), Some(d.as_bytes())).unwrap();
    }
    w.finish().unwrap();
}

fn tulis_7z_sandi(path: &Path, enkripsi_header: bool) {
    use sevenz_rust2::encoder_options::AesEncoderOptions;
    use sevenz_rust2::{EncoderConfiguration, EncoderMethod, Password};
    let mut w = sevenz_rust2::ArchiveWriter::create(path).unwrap();
    w.set_content_methods(vec![
        AesEncoderOptions::new(Password::new("rahasia")).into(),
        EncoderConfiguration::new(EncoderMethod::LZMA2),
    ]);
    w.set_encrypt_header(enkripsi_header);
    for (n, d) in ISI {
        w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(n), Some(d.as_bytes())).unwrap();
    }
    w.finish().unwrap();
}

/// Bit 0 flag tujuan umum = "terenkripsi". Writer zip versi ini tidak bisa menulis enkripsi lama
/// (`with_deprecated_encryption` hanya `pub(crate)`), jadi zip valid dibuat lalu bit itu dinyalakan
/// di header lokal (offset 6) dan direktori pusat (offset 8). Daftar entri hanya membaca metadata.
fn nyalakan_bit_enkripsi(path: &Path) {
    let mut b = fs::read(path).unwrap();
    let mut n = 0;
    for i in 0..b.len().saturating_sub(10) {
        if b[i..i + 4] == [0x50, 0x4b, 0x03, 0x04] {
            b[i + 6] |= 1;
            n += 1;
        } else if b[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            b[i + 8] |= 1;
            n += 1;
        }
    }
    assert!(n >= 2, "header zip tidak ditemukan");
    fs::write(path, b).unwrap();
}

fn pindai(f: &Fixture) -> Tree {
    scan(f.path(), &|_| {}, &tak_batal()).expect("pindai")
}

fn cari(f: &Fixture, kw: &str) -> Vec<Hit> {
    let t = pindai(f);
    search_archives(&[&t], kw, &opsi(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal())
}

fn nama(h: &Hit) -> String {
    h.path.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn r20_r21_ac12_zip_tar_tgz_7z() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), ISI);
    tulis_tar(&f.p("b.tar"), ISI);
    let v: Vec<(&str, &[u8])> = ISI.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("c.tar.gz"), &v);
    tulis_tgz(&f.p("d.TGZ"), &v);
    tulis_7z(&f.p("e.7z"), ISI);
    f.file("tanpa.zip.txt", 3); // bukan arsip

    for n in ["a.zip", "b.tar", "c.tar.gz", "d.TGZ", "e.7z"] {
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Ok, "{n}");
        let mut p: Vec<&str> = l.entries.iter().map(|e| e.path.as_str()).collect();
        p.sort();
        assert_eq!(p, ["x/b.txt", "x/zeta-sum.csv", "x/zeta/a.json"], "{n}");
        assert_eq!(l.total, ISI.iter().map(|(_, d)| d.len() as u64).sum::<u64>(), "{n}");
    }

    let hits = cari(&f, "zeta");
    assert_eq!(hits.len(), 5);
    for h in &hits {
        assert_eq!(h.group, MatchGroup::Arsip, "{}", nama(h));
        assert_eq!(h.archive_hits, 2, "{}", nama(h));
        assert_eq!(h.archive_note, None);
        assert!(!h.relevant, "R-22");
        assert!(!h.is_dir);
    }
    // seri hit sama: urut path.
    let urut: Vec<String> = hits.iter().map(nama).collect();
    assert_eq!(urut, ["a.zip", "b.tar", "c.tar.gz", "d.TGZ", "e.7z"]);
}

#[test]
fn r20_urut_hit_menurun_lalu_path_dan_tanpa_cocok_dibuang() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), &[("zeta1", "1")]);
    tulis_zip(&f.p("b.zip"), &[("zeta1", "1"), ("ZÉTA2", "2"), ("zeta3", "3")]);
    tulis_zip(&f.p("c.zip"), &[("zeta1", "1"), ("sub\\zeta2", "2")]);
    tulis_zip(&f.p("d.zip"), &[("lain", "1")]);
    let hits = cari(&f, "zeta");
    let v: Vec<(String, u32)> = hits.iter().map(|h| (nama(h), h.archive_hits)).collect();
    assert_eq!(v, [("b.zip".into(), 3), ("c.zip".into(), 2), ("a.zip".into(), 1)]);
    // Hanya substring: nama mirip tidak dihitung untuk entri.
    assert!(cari(&f, "zetta").is_empty());
}

#[test]
fn r21_path_aneh_hanya_ditampilkan() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), &[("..\\..\\zeta\\x.txt", "1"), ("/abs/zeta.txt", "2"), ("C:\\zeta\\y", "3")]);
    let l = list_entries(&f.p("a.zip"), TGZ_LIMIT_BAWAAN, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::Ok);
    let mut p: Vec<&str> = l.entries.iter().map(|e| e.path.as_str()).collect();
    p.sort();
    assert_eq!(p, ["../../zeta/x.txt", "/abs/zeta.txt", "C:/zeta/y"]);
    assert_eq!(cari(&f, "zeta")[0].archive_hits, 3);
    // Tidak ada yang tertulis di luar folder arsip.
    assert!(!f.path().parent().unwrap().join("zeta").exists());
    // Membaca entri `..` memakai teks saja.
    assert_eq!(read_entry(&f.p("a.zip"), "..\\..\\zeta\\x.txt", 10).unwrap(), b"1");
}

#[test]
fn r21_pencarian_menghormati_opsi_dan_node_terhapus() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), ISI);
    tulis_zip(&f.p("b.zip"), ISI);
    let mut t = pindai(&f);
    let o = SearchOpts { archives: false, ..opsi() };
    assert!(search_archives(&[&t], "zeta", &o, TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    let o = SearchOpts { kind: KindFilter::Folder, ..opsi() };
    assert!(search_archives(&[&t], "zeta", &o, TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    let o = SearchOpts { drives: Some(vec![]), ..opsi() };
    assert!(search_archives(&[&t], "zeta", &o, TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    assert!(search_archives(&[&t], "  ", &opsi(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    let id = (0..t.nodes.len()).map(|i| lega_core::NodeId(i as u32)).find(|&i| &*t.node(i).name == "a.zip").unwrap();
    t.apply_removed(&[id]);
    let h = search_archives(&[&t], "zeta", &opsi(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 1);
    assert_eq!(nama(&h[0]), "b.zip");
}

#[test]
fn r21_hit_berasal_dari_pohon_yang_benar() {
    let f1 = Fixture::new();
    let f2 = Fixture::new();
    tulis_zip(&f2.p("dua.zip"), ISI);
    let (t1, t2) = (pindai(&f1), pindai(&f2));
    let h = search_archives(&[&t1, &t2], "zeta", &opsi(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].tree_idx, 1);
    assert_eq!(h[0].path, t2.path_of(h[0].id));
    assert_eq!(h[0].size, fs::metadata(f2.p("dua.zip")).unwrap().len());
}

// ---------------------------------------------------------------------------------------------
// Putaran perbaikan 1
// ---------------------------------------------------------------------------------------------

fn acak() -> Vec<u8> {
    (0..4096u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect()
}

fn catatan(h: &Hit) -> Option<&str> {
    h.archive_note.as_deref()
}

fn kumpul(hits: &[Hit]) -> Vec<(String, u32, Option<String>)> {
    hits.iter().map(|h| (nama(h), h.archive_hits, h.archive_note.clone())).collect()
}

#[test]
fn r21_ac12_arsip_rusak() {
    let f = Fixture::new();
    let acak = acak();
    for n in ["a.zip", "b.7z", "c.tar", "d.tar.gz", "e.tgz"] {
        fs::write(f.p(n), &acak).unwrap();
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Rusak, "{n}");
        assert!(l.entries.is_empty());
    }
    fs::write(f.p("kosong.zip"), b"").unwrap();
    assert_eq!(list_entries(&f.p("kosong.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
    tulis_zip(&f.p("potong.zip"), ISI);
    let b = fs::read(f.p("potong.zip")).unwrap();
    fs::write(f.p("potong.zip"), &b[..b.len() / 2]).unwrap();
    assert_eq!(list_entries(&f.p("potong.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
    let isi = vec![0x61u8; 5000];
    let tar = bangun_tar(Vec::new(), &[("x/zeta/besar.bin", &isi)]);
    fs::write(f.p("potong.tar"), &tar[..1024]).unwrap();
    assert_eq!(list_entries(&f.p("potong.tar"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);

    // R-21: arsip rusak selalu tampil dengan keterangan "Rusak", cocok namanya atau tidak.
    let hits = cari(&f, "zeta");
    assert_eq!(hits.len(), 8);
    for h in &hits {
        assert_eq!(catatan(h), Some("Rusak"), "{}", nama(h));
        assert_eq!(h.archive_hits, 0);
    }
}

#[test]
fn r21_file_hilang_atau_terkunci_proses_lain_bukan_rusak() {
    let f = Fixture::new();
    assert_eq!(list_entries(&f.p("hilang.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::TidakBisaDibuka);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        tulis_zip(&f.p("dipakai.zip"), ISI);
        let _kunci = std::fs::OpenOptions::new().read(true).share_mode(0).open(f.p("dipakai.zip")).unwrap();
        let l = list_entries(&f.p("dipakai.zip"), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::TidakBisaDibuka);
        assert_eq!(read_entry(&f.p("dipakai.zip"), "x/b.txt", 100), Err(ArchiveError::TidakBisaDibuka));
        let hits = cari(&f, "zeta");
        assert_eq!(kumpul(&hits), [("dipakai.zip".into(), 0, Some("Tidak bisa dibuka".into()))]);
    }
}

#[test]
fn r21_ac12_zip_terenkripsi() {
    let f = Fixture::new();
    tulis_zip(&f.p("kunci.zip"), ISI);
    nyalakan_bit_enkripsi(&f.p("kunci.zip"));
    let l = list_entries(&f.p("kunci.zip"), TGZ_LIMIT_BAWAAN, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::Terkunci);
    assert_eq!(l.entries.len(), 3, "nama entri tetap terbaca");
    assert_eq!(read_entry(&f.p("kunci.zip"), "x/b.txt", 1024), Err(ArchiveError::Terkunci));
    // Tampil walau nama arsip tidak cocok, dengan jumlah entri nyata dan keterangan "Terkunci".
    let hits = cari(&f, "zeta");
    assert_eq!(kumpul(&hits), [("kunci.zip".into(), 2, Some("Terkunci".into()))]);
}

#[test]
fn r21_ac12_7z_terenkripsi() {
    let f = Fixture::new();
    tulis_7z_sandi(&f.p("isi-kunci.7z"), false);
    tulis_7z_sandi(&f.p("header-kunci.7z"), true);
    for n in ["isi-kunci.7z", "header-kunci.7z"] {
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Terkunci, "{n}");
        assert_eq!(read_entry(&f.p(n), "x/b.txt", 1024), Err(ArchiveError::Terkunci), "{n}");
    }
    let hits = cari(&f, "zeta");
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|h| catatan(h) == Some("Terkunci")));
}

#[test]
fn r21_ambang_tgz_adalah_ukuran_file_di_disk() {
    let f = Fixture::new();
    let v: Vec<(&str, &[u8])> = ISI.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("zeta.tgz"), &v);
    let l = list_entries(&f.p("zeta.tgz"), 10, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::TerlaluBesar);
    assert!(l.entries.is_empty());
    assert_eq!(list_entries(&f.p("zeta.tgz"), 1 << 20, &tak_batal()).status, ArchiveStatus::Ok);
    // Lewat pencarian: tampil walau nama tidak cocok, dengan keterangan SPEC.
    let t = pindai(&f);
    let hits = search_archives(&[&t], "b.txt", &opsi(), 10, &|_, _| {}, &tak_batal());
    assert_eq!(kumpul(&hits), [("zeta.tgz".into(), 0, Some("Tidak diperiksa: terlalu besar".into()))]);
    // Ukuran file dicek dari metadata, bukan setelah dibuka: zip tidak terkena ambang tgz.
    tulis_zip(&f.p("a.zip"), ISI);
    assert_eq!(list_entries(&f.p("a.zip"), 10, &tak_batal()).status, ArchiveStatus::Ok);
}

#[test]
fn r21_tgz_kecil_yang_mengembang_lewat_ambang_tetap_diperiksa() {
    // File 8 MiB nol terkompresi jadi kecil (< ambang 1 MiB di disk) tetapi mengembang jauh di atasnya.
    let f = Fixture::new();
    let nol = vec![0u8; 8 * 1024 * 1024];
    tulis_tgz(&f.p("a.tar.gz"), &[("x/zeta/nol.bin", &nol)]);
    assert!(fs::metadata(f.p("a.tar.gz")).unwrap().len() < 1024 * 1024);
    let l = list_entries(&f.p("a.tar.gz"), 1024 * 1024, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::Ok);
    assert_eq!(l.entries.len(), 1);
}

#[test]
fn r21_bom_tgz_berhenti_cepat_tanpa_alokasi_penuh() {
    let f = Fixture::new();
    assert_eq!(BOM, 16 * 1024 * 1024 * 1024);
    let nol = vec![0u8; 64 * 1024 * 1024];
    tulis_tgz(&f.p("bom.tar.gz"), &[("bom.bin", &nol)]);
    assert!(fs::metadata(f.p("bom.tar.gz")).unwrap().len() < 1024 * 1024);
    let t0 = Instant::now();
    let l = list_entries_batas(&f.p("bom.tar.gz"), TGZ_LIMIT_BAWAAN, usize::MAX, 1024 * 1024, MAKS_BYTE_PATH, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::TerlaluBesar);
    assert!(l.entries.is_empty());
    assert!(t0.elapsed().as_secs() < 5, "terlalu lama: {:?}", t0.elapsed());
    let r = read_entry_batas(&f.p("bom.tar.gz"), "tidak/ada", 10, TGZ_LIMIT_BAWAAN, 1024 * 1024);
    assert_eq!(r, Err(ArchiveError::TerlaluBesar));
}

#[test]
fn r21_batas_jumlah_entri() {
    let f = Fixture::new();
    let isi: Vec<(String, String)> = (0..6).map(|i| (format!("zeta/{i}.txt"), "x".into())).collect();
    let r: Vec<(&str, &str)> = isi.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    tulis_zip(&f.p("a.zip"), &r);
    tulis_tar(&f.p("b.tar"), &r);
    let v: Vec<(&str, &[u8])> = r.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("c.tgz"), &v);
    tulis_7z(&f.p("d.7z"), &r);
    for n in ["a.zip", "b.tar", "c.tgz", "d.7z"] {
        assert_eq!(list_entries_batas(&f.p(n), TGZ_LIMIT_BAWAAN, 6, BOM, MAKS_BYTE_PATH, &tak_batal()).status, ArchiveStatus::Ok, "{n}");
        let l = list_entries_batas(&f.p(n), TGZ_LIMIT_BAWAAN, 5, BOM, MAKS_BYTE_PATH, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::TerlaluBesar, "{n}");
        assert!(l.entries.is_empty());
    }
    let t = pindai(&f);
    let h = search_archives_batas(&[&t], "zeta", &opsi(), TGZ_LIMIT_BAWAAN, 5, BOM, MAKS_BYTE_PATH, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 4, "terlalu besar tetap tampil");
    assert!(h.iter().all(|h| catatan(h) == Some("Tidak diperiksa: terlalu besar") && h.archive_hits == 0));
}

#[test]
fn r21_format_selain_empat_bukan_calon_pencarian() {
    let f = Fixture::new();
    for n in ["zeta.rar", "zeta.xz", "zeta.gz", "zeta.tar.xz", "zeta.cab"] {
        fs::write(f.p(n), b"Rar!\x1a\x07\x00 isi").unwrap();
    }
    assert_eq!(list_entries(&f.p("zeta.rar"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::TidakDidukung);
    assert_eq!(read_entry(&f.p("zeta.rar"), "a", 10), Err(ArchiveError::TidakDidukung));
    assert!(cari(&f, "zeta").is_empty(), "grup 1 sudah menampilkannya lewat nama");
}

#[test]
fn r21_arsip_terlindungi_tetap_dicocokkan() {
    // R-12 hanya membuat item tidak bisa dipilih; pencarian nama juga menampilkan item terlindungi.
    let f = Fixture::new();
    f.dir("Windows");
    f.dir("bebas");
    tulis_zip(&f.p("Windows/zeta.zip"), ISI);
    tulis_zip(&f.p("bebas/zeta.zip"), ISI);
    let h = cari(&f, "zeta");
    assert_eq!(h.len(), 2);
}

#[test]
fn r21_urutan_ok_dulu_lalu_tidak_diperiksa() {
    let f = Fixture::new();
    tulis_zip(&f.p("a-dua.zip"), &[("zeta1", "1"), ("zeta2", "2")]);
    tulis_zip(&f.p("b-satu.zip"), &[("zeta1", "1")]);
    tulis_zip(&f.p("c-kunci.zip"), &[("zeta1", "1"), ("zeta2", "2"), ("zeta3", "3")]);
    nyalakan_bit_enkripsi(&f.p("c-kunci.zip"));
    fs::write(f.p("a-rusak.zip"), acak()).unwrap();
    let hits = cari(&f, "zeta");
    assert_eq!(
        kumpul(&hits),
        [
            ("a-dua.zip".into(), 2, None),
            ("b-satu.zip".into(), 1, None),
            ("c-kunci.zip".into(), 3, Some("Terkunci".into())),
            ("a-rusak.zip".into(), 0, Some("Rusak".into())),
        ]
    );
}

#[test]
fn r21_jumlah_hit_tidak_bergantung_pada_rekaman_folder() {
    let f = Fixture::new();
    let mut w = zip::ZipWriter::new(File::create(f.p("dengan.zip")).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    w.add_directory("x/", o).unwrap();
    w.add_directory("x/zeta/", o).unwrap();
    w.start_file("x/zeta/a.json", o).unwrap();
    w.write_all(b"1").unwrap();
    w.start_file("x/zeta-sum.csv", o).unwrap();
    w.write_all(b"2").unwrap();
    w.finish().unwrap();
    tulis_zip(&f.p("tanpa.zip"), &[("x/zeta/a.json", "1"), ("x/zeta-sum.csv", "2")]);
    // Hanya folder yang cocok (tidak ada file cocok): folder dihitung.
    let mut w = zip::ZipWriter::new(File::create(f.p("folder.zip")).unwrap());
    w.add_directory("zeta/", o).unwrap();
    w.start_file("lain.txt", o).unwrap();
    w.finish().unwrap();
    let hits = cari(&f, "zeta");
    assert_eq!(
        kumpul(&hits),
        [("dengan.zip".into(), 2, None), ("tanpa.zip".into(), 2, None), ("folder.zip".into(), 1, None)]
    );
}

fn nama_panjang() -> String {
    format!("x/{}/zeta-{}.txt", "d".repeat(60), "n".repeat(120))
}

fn tulis_tar_pax(w: impl Write, nama: &str, isi: &[u8]) {
    let mut b = tar::Builder::new(w);
    b.append_pax_extensions([("path", nama.as_bytes())]).unwrap();
    let mut h = tar::Header::new_gnu();
    h.set_size(isi.len() as u64);
    h.set_mode(0o644);
    h.set_cksum();
    b.append_data(&mut h, "pengganti", isi).unwrap();
    b.into_inner().unwrap().flush().unwrap();
}

#[test]
fn r21_nama_panjang_gnu_dan_pax_terbaca_benar() {
    let f = Fixture::new();
    let nm = nama_panjang();
    assert!(nm.len() > 100);
    bangun_tar(File::create(f.p("gnu.tar")).unwrap(), &[(&nm, b"isi gnu")]);
    tulis_tgz(&f.p("gnu.tgz"), &[(&nm, b"isi gnu")]);
    tulis_tar_pax(File::create(f.p("pax.tar")).unwrap(), &nm, b"isi pax");
    let gz = flate2::write::GzEncoder::new(File::create(f.p("pax.tar.gz")).unwrap(), flate2::Compression::default());
    tulis_tar_pax(gz, &nm, b"isi pax");
    for (n, isi) in [("gnu.tar", "isi gnu"), ("gnu.tgz", "isi gnu"), ("pax.tar", "isi pax"), ("pax.tar.gz", "isi pax")] {
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Ok, "{n}");
        let p: Vec<&str> = l.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(p, [nm.as_str()], "{n}");
        assert_eq!(l.entries[0].size, isi.len() as u64);
        assert_eq!(read_entry(&f.p(n), &nm, 1024).unwrap(), isi.as_bytes(), "{n}");
    }
    assert_eq!(cari(&f, "zeta-nnnn").len(), 4);
}

/// Satu rekaman tar (header + isi) bertipe `tipe` yang mengaku berukuran `isi.len()`, diikuti blok penutup.
fn tar_rekaman_besar(tipe: tar::EntryType, isi: &[u8]) -> Vec<u8> {
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tipe);
    h.set_path("././@LongLink").unwrap();
    h.set_size(isi.len() as u64);
    h.set_cksum();
    let mut v = h.as_bytes().to_vec();
    v.extend_from_slice(isi);
    v.resize(v.len().next_multiple_of(512) + 1024, 0);
    v
}

fn gz_ke_file(path: &Path, data: &[u8]) {
    let mut gz = flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::default());
    gz.write_all(data).unwrap();
    gz.finish().unwrap();
}

#[test]
fn r21_rekaman_panjang_nama_dan_pax_dibatasi() {
    let f = Fixture::new();
    // 64 MiB nol mengaku sebagai nama panjang GNU / rekaman PAX: file tgz tetap kecil.
    let nol = vec![0u8; 64 * 1024 * 1024];
    gz_ke_file(&f.p("gnu.tgz"), &tar_rekaman_besar(tar::EntryType::GNULongName, &nol));
    gz_ke_file(&f.p("pax.tgz"), &tar_rekaman_besar(tar::EntryType::XHeader, &nol));
    assert!(fs::metadata(f.p("gnu.tgz")).unwrap().len() < 1024 * 1024);
    // Tar polos dengan rekaman 2 MiB (di atas batas 1 MiB).
    let dua = vec![b'a'; 2 * 1024 * 1024];
    fs::write(f.p("gnu.tar"), tar_rekaman_besar(tar::EntryType::GNULongName, &dua)).unwrap();
    fs::write(f.p("pax.tar"), tar_rekaman_besar(tar::EntryType::XHeader, &dua)).unwrap();
    for n in ["gnu.tgz", "pax.tgz", "gnu.tar", "pax.tar"] {
        let t0 = Instant::now();
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Rusak, "{n}");
        assert!(l.entries.is_empty());
        assert_eq!(read_entry(&f.p(n), "x", 10), Err(ArchiveError::Rusak), "{n}");
        assert!(t0.elapsed().as_secs() < 5, "{n}");
    }
}

#[test]
fn r21_panik_di_parser_menjadi_rusak() {
    let f = Fixture::new();
    tulis_zip(&f.p("a__panik__.zip"), ISI);
    assert_eq!(list_entries(&f.p("a__panik__.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
    assert_eq!(read_entry(&f.p("a__panik__.zip"), "x/b.txt", 100), Err(ArchiveError::Rusak));
    let hits = cari(&f, "zeta");
    assert_eq!(kumpul(&hits), [("a__panik__.zip".into(), 0, Some("Rusak".into()))]);
}

#[test]
fn r21_profil_release_tidak_membatalkan_proses_saat_panik() {
    // `catch_unwind` tidak berguna bila profil release memakai `panic = "abort"`.
    let cargo = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml")).unwrap();
    let release = cargo.split("[profile.release]").nth(1).expect("profil release").split("\n[").next().unwrap();
    let panic: Vec<&str> = release.lines().map(str::trim).filter(|l| l.starts_with("panic")).collect();
    assert_eq!(panic, ["panic = \"unwind\""], "profil release harus unwind: {release}");
}

#[cfg(windows)]
fn tandai_hanya_online(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW};
    use windows::core::PCWSTR;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_OFFLINE).expect("set atribut") };
}

#[cfg(windows)]
#[test]
fn r21_file_hanya_online_tidak_dibuka() {
    // FILE_ATTRIBUTE_OFFLINE sama dengan yang dibaca `scan::hanya_online`. Zip ini valid: andai dibuka,
    // statusnya Ok dan entrinya terbaca.
    let f = Fixture::new();
    tulis_zip(&f.p("zeta.zip"), ISI);
    tandai_hanya_online(&f.p("zeta.zip"));
    let l = list_entries(&f.p("zeta.zip"), TGZ_LIMIT_BAWAAN, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::HanyaOnline);
    assert!(l.entries.is_empty());
    assert_eq!(read_entry(&f.p("zeta.zip"), "x/b.txt", 100), Err(ArchiveError::HanyaOnline));
    let hits = cari(&f, "zeta");
    assert_eq!(kumpul(&hits), [("zeta.zip".into(), 0, Some("Tidak diperiksa: hanya tersimpan online".into()))]);
}

#[test]
fn baca_entri_satu() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), ISI);
    tulis_tar(&f.p("b.tar"), ISI);
    let v: Vec<(&str, &[u8])> = ISI.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("c.tar.gz"), &v);
    tulis_7z(&f.p("d.7z"), ISI);
    for n in ["a.zip", "b.tar", "c.tar.gz", "d.7z"] {
        let p = f.p(n);
        assert_eq!(read_entry(&p, "x/b.txt", 1024).unwrap(), b"halo b", "{n}");
        assert_eq!(read_entry(&p, "x/zeta/a.json", 1024).unwrap(), b"{\"a\":1}", "{n}");
        assert_eq!(read_entry(&p, "x/b.txt", 6).unwrap(), b"halo b", "{n}: tepat di batas");
        assert_eq!(read_entry(&p, "x/b.txt", 1), Err(ArchiveError::TerlaluBesar), "{n}");
        assert_eq!(read_entry(&p, "x/tidak-ada", 1024), Err(ArchiveError::TidakDitemukan), "{n}");
    }
    assert_eq!(ArchiveError::TerlaluBesar.to_string(), "Entri terlalu besar untuk dibaca");
}

#[test]
fn baca_entri_folder_dan_arsip_rusak() {
    let f = Fixture::new();
    let mut w = zip::ZipWriter::new(File::create(f.p("a.zip")).unwrap());
    w.add_directory("x/zeta/", zip::write::SimpleFileOptions::default()).unwrap();
    w.finish().unwrap();
    assert_eq!(read_entry(&f.p("a.zip"), "x/zeta/", 10), Err(ArchiveError::BukanFile));
    fs::write(f.p("r.zip"), b"bukan zip").unwrap();
    assert_eq!(read_entry(&f.p("r.zip"), "a", 10), Err(ArchiveError::Rusak));
    assert_eq!(read_entry(&f.p("hilang.tar"), "a", 10), Err(ArchiveError::TidakBisaDibuka));
}

#[test]
fn baca_entri_ukuran_tertulis_tidak_dipercaya() {
    // Header zip menulis ukuran 10, data nyata 5000: tidak boleh keluar lebih dari `max`.
    let f = Fixture::new();
    let besar = "a".repeat(5000);
    tulis_zip(&f.p("a.zip"), &[("x.txt", besar.as_str())]);
    let mut b = fs::read(f.p("a.zip")).unwrap();
    for i in 0..b.len() - 30 {
        if b[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            b[i + 24..i + 28].copy_from_slice(&10u32.to_le_bytes());
        } else if b[i..i + 4] == [0x50, 0x4b, 0x03, 0x04] {
            b[i + 22..i + 26].copy_from_slice(&10u32.to_le_bytes());
        }
    }
    fs::write(f.p("a.zip"), b).unwrap();
    assert_eq!(read_entry(&f.p("a.zip"), "x.txt", 100), Err(ArchiveError::Rusak));
}

#[test]
fn r21_progres_dan_batal() {
    let f = Fixture::new();
    for i in 0..8 {
        tulis_zip(&f.p(&format!("a{i}.zip")), ISI);
    }
    let t = pindai(&f);
    let akhir = AtomicU64::new(u64::MAX);
    let total_lihat = AtomicU64::new(0);
    let panggilan = AtomicU64::new(0);
    let h = search_archives(&[&t], "zeta", &opsi(), TGZ_LIMIT_BAWAAN, &|d, tot| {
        akhir.store(d, Ordering::SeqCst);
        total_lihat.store(tot, Ordering::SeqCst);
        panggilan.fetch_add(1, Ordering::SeqCst);
    }, &tak_batal());
    assert_eq!(h.len(), 8);
    assert_eq!(akhir.load(Ordering::SeqCst), 8, "panggilan akhir = selesai semua");
    assert_eq!(total_lihat.load(Ordering::SeqCst), 8);
    assert!(panggilan.load(Ordering::SeqCst) <= 2, "dibatasi 100 ms: {}", panggilan.load(Ordering::SeqCst));

    let batal = AtomicBool::new(true);
    akhir.store(u64::MAX, Ordering::SeqCst);
    let h = search_archives(&[&t], "zeta", &opsi(), TGZ_LIMIT_BAWAAN, &|d, _| akhir.store(d, Ordering::SeqCst), &batal);
    assert!(h.is_empty());
    assert_eq!(akhir.load(Ordering::SeqCst), 0);

    // Batal di awal: tidak satu entri pun terdaftar walau arsip punya entri. (Pembatalan di tengah
    // satu entri raksasa diuji di unit test `archive::uji`.)
    let v: Vec<(&str, &[u8])> = ISI.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("b.tgz"), &v);
    tulis_tar(&f.p("c.tar"), ISI);
    for n in ["b.tgz", "c.tar"] {
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &batal);
        assert!(l.entries.is_empty(), "{n}");
    }
}

// ---------------------------------------------------------------------------------------------
// Putaran perbaikan 2: penelusur tar
// ---------------------------------------------------------------------------------------------

/// Jalankan `f` di thread lain dengan batas waktu: penelusur yang macet menggagalkan test, bukan menggantungnya.
fn dengan_batas<T: Send + 'static>(detik: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(std::time::Duration::from_secs(detik)).expect("melewati batas waktu: penelusur macet?")
}

fn okt(b: &mut [u8], n: u64) {
    let w = b.len() - 1;
    let s = format!("{:0w$o}", n, w = w);
    b[..w].copy_from_slice(s.as_bytes());
    b[w] = 0;
}

/// Blok header tar GNU mentah. `tipe` = typeflag; checksum tak bertanda.
fn blok_gnu(nama: &[u8], size: u64, tipe: u8) -> [u8; 512] {
    let mut b = [0u8; 512];
    b[..nama.len()].copy_from_slice(nama);
    b[100..107].copy_from_slice(b"0000644");
    okt(&mut b[124..136], size);
    b[156] = tipe;
    b[257..265].copy_from_slice(b"ustar  \0");
    tulis_cksum(&mut b, false);
    b
}

fn tulis_cksum(b: &mut [u8; 512], bertanda: bool) {
    b[148..156].fill(b' ');
    let jumlah: i64 = b.iter().map(|&x| if bertanda { i64::from(x as i8) } else { i64::from(x) }).sum();
    let s = format!("{:06o}\0 ", jumlah);
    b[148..156].copy_from_slice(s.as_bytes());
}

fn padding(v: &mut Vec<u8>) {
    v.resize(v.len().next_multiple_of(512), 0);
}

fn tambah_entri(v: &mut Vec<u8>, nama: &[u8], isi: &[u8]) {
    v.extend_from_slice(&blok_gnu(nama, isi.len() as u64, b'0'));
    v.extend_from_slice(isi);
    padding(v);
}

fn akhiri(v: &mut Vec<u8>) {
    v.extend_from_slice(&[0u8; 1024]);
}

/// Entri jarang GNU (typeflag `S`): `n_ext` blok perluasan, data terkemas `isi`, ukuran asli `asli`.
fn tambah_sparse(v: &mut Vec<u8>, nama: &[u8], isi: &[u8], asli: u64, n_ext: usize) {
    let mut h = blok_gnu(nama, isi.len() as u64, b'S');
    if n_ext > 0 {
        h[482] = 1;
    }
    okt(&mut h[483..495], asli);
    tulis_cksum(&mut h, false);
    v.extend_from_slice(&h);
    for i in 0..n_ext {
        let mut e = [0u8; 512];
        e[504] = u8::from(i + 1 < n_ext);
        v.extend_from_slice(&e);
    }
    v.extend_from_slice(isi);
    padding(v);
}

fn tulis_tar_mentah(path: &Path, b: &[u8], gz: bool) {
    if gz {
        gz_ke_file(path, b);
    } else {
        fs::write(path, b).unwrap();
    }
}

fn sparse_dan_normal() -> Vec<u8> {
    let mut v = Vec::new();
    tambah_sparse(&mut v, b"x/jarang.bin", b"0123456789", 100_000, 2);
    tambah_entri(&mut v, b"x/zeta-normal.txt", b"isi normal");
    akhiri(&mut v);
    v
}

#[test]
fn r21_tar_gnu_sparse_dengan_blok_perluasan_terdaftar() {
    let f = Fixture::new();
    tulis_tar_mentah(&f.p("a.tar"), &sparse_dan_normal(), false);
    tulis_tar_mentah(&f.p("b.tgz"), &sparse_dan_normal(), true);
    for n in ["a.tar", "b.tgz"] {
        let p = f.p(n);
        let l = dengan_batas(10, move || list_entries(&p, TGZ_LIMIT_BAWAAN, &tak_batal()));
        assert_eq!(l.status, ArchiveStatus::Ok, "{n}");
        let v: Vec<(&str, u64)> = l.entries.iter().map(|e| (e.path.as_str(), e.size)).collect();
        assert_eq!(v, [("x/jarang.bin", 100_000), ("x/zeta-normal.txt", 10)], "{n}");
        let p = f.p(n);
        let r = dengan_batas(10, move || read_entry(&p, "x/zeta-normal.txt", 1024));
        assert_eq!(r.unwrap(), b"isi normal", "{n}");
    }
}

#[test]
fn r21_tar_checksum_bertanda_diterima() {
    let f = Fixture::new();
    let mut b = blok_gnu(b"caf\xe9-zeta.txt", 3, b'0');
    tulis_cksum(&mut b, true);
    assert!(b.iter().any(|&x| x >= 128), "harus ada byte non-ASCII agar checksum bertanda berbeda");
    let mut v = b.to_vec();
    v.extend_from_slice(b"abc");
    padding(&mut v);
    akhiri(&mut v);
    tulis_tar_mentah(&f.p("a.tar"), &v, false);
    let l = list_entries(&f.p("a.tar"), TGZ_LIMIT_BAWAAN, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::Ok);
    assert_eq!(l.entries.len(), 1);
    assert_eq!(read_entry(&f.p("a.tar"), &l.entries[0].path, 10).unwrap(), b"abc");
}

#[test]
fn r21_tar_padding_terakhir_hilang_tetap_valid() {
    let f = Fixture::new();
    let mut v = Vec::new();
    tambah_entri(&mut v, b"x/zeta-a.txt", b"12345");
    v.truncate(512 + 5); // data lengkap, padding 507 byte dan blok penutup hilang
    tulis_tar_mentah(&f.p("a.tar"), &v, false);
    tulis_tar_mentah(&f.p("b.tgz"), &v, true);
    for n in ["a.tar", "b.tgz"] {
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Ok, "{n}");
        assert_eq!(l.entries.len(), 1, "{n}");
        assert_eq!(read_entry(&f.p(n), "x/zeta-a.txt", 10).unwrap(), b"12345", "{n}");
    }
    // Terpotong di dalam data tetap rusak.
    v.truncate(512 + 3);
    tulis_tar_mentah(&f.p("c.tar"), &v, false);
    assert_eq!(list_entries(&f.p("c.tar"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
}

fn tar_satu_nama(nama: &str) -> Vec<u8> {
    let mut v = Vec::new();
    let mut rek = nama.as_bytes().to_vec();
    rek.push(0);
    v.extend_from_slice(&blok_gnu(b"././@LongLink", rek.len() as u64, b'L'));
    v.extend_from_slice(&rek);
    padding(&mut v);
    tambah_entri(&mut v, b"pengganti", b"isi");
    akhiri(&mut v);
    v
}

#[test]
fn r21_path_entri_dibatasi_64_kib() {
    let f = Fixture::new();
    let aman = "a".repeat(65_000);
    let lebih = "b".repeat(65_537);
    tulis_tar_mentah(&f.p("aman.tar"), &tar_satu_nama(&aman), false);
    tulis_tar_mentah(&f.p("lebih.tar"), &tar_satu_nama(&lebih), false);
    tulis_tar_mentah(&f.p("lebih.tgz"), &tar_satu_nama(&lebih), true);
    let l = list_entries(&f.p("aman.tar"), TGZ_LIMIT_BAWAAN, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::Ok);
    assert_eq!(l.entries[0].path, aman);
    assert_eq!(read_entry(&f.p("aman.tar"), &aman, 10).unwrap(), b"isi");
    for n in ["lebih.tar", "lebih.tgz"] {
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Rusak, "{n}");
        assert_eq!(read_entry(&f.p(n), &lebih, 10), Err(ArchiveError::Rusak), "{n}");
    }
}

#[test]
fn r21_total_path_bawaan_64_mib_menghentikan_tgz() {
    // 1.100 entri berpath ~64.000 byte = ~70 MB path, terkompresi kecil di disk.
    let f = Fixture::new();
    let mut v = Vec::new();
    for i in 0..1100 {
        let nama = format!("{i:05}{}", "n".repeat(64_000));
        let mut rek = nama.into_bytes();
        rek.push(0);
        v.extend_from_slice(&blok_gnu(b"././@LongLink", rek.len() as u64, b'L'));
        v.extend_from_slice(&rek);
        padding(&mut v);
        tambah_entri(&mut v, b"p", b"");
    }
    akhiri(&mut v);
    tulis_tar_mentah(&f.p("a.tgz"), &v, true);
    let p = f.p("a.tgz");
    let l = dengan_batas(60, move || list_entries(&p, TGZ_LIMIT_BAWAAN, &tak_batal()));
    assert_eq!(l.status, ArchiveStatus::TerlaluBesar);
    assert!(l.entries.is_empty());
}

#[test]
fn r21_total_path_dibatasi_di_keempat_format() {
    let f = Fixture::new();
    let isi: Vec<(String, String)> = (0..4).map(|i| (format!("zeta/{i}-{}", "p".repeat(40)), "x".into())).collect();
    let r: Vec<(&str, &str)> = isi.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let total: u64 = isi.iter().map(|(a, _)| a.len() as u64).sum();
    tulis_zip(&f.p("a.zip"), &r);
    tulis_tar(&f.p("b.tar"), &r);
    let v: Vec<(&str, &[u8])> = r.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("c.tgz"), &v);
    tulis_7z(&f.p("d.7z"), &r);
    for n in ["a.zip", "b.tar", "c.tgz", "d.7z"] {
        let l = list_entries_batas(&f.p(n), TGZ_LIMIT_BAWAAN, usize::MAX, BOM, total, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Ok, "{n}: tepat di batas");
        let l = list_entries_batas(&f.p(n), TGZ_LIMIT_BAWAAN, usize::MAX, BOM, total - 1, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::TerlaluBesar, "{n}");
        assert!(l.entries.is_empty());
    }
    let t = pindai(&f);
    let h = search_archives_batas(&[&t], "zeta", &opsi(), TGZ_LIMIT_BAWAAN, usize::MAX, BOM, total - 1, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 4);
    assert!(h.iter().all(|h| catatan(h) == Some("Tidak diperiksa: terlalu besar")));
}

#[test]
fn r21_tar_gnu_sparse_tidak_bisa_dibaca_sebagai_file() {
    let f = Fixture::new();
    tulis_tar_mentah(&f.p("a.tar"), &sparse_dan_normal(), false);
    tulis_tar_mentah(&f.p("b.tgz"), &sparse_dan_normal(), true);
    for n in ["a.tar", "b.tgz"] {
        let p = f.p(n);
        let r = dengan_batas(10, move || read_entry(&p, "x/jarang.bin", 1_000_000));
        assert_eq!(r, Err(ArchiveError::EntriJarang), "{n}");
    }
    assert_eq!(ArchiveError::EntriJarang.to_string(), "Entri jarang (sparse) di arsip tar belum bisa dibaca");
}

#[test]
fn r21_tar_sparse_terpotong_di_blok_perluasan_rusak() {
    let f = Fixture::new();
    let mut v = sparse_dan_normal();
    v.truncate(512 + 512); // header + satu blok perluasan, blok kedua hilang
    tulis_tar_mentah(&f.p("a.tar"), &v, false);
    tulis_tar_mentah(&f.p("b.tgz"), &v, true);
    for n in ["a.tar", "b.tgz"] {
        let p = f.p(n);
        let l = dengan_batas(10, move || list_entries(&p, TGZ_LIMIT_BAWAAN, &tak_batal()));
        assert_eq!(l.status, ArchiveStatus::Rusak, "{n}");
    }
}
