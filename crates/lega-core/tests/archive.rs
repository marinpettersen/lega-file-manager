//! Pemeriksaan isi arsip (R-20, R-21, R-37, AC-12). Semua fixture dibuat dalam kode di folder sementara.

mod common;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use common::Fixture;
use lega_core::archive::{
    ArchiveError, ArchiveStatus, TGZ_LIMIT_BAWAAN, list_entries, list_entries_batas, read_entry, search_archives,
    search_archives_batas,
};
use lega_core::search::{KindFilter, MatchGroup, SearchOpts};
use lega_core::{ProtectCtx, Tree, scan};

const ISI: &[(&str, &str)] = &[("x/zeta/a.json", "{\"a\":1}"), ("x/b.txt", "halo b"), ("x/zeta-sum.csv", "1,2,3")];

fn tak_batal() -> AtomicBool {
    AtomicBool::new(false)
}

fn ctx_bebas() -> ProtectCtx {
    ProtectCtx::new(Path::new("Q:\\"), Path::new("Q:\\Windows"), Path::new("Q:\\Users\\uji"), Path::new("Q:\\Users"))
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

fn cari(f: &Fixture, kw: &str) -> Vec<lega_core::search::Hit> {
    let t = pindai(f);
    search_archives(&[&t], kw, &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal())
}

fn nama(h: &lega_core::search::Hit) -> String {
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
fn r21_ac12_arsip_rusak() {
    let f = Fixture::new();
    let acak: Vec<u8> = (0..4096u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    for n in ["a.zip", "b.7z", "c.tar", "d.tar.gz", "e.tgz"] {
        fs::write(f.p(n), &acak).unwrap();
        let l = list_entries(&f.p(n), TGZ_LIMIT_BAWAAN, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::Rusak, "{n}");
        assert!(l.entries.is_empty());
    }
    // File tidak ada dan file kosong: Rusak, bukan panik.
    assert_eq!(list_entries(&f.p("hilang.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
    fs::write(f.p("kosong.zip"), b"").unwrap();
    assert_eq!(list_entries(&f.p("kosong.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
    // Zip terpotong.
    tulis_zip(&f.p("potong.zip"), ISI);
    let b = fs::read(f.p("potong.zip")).unwrap();
    fs::write(f.p("potong.zip"), &b[..b.len() / 2]).unwrap();
    assert_eq!(list_entries(&f.p("potong.zip"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);
    // Tar terpotong di tengah entri.
    let isi = vec![0x61u8; 5000];
    let tar = bangun_tar(Vec::new(), &[("x/zeta/besar.bin", &isi)]);
    fs::write(f.p("potong.tar"), &tar[..1024]).unwrap();
    assert_eq!(list_entries(&f.p("potong.tar"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::Rusak);

    // Arsip rusak tampil hanya bila namanya cocok, dengan keterangan.
    let hits = cari(&f, "rusakzeta");
    assert!(hits.is_empty());
    fs::write(f.p("zeta-rusak.zip"), &acak).unwrap();
    let hits = cari(&f, "zeta");
    assert_eq!(hits.len(), 1);
    assert_eq!(nama(&hits[0]), "zeta-rusak.zip");
    assert_eq!(hits[0].archive_note.as_deref(), Some("Arsip rusak"));
    assert_eq!(hits[0].archive_hits, 0);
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

    // Nama arsip tidak cocok: tidak tampil. Nama cocok: tampil dengan keterangan.
    assert!(cari(&f, "zeta").is_empty());
    tulis_zip(&f.p("zeta-kunci.zip"), ISI);
    nyalakan_bit_enkripsi(&f.p("zeta-kunci.zip"));
    let hits = cari(&f, "zeta");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].archive_note.as_deref(), Some("Arsip terkunci (berkata sandi)"));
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
}

#[test]
fn r21_tgz_terlalu_besar() {
    let f = Fixture::new();
    let v: Vec<(&str, &[u8])> = ISI.iter().map(|(n, d)| (*n, d.as_bytes())).collect();
    tulis_tgz(&f.p("zeta.tgz"), &v);
    let l = list_entries(&f.p("zeta.tgz"), 10, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::TerlaluBesar);
    assert!(l.entries.is_empty());
    // Di atas ambang: normal.
    assert_eq!(list_entries(&f.p("zeta.tgz"), 1 << 20, &tak_batal()).status, ArchiveStatus::Ok);
    // Lewat pencarian: catatan Indonesia, hanya karena nama cocok.
    let t = pindai(&f);
    let hits = search_archives(&[&t], "zeta", &opsi(), &ctx_bebas(), 10, &|_, _| {}, &tak_batal());
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].archive_note.as_deref(), Some("Arsip terlalu besar untuk diperiksa"));
    assert!(search_archives(&[&t], "b.txt", &opsi(), &ctx_bebas(), 10, &|_, _| {}, &tak_batal()).is_empty());
}

#[test]
fn r21_bom_tgz_berhenti_cepat_tanpa_alokasi_penuh() {
    let f = Fixture::new();
    // 64 MiB nol: terkompresi kecil, tetapi melewati ambang 1 MiB.
    let nol = vec![0u8; 64 * 1024 * 1024];
    tulis_tgz(&f.p("bom.tar.gz"), &[("bom.bin", &nol)]);
    let ukuran = fs::metadata(f.p("bom.tar.gz")).unwrap().len();
    assert!(ukuran < 1024 * 1024, "fixture harus kecil: {ukuran}");
    let t0 = Instant::now();
    let l = list_entries(&f.p("bom.tar.gz"), 1024 * 1024, &tak_batal());
    assert_eq!(l.status, ArchiveStatus::TerlaluBesar);
    assert!(l.entries.is_empty());
    assert!(t0.elapsed().as_secs() < 5, "terlalu lama: {:?}", t0.elapsed());
    // read_entry juga berhenti di ambang yang sama.
    let r = lega_core::archive::read_entry_limit(&f.p("bom.tar.gz"), "tidak/ada", 10, 1024 * 1024);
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
        assert_eq!(list_entries_batas(&f.p(n), TGZ_LIMIT_BAWAAN, 6, &tak_batal()).status, ArchiveStatus::Ok, "{n}");
        let l = list_entries_batas(&f.p(n), TGZ_LIMIT_BAWAAN, 5, &tak_batal());
        assert_eq!(l.status, ArchiveStatus::TerlaluBesar, "{n}");
        assert!(l.entries.is_empty());
    }
    let t = pindai(&f);
    let h = search_archives_batas(&[&t], "zeta", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, 5, &|_, _| {}, &tak_batal());
    assert!(h.is_empty(), "nama arsip tidak cocok, jadi tidak tampil");
    let h = search_archives_batas(&[&t], "d.7z", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, 5, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].archive_note.as_deref(), Some("Arsip terlalu besar untuk diperiksa"));
}

#[test]
fn r21_format_tidak_didukung() {
    let f = Fixture::new();
    fs::write(f.p("zeta.rar"), b"Rar!\x1a\x07\x00 isi").unwrap();
    fs::write(f.p("lain.rar"), b"Rar!").unwrap();
    assert_eq!(list_entries(&f.p("zeta.rar"), TGZ_LIMIT_BAWAAN, &tak_batal()).status, ArchiveStatus::TidakDidukung);
    let hits = cari(&f, "zeta");
    assert_eq!(hits.len(), 1);
    assert_eq!(nama(&hits[0]), "zeta.rar");
    assert_eq!(hits[0].archive_note.as_deref(), Some("Format arsip belum didukung"));
    assert_eq!(read_entry(&f.p("zeta.rar"), "a", 10), Err(ArchiveError::TidakDidukung));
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
fn r37_baca_satu_entri() {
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
    let e = ArchiveError::TerlaluBesar;
    assert_eq!(e.to_string(), "Entri terlalu besar untuk dibaca");
}

#[test]
fn r37_entri_folder_dan_arsip_rusak() {
    let f = Fixture::new();
    let mut w = zip::ZipWriter::new(File::create(f.p("a.zip")).unwrap());
    w.add_directory("x/zeta/", zip::write::SimpleFileOptions::default()).unwrap();
    w.finish().unwrap();
    assert_eq!(read_entry(&f.p("a.zip"), "x/zeta/", 10), Err(ArchiveError::BukanFile));
    fs::write(f.p("r.zip"), b"bukan zip").unwrap();
    assert_eq!(read_entry(&f.p("r.zip"), "a", 10), Err(ArchiveError::Rusak));
    assert_eq!(read_entry(&f.p("hilang.tar"), "a", 10), Err(ArchiveError::Rusak));
}

#[test]
fn r37_ukuran_tertulis_tidak_dipercaya() {
    // Header zip menulis ukuran kecil, data nyata besar: tidak boleh melewati `max`.
    let f = Fixture::new();
    let besar = "a".repeat(5000);
    tulis_zip(&f.p("a.zip"), &[("x.txt", besar.as_str())]);
    let mut b = fs::read(f.p("a.zip")).unwrap();
    // Perkecil "ukuran asli" di header pusat (offset 24) dan lokal (offset 22) jadi 10.
    for i in 0..b.len() - 30 {
        if b[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            b[i + 24..i + 28].copy_from_slice(&10u32.to_le_bytes());
        } else if b[i..i + 4] == [0x50, 0x4b, 0x03, 0x04] {
            b[i + 22..i + 26].copy_from_slice(&10u32.to_le_bytes());
        }
    }
    fs::write(f.p("a.zip"), b).unwrap();
    let r = read_entry(&f.p("a.zip"), "x.txt", 100);
    assert!(
        matches!(r, Err(ArchiveError::TerlaluBesar) | Err(ArchiveError::Rusak)),
        "tidak boleh mengembalikan lebih dari max: {r:?}"
    );
}

#[test]
fn r21_arsip_terlindungi_dikecualikan() {
    let f = Fixture::new();
    f.dir("Windows");
    f.dir("bebas");
    tulis_zip(&f.p("Windows/zeta.zip"), ISI);
    tulis_zip(&f.p("bebas/zeta.zip"), ISI);
    let t = pindai(&f);
    // Konteks yang menganggap folder "Windows" di fixture sebagai folder Windows.
    let root = f.p("Windows");
    let mut drive = PathBuf::new();
    for c in root.components().take(2) {
        drive.push(c.as_os_str());
    }
    // Profil aktif = profil yang memuat folder sementara (bila di bawah Users), supaya hanya
    // "Windows" yang terlindungi.
    let profil: PathBuf = root.components().take(4).collect();
    let profil = if profil.starts_with(drive.join("Users")) { profil } else { drive.join("Users").join("uji") };
    let ctx = ProtectCtx::new(&drive, &root, &profil, &drive.join("Users"));
    let h = search_archives(&[&t], "zeta", &opsi(), &ctx, TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 1);
    assert!(h[0].path.ends_with("bebas\\zeta.zip") || h[0].path.ends_with("bebas/zeta.zip"));
    let h = search_archives(&[&t], "zeta", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 2);
}

#[test]
fn r21_pencarian_menghormati_opsi_dan_node_terhapus() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), ISI);
    tulis_zip(&f.p("b.zip"), ISI);
    let mut t = pindai(&f);
    let o = SearchOpts { archives: false, ..opsi() };
    assert!(search_archives(&[&t], "zeta", &o, &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    let o = SearchOpts { kind: KindFilter::Folder, ..opsi() };
    assert!(search_archives(&[&t], "zeta", &o, &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    let o = SearchOpts { drives: Some(vec![]), ..opsi() };
    assert!(search_archives(&[&t], "zeta", &o, &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    assert!(search_archives(&[&t], "  ", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal()).is_empty());
    let id = (0..t.nodes.len()).map(|i| lega_core::NodeId(i as u32)).find(|&i| &*t.node(i).name == "a.zip").unwrap();
    t.apply_removed(&[id]);
    let h = search_archives(&[&t], "zeta", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 1);
    assert_eq!(nama(&h[0]), "b.zip");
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
    let h = search_archives(&[&t], "zeta", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|d, tot| {
        akhir.store(d, Ordering::SeqCst);
        total_lihat.store(tot, Ordering::SeqCst);
        panggilan.fetch_add(1, Ordering::SeqCst);
    }, &tak_batal());
    assert_eq!(h.len(), 8);
    assert_eq!(akhir.load(Ordering::SeqCst), 8, "panggilan akhir = selesai semua");
    assert_eq!(total_lihat.load(Ordering::SeqCst), 8);
    assert!(panggilan.load(Ordering::SeqCst) <= 2, "dibatasi 100 ms: {}", panggilan.load(Ordering::SeqCst));

    // Batal sebelum mulai: tanpa hasil, tetap ada panggilan akhir.
    let batal = AtomicBool::new(true);
    akhir.store(u64::MAX, Ordering::SeqCst);
    let h = search_archives(&[&t], "zeta", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|d, _| akhir.store(d, Ordering::SeqCst), &batal);
    assert!(h.is_empty());
    assert_eq!(akhir.load(Ordering::SeqCst), 0);

    // list_entries berhenti saat dibatalkan (tar.gz dibatalkan di tengah pembacaan).
    let nol = vec![0u8; 8 * 1024 * 1024];
    tulis_tgz(&f.p("b.tgz"), &[("n", &nol)]);
    let l = list_entries(&f.p("b.tgz"), TGZ_LIMIT_BAWAAN, &batal);
    assert!(l.entries.is_empty());
}

#[test]
fn r21_hit_berasal_dari_pohon_yang_benar() {
    let f1 = Fixture::new();
    let f2 = Fixture::new();
    tulis_zip(&f2.p("dua.zip"), ISI);
    let (t1, t2) = (pindai(&f1), pindai(&f2));
    let h = search_archives(&[&t1, &t2], "zeta", &opsi(), &ctx_bebas(), TGZ_LIMIT_BAWAAN, &|_, _| {}, &tak_batal());
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].tree_idx, 1);
    assert_eq!(h[0].path, t2.path_of(h[0].id));
    assert_eq!(h[0].size, fs::metadata(f2.p("dua.zip")).unwrap().len());
}
