//! Pratinjau isi file (R-36, R-37, AC-20) dan Shell. Semua fixture sintetis di folder sementara; tidak ada
//! uji yang membuka aplikasi atau jendela Explorer.

mod common;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use common::Fixture;
use lega_core::archive::{ArchiveError, ArchiveStatus, TGZ_LIMIT_BAWAAN, read_entry, read_entry_cancel};
use lega_core::preview::{
    JenisInline, MAKS_BARIS, MAKS_KARAKTER_PARAGRAF, MAKS_KOLOM, MAKS_PARAGRAF, MAKS_TEKS, Opsi, PengaitUji, Pool, Preview, base64, dimensi_gambar, jalur_biasa, preview, preview_opsi,
    rentang_kata_kunci, teks_dari_bytes,
};
use lega_core::shell;

// ---------------------------------------------------------------------------------------------
// Alat bantu
// ---------------------------------------------------------------------------------------------

/// Jalankan `f` di thread lain dan gagalkan test bila melewati `detik` (jaga dari hang).
fn dengan_batas<T: Send + 'static>(detik: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(detik)).expect("test melewati batas waktu")
}

fn thumb_ada(_: &Path, _: u32) -> Option<Vec<u8>> {
    Some(vec![1, 2, 3])
}

fn thumb_tidak(_: &Path, _: u32) -> Option<Vec<u8>> {
    None
}

fn opsi_dasar(anggaran: Duration, pool: &'static Pool) -> Opsi {
    Opsi { anggaran, pool, thumbnail: thumb_ada, pengait: PengaitUji::Tidak }
}

/// Pratinjau dengan anggaran longgar (10 detik), pool sendiri, dan thumbnail Shell palsu.
fn pv(path: &Path, kw: Option<&str>, entry: Option<&str>) -> Preview {
    let (p, kw, entry) = (path.to_path_buf(), kw.map(str::to_owned), entry.map(str::to_owned));
    dengan_batas(30, move || preview_opsi(&p, kw.as_deref(), entry.as_deref(), opsi_dasar(Duration::from_secs(10), Pool::baru(4))))
}

fn pv_thumb(path: &Path, thumb: fn(&Path, u32) -> Option<Vec<u8>>) -> Preview {
    let p = path.to_path_buf();
    dengan_batas(30, move || {
        preview_opsi(&p, None, None, Opsi { anggaran: Duration::from_secs(10), pool: Pool::baru(4), thumbnail: thumb, pengait: PengaitUji::Tidak })
    })
}

fn tulis_zip(path: &Path, isi: &[(&str, &[u8])]) {
    let mut w = zip::ZipWriter::new(File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, d) in isi {
        w.start_file(*n, o).unwrap();
        w.write_all(d).unwrap();
    }
    w.finish().unwrap();
}

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn dokumen_docx(isi: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"{NS_W}\"><w:body>{isi}</w:body></w:document>")
}

fn par(teks: &str) -> String {
    format!("<w:p><w:r><w:t>{teks}</w:t></w:r></w:p>")
}

fn tulis_docx(path: &Path, document_xml: &str) {
    tulis_zip(path, &[("[Content_Types].xml", b"<Types/>"), ("word/document.xml", document_xml.as_bytes())]);
}

/// Tulis zip dengan satu bagian yang diulang sampai `total` byte (tanpa menampung semuanya di memori).
fn tulis_zip_bom(path: &Path, nama: &str, kepala: &str, potongan: &str, ekor: &str, total: usize) {
    let mut w = zip::ZipWriter::new(File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    w.start_file(nama, o).unwrap();
    w.write_all(kepala.as_bytes()).unwrap();
    let blok = potongan.repeat(4096 / potongan.len().max(1) + 1);
    let mut tulis = 0;
    while tulis < total {
        w.write_all(blok.as_bytes()).unwrap();
        tulis += blok.len();
    }
    w.write_all(ekor.as_bytes()).unwrap();
    w.finish().unwrap();
}

fn tulis_tar(path: &Path, isi: &[(&str, &[u8])]) {
    let mut b = tar::Builder::new(File::create(path).unwrap());
    for (n, d) in isi {
        let mut h = tar::Header::new_gnu();
        h.set_size(d.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, n, *d).unwrap();
    }
    b.into_inner().unwrap();
}

fn tulis_tgz(path: &Path, isi: &[(&str, &[u8])]) {
    let gz = flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::default());
    let mut b = tar::Builder::new(gz);
    for (n, d) in isi {
        let mut h = tar::Header::new_gnu();
        h.set_size(d.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, n, *d).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap();
}

fn tulis_7z(path: &Path, isi: &[(&str, &[u8])]) {
    let mut w = sevenz_rust2::ArchiveWriter::create(path).unwrap();
    for (n, d) in isi {
        w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(n), Some(*d)).unwrap();
    }
    w.finish().unwrap();
}

#[cfg(windows)]
fn tandai_hanya_online(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW};
    use windows::core::PCWSTR;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_OFFLINE).expect("set atribut") };
}

fn png_polos(w: u32, h: u32) -> Vec<u8> {
    shell::bgra_ke_png(w, h, &vec![200u8; w as usize * h as usize * 4], false).unwrap()
}

fn gif_polos(w: u16, h: u16) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.extend_from_slice(&w.to_le_bytes());
    v.extend_from_slice(&h.to_le_bytes());
    v.extend_from_slice(&[0, 0, 0, 0x3B]);
    v
}

fn bmp_polos(w: i32, h: i32) -> Vec<u8> {
    let mut v = b"BM".to_vec();
    v.extend_from_slice(&[0; 8]); // ukuran file + cadangan
    v.extend_from_slice(&54u32.to_le_bytes()); // offset data
    v.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
    v.extend_from_slice(&w.to_le_bytes());
    v.extend_from_slice(&h.to_le_bytes());
    v.extend_from_slice(&[1, 0, 24, 0]);
    v.extend_from_slice(&[0; 24]);
    v
}

fn webp_vp8x(w: u32, h: u32) -> Vec<u8> {
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&22u32.to_le_bytes());
    v.extend_from_slice(b"WEBPVP8X");
    v.extend_from_slice(&10u32.to_le_bytes());
    v.extend_from_slice(&[0, 0, 0, 0]);
    v.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
    v.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
    v
}

fn webp_vp8l(w: u32, h: u32) -> Vec<u8> {
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&20u32.to_le_bytes());
    v.extend_from_slice(b"WEBPVP8L");
    v.extend_from_slice(&5u32.to_le_bytes());
    v.push(0x2F);
    v.extend_from_slice(&((w - 1) | ((h - 1) << 14)).to_le_bytes());
    v
}

fn webp_vp8(w: u16, h: u16) -> Vec<u8> {
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&22u32.to_le_bytes());
    v.extend_from_slice(b"WEBPVP8 ");
    v.extend_from_slice(&10u32.to_le_bytes());
    v.extend_from_slice(&[0x10, 0, 0, 0x9D, 0x01, 0x2A]);
    v.extend_from_slice(&w.to_le_bytes());
    v.extend_from_slice(&h.to_le_bytes());
    v
}

fn entri_tiff(tag: u16, tipe: u16, jumlah: u32, nilai: u32) -> Vec<u8> {
    let mut v = tag.to_le_bytes().to_vec();
    v.extend_from_slice(&tipe.to_le_bytes());
    v.extend_from_slice(&jumlah.to_le_bytes());
    v.extend_from_slice(&nilai.to_le_bytes());
    v
}

/// JPEG kecil: APP1 EXIF (Make, Model, DateTimeOriginal, PixelX/YDimension) dan, bila `sof` diisi, SOF0.
fn jpeg_exif(make: &str, model: &str, taken: &str, ex_w: u32, ex_h: u32, sof: Option<(u16, u16)>, orient: u16) -> Vec<u8> {
    let z = |s: &str| [s.as_bytes(), &[0]].concat();
    let (make, model, taken) = (z(make), z(model), z(taken));
    // Nilai <= 4 byte disimpan langsung di entri; yang lebih panjang di area data, sesudah IFD0
    // (di 8: 2 + 4*12 + 4 = 54 byte, jadi data mulai di 62).
    let mut data: Vec<u8> = vec![];
    let nilai = |s: &Vec<u8>, data: &mut Vec<u8>| -> u32 {
        if s.len() <= 4 {
            u32::from_le_bytes([s[0], *s.get(1).unwrap_or(&0), *s.get(2).unwrap_or(&0), *s.get(3).unwrap_or(&0)])
        } else {
            let o = 62 + data.len() as u32;
            data.extend(s);
            o
        }
    };
    let v_make = nilai(&make, &mut data);
    let v_model = nilai(&model, &mut data);
    while data.len() % 2 == 1 {
        data.push(0);
    }
    let off_exif = 62 + data.len() as u32;
    let off_taken = off_exif + 2 + 3 * 12 + 4;
    let mut t = b"II*\0".to_vec();
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&4u16.to_le_bytes());
    t.extend(entri_tiff(0x010F, 2, make.len() as u32, v_make));
    t.extend(entri_tiff(0x0110, 2, model.len() as u32, v_model));
    t.extend(entri_tiff(0x0112, 3, 1, u32::from(orient)));
    t.extend(entri_tiff(0x8769, 4, 1, off_exif));
    t.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(t.len(), 62);
    t.extend(&data);
    t.extend_from_slice(&3u16.to_le_bytes());
    t.extend(entri_tiff(0x9003, 2, taken.len() as u32, off_taken));
    t.extend(entri_tiff(0xA002, 4, 1, ex_w));
    t.extend(entri_tiff(0xA003, 4, 1, ex_h));
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend(&taken);
    let mut j = vec![0xFF, 0xD8, 0xFF, 0xE1];
    j.extend_from_slice(&((t.len() + 8) as u16).to_be_bytes());
    j.extend_from_slice(b"Exif\0\0");
    j.extend(t);
    if let Some((w, h)) = sof {
        j.extend_from_slice(&[0xFF, 0xC0, 0, 17, 8]);
        j.extend_from_slice(&h.to_be_bytes());
        j.extend_from_slice(&w.to_be_bytes());
        j.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    }
    j.extend_from_slice(&[0xFF, 0xD9]);
    j
}

fn jpeg_polos(w: u16, h: u16, app_besar: usize) -> Vec<u8> {
    let mut j = vec![0xFF, 0xD8];
    if app_besar > 0 {
        j.extend_from_slice(&[0xFF, 0xE2]);
        j.extend_from_slice(&((app_besar + 2) as u16).to_be_bytes());
        j.extend(vec![7u8; app_besar]);
    }
    j.extend_from_slice(&[0xFF, 0xC2, 0, 11, 8]);
    j.extend_from_slice(&h.to_be_bytes());
    j.extend_from_slice(&w.to_be_bytes());
    j.extend_from_slice(&[1, 1, 0x11, 0]);
    j.extend_from_slice(&[0xFF, 0xD9]);
    j
}

// ---------------------------------------------------------------------------------------------
// Teks
// ---------------------------------------------------------------------------------------------

#[test]
fn r36_r37_ac20_teks_dibatasi_64kb() {
    let f = Fixture::new();
    let p = f.p("besar.txt");
    fs::write(&p, "abcdefghij".repeat(10_240)).unwrap(); // 100 KB
    let Preview::Teks { content, truncated, hits, .. } = pv(&p, None, None) else { panic!("harus Teks") };
    assert!(truncated);
    assert_eq!(content.len(), MAKS_TEKS);
    assert_eq!(hits, 0);
}

#[test]
fn r36_r37_teks_dipotong_di_batas_karakter() {
    let f = Fixture::new();
    let p = f.p("utf8.txt");
    // 1 byte + "é" (2 byte) berulang: byte ke-65536 jatuh di tengah satu karakter.
    let mut isi = String::from("a");
    isi.push_str(&"é".repeat(40_000));
    fs::write(&p, &isi).unwrap();
    let Preview::Teks { content, truncated, .. } = pv(&p, None, None) else { panic!("harus Teks") };
    assert!(truncated);
    assert!(content.len() <= MAKS_TEKS);
    assert_eq!(content.len(), MAKS_TEKS - 1, "karakter yang terpotong dibuang utuh");
    assert!(!content.contains('\u{FFFD}'));
    assert!(content.ends_with('é'));
    // Emoji (4 byte) terpotong setelah 3 byte: sisanya dibuang, bukan jadi satu karakter pengganti.
    let q = f.p("emoji.txt");
    fs::write(&q, format!("{}😀tail", "a".repeat(MAKS_TEKS - 3))).unwrap();
    let Preview::Teks { content, truncated, .. } = pv(&q, None, None) else { panic!("harus Teks") };
    assert!(truncated);
    assert_eq!(content, "a".repeat(MAKS_TEKS - 3));
}

#[test]
fn r37_teks_kecil_tidak_terpotong() {
    let f = Fixture::new();
    let p = f.p("kecil.md");
    fs::write(&p, "halo\ndunia").unwrap();
    assert_eq!(pv(&p, None, None), Preview::Teks { content: "halo\ndunia".into(), truncated: false, hits: 0, ranges: vec![] });
    let kosong = f.p("kosong.txt");
    fs::write(&kosong, "").unwrap();
    assert_eq!(pv(&kosong, None, None), Preview::Teks { content: String::new(), truncated: false, hits: 0, ranges: vec![] });
}

#[test]
fn r37_teks_ekstensi_teks_dan_kode_umum() {
    let f = Fixture::new();
    for ext in ["txt", "md", "csv", "json", "log", "rs", "py", "js", "ts", "html", "css", "toml", "yaml", "xml", "sql", "TXT"] {
        let p = f.p(&format!("a.{ext}"));
        fs::write(&p, "isi").unwrap();
        assert!(matches!(pv(&p, None, None), Preview::Teks { .. }), "ekstensi {ext}");
    }
}

#[test]
fn r37_teks_utf8_bom_dibuang() {
    let r = teks_dari_bytes(b"\xEF\xBB\xBFhalo zeta", Some("zeta"));
    assert_eq!(r, Preview::Teks { content: "halo zeta".into(), truncated: false, hits: 1, ranges: vec![[5, 9]] });
}

#[test]
fn r37_teks_utf16_dengan_bom() {
    let f = Fixture::new();
    let teks = "Zeta é 😀 zeta";
    let mut le = vec![0xFF, 0xFE];
    le.extend(teks.encode_utf16().flat_map(u16::to_le_bytes));
    let mut be = vec![0xFE, 0xFF];
    be.extend(teks.encode_utf16().flat_map(u16::to_be_bytes));
    for (nama, bytes) in [("le.txt", le), ("be.txt", be)] {
        let p = f.p(nama);
        fs::write(&p, bytes).unwrap();
        assert_eq!(pv(&p, Some("zeta"), None), Preview::Teks { content: teks.into(), truncated: false, hits: 2, ranges: vec![[0, 4], [10, 14]] }, "{nama}");
    }
}

#[test]
fn r37_teks_utf16_terpotong_di_tengah_pasangan_surogat() {
    // 32.767 unit "a" + 😀 (pasangan surogat) memotong tepat setelah surogat tinggi pada 64 KiB.
    let mut b = vec![0xFF, 0xFE];
    b.extend("a".repeat(32_766).encode_utf16().flat_map(u16::to_le_bytes));
    b.extend("😀".encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(b.len(), MAKS_TEKS + 2);
    let Preview::Teks { content, truncated, .. } = teks_dari_bytes(&b, None) else { panic!() };
    assert!(truncated);
    assert!(!content.contains('\u{FFFD}'), "separuh pasangan surogat dibuang, bukan jadi karakter pengganti");
    assert_eq!(content.len(), 32_766);
}

#[test]
fn r37_teks_nul_bukan_utf16_adalah_biner() {
    let f = Fixture::new();
    let p = f.p("biner.txt");
    fs::write(&p, b"MZ\x90\x00\x03\x00\x00\x00data").unwrap();
    assert_eq!(pv(&p, None, None), Preview::Meta { note: "Tidak dipratinjau: file biner".into() });
}

#[test]
fn r37_teks_bukan_utf8_didekode_lossy() {
    let f = Fixture::new();
    let p = f.p("latin1.txt");
    fs::write(&p, b"caf\xE9 zeta \xFF\xFE").unwrap(); // `\xFF\xFE` di tengah bukan BOM
    let Preview::Teks { content, hits, .. } = pv(&p, Some("zeta"), None) else { panic!("harus Teks") };
    assert!(content.starts_with("caf\u{FFFD} zeta"));
    assert_eq!(hits, 1);
    // Bahkan ledakan karakter pengganti (tiap byte jadi 3 byte) tidak melewati 64 KiB.
    let Preview::Teks { content, truncated, .. } = teks_dari_bytes(&vec![0xFFu8; MAKS_TEKS], None) else { panic!() };
    assert!(content.len() <= MAKS_TEKS);
    assert!(truncated);
}

#[test]
fn ac20_r37_kata_kunci_dihitung_tanpa_beda_huruf_dan_aksen() {
    let f = Fixture::new();
    let p = f.p("zeta.txt");
    fs::write(&p, "Zeta ZETA zéta zeta-zeta dan lain").unwrap();
    let Preview::Teks { hits, .. } = pv(&p, Some("ZETA"), None) else { panic!() };
    assert_eq!(hits, 5);
    let Preview::Teks { hits, .. } = pv(&p, Some("zéta"), None) else { panic!() };
    assert_eq!(hits, 5, "kata kunci juga dinormalkan");
    let Preview::Teks { hits, .. } = pv(&p, Some("tidak ada"), None) else { panic!() };
    assert_eq!(hits, 0);
}

#[test]
fn r37_kata_kunci_kosong_atau_tidak_ada_menghasilkan_nol() {
    let f = Fixture::new();
    let p = f.p("a.txt");
    fs::write(&p, "zeta zeta").unwrap();
    for kw in [None, Some("")] {
        let Preview::Teks { hits, .. } = pv(&p, kw, None) else { panic!() };
        assert_eq!(hits, 0, "{kw:?}");
    }
}

#[test]
fn r37_hits_dihitung_pada_teks_yang_dikembalikan() {
    // Kemunculan di luar 64 KiB pertama tidak dihitung.
    let f = Fixture::new();
    let p = f.p("a.txt");
    let isi = format!("zeta {}zeta", " ".repeat(MAKS_TEKS));
    fs::write(&p, isi).unwrap();
    let Preview::Teks { hits, truncated, .. } = pv(&p, Some("zeta"), None) else { panic!() };
    assert!(truncated);
    assert_eq!(hits, 1);
}

// ---------------------------------------------------------------------------------------------
// docx
// ---------------------------------------------------------------------------------------------

#[test]
fn r37_ac20_docx_paragraf_dan_sorot() {
    let f = Fixture::new();
    let p = f.p("laporan.docx");
    tulis_docx(&p, &dokumen_docx(&format!("{}{}", par("Halo Zeta dunia"), par("zeta kedua dan ZETA"))));
    let Preview::Docx { paragraphs, hits, truncated, .. } = pv(&p, Some("zeta"), None) else { panic!("harus Docx") };
    assert_eq!(paragraphs, ["Halo Zeta dunia", "zeta kedua dan ZETA"]);
    assert_eq!(hits, 3);
    assert!(!truncated);
}

#[test]
fn r37_docx_run_terpisah_tab_entitas_dan_prefiks_lain() {
    let f = Fixture::new();
    let p = f.p("a.docx");
    // Tiga run dalam satu paragraf, tab, entitas bawaan dan rujukan karakter, teks terhapus tidak ikut,
    // paragraf kosong dilewati, prefiks namespace bukan `w:`.
    let isi = "<x:p><x:r><x:t>Ab</x:t></x:r><x:r><x:tab/><x:t xml:space=\"preserve\"> &amp; &#65;&lt;</x:t></x:r><x:r><x:delText>HAPUS</x:delText></x:r></x:p>\
               <x:p></x:p><x:p><x:r><x:t>kedua</x:t></x:r></x:p>";
    let xml = format!("<x:document xmlns:x=\"{NS_W}\"><x:body>{isi}</x:body></x:document>");
    tulis_docx(&p, &xml);
    let Preview::Docx { paragraphs, .. } = pv(&p, None, None) else { panic!() };
    assert_eq!(paragraphs, ["Ab\t & A<", "kedua"]);
}

#[test]
fn r37_docx_tidak_memperluas_dtd_dan_entitas_eksternal() {
    let f = Fixture::new();
    let rahasia = f.p("rahasia.txt");
    fs::write(&rahasia, "ISI-RAHASIA-XXE").unwrap();
    let uri = format!("file:///{}", rahasia.to_string_lossy().replace('\\', "/"));
    let xml = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE d [<!ENTITY xxe SYSTEM \"{uri}\"><!ENTITY a \"LOL\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\">]>\
         <w:document xmlns:w=\"{NS_W}\"><w:body><w:p><w:r><w:t>x&xxe;y&b;z</w:t></w:r></w:p></w:body></w:document>"
    );
    let p = f.p("xxe.docx");
    tulis_docx(&p, &xml);
    let Preview::Docx { paragraphs, .. } = pv(&p, None, None) else { panic!() };
    let semua = paragraphs.join("|");
    assert!(!semua.contains("ISI-RAHASIA-XXE"), "entitas eksternal tidak boleh dibaca: {semua}");
    assert!(!semua.contains("LOL"), "entitas internal tidak boleh diperluas: {semua}");
    assert_eq!(semua, "xyz");
}

#[test]
fn r37_docx_rusak_menjadi_meta() {
    let f = Fixture::new();
    // Bukan zip sama sekali (mis. docx terenkripsi berbentuk OLE).
    let a = f.p("bukan_zip.docx");
    fs::write(&a, b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 bukan zip").unwrap();
    assert!(matches!(pv(&a, None, None), Preview::Meta { .. }));
    // Zip valid tanpa word/document.xml.
    let b = f.p("kosong.docx");
    tulis_zip(&b, &[("lain.xml", b"<a/>")]);
    assert!(matches!(pv(&b, None, None), Preview::Meta { .. }));
    // Zip terpotong di tengah.
    let c = f.p("potong.docx");
    tulis_docx(&c, &dokumen_docx(&par("isi")));
    let bytes = fs::read(&c).unwrap();
    fs::write(&c, &bytes[..bytes.len() / 2]).unwrap();
    assert!(matches!(pv(&c, None, None), Preview::Meta { .. }));
    // XML rusak di tengah: paragraf sebelum kerusakan tetap tampil, tanpa panik.
    let d = f.p("xmlrusak.docx");
    tulis_docx(&d, &format!("<w:document xmlns:w=\"{NS_W}\"><w:body>{}<w:p><w:r><w:t>x</w:q></w:p>", par("sebelum")));
    let Preview::Docx { paragraphs, .. } = pv(&d, None, None) else { panic!() };
    assert_eq!(paragraphs.first().map(String::as_str), Some("sebelum"));
}

#[test]
fn r36_r37_docx_bom_zip_dibatasi() {
    let f = Fixture::new();
    // 96 MB hasil dekompresi dari berkas kecil; hanya 16 MiB pertama yang boleh dibaca, dan paling
    // banyak 1000 paragraf yang dikembalikan.
    let p = f.p("bom.docx");
    let kepala = format!("<w:document xmlns:w=\"{NS_W}\"><w:body>");
    tulis_zip_bom(&p, "word/document.xml", &kepala, "<w:p><w:r><w:t>baris</w:t></w:r></w:p>", "</w:body></w:document>", 96 * 1024 * 1024);
    assert!(fs::metadata(&p).unwrap().len() < 8 * 1024 * 1024, "fixture harus kecil di disk");
    let mulai = Instant::now();
    let Preview::Docx { paragraphs, truncated, .. } = pv(&p, Some("baris"), None) else { panic!("harus Docx") };
    assert!(mulai.elapsed() < Duration::from_secs(10));
    assert!(truncated);
    assert!(paragraphs.len() <= MAKS_PARAGRAF);
    assert_eq!(paragraphs.len(), MAKS_PARAGRAF);
}

#[test]
fn r36_r37_docx_dan_xlsx_bagian_dibatasi_16_mib_hasil_dekompresi() {
    // Isi nyata kecil, lalu 48 MB spasi: tidak ada batas paragraf/baris yang tercapai, jadi hanya batas
    // byte hasil dekompresi (16 MiB) yang menghentikan pembacaan, dan hasilnya ditandai terpotong.
    let f = Fixture::new();
    let d = f.p("spasi.docx");
    let kepala = format!("<w:document xmlns:w=\"{NS_W}\"><w:body>{}", par("satu"));
    tulis_zip_bom(&d, "word/document.xml", &kepala, " ", "</w:body></w:document>", 48 * 1024 * 1024);
    let Preview::Docx { paragraphs, truncated, .. } = pv(&d, None, None) else { panic!("harus Docx") };
    assert_eq!(paragraphs, ["satu"]);
    assert!(truncated, "bagian XML melewati 16 MiB");
    let x = f.p("spasi.xlsx");
    let kepala = format!("<worksheet xmlns=\"{NS_S}\"><sheetData><row><c t=\"inlineStr\"><is><t>a</t></is></c></row>");
    tulis_zip_bom(&x, "xl/worksheets/sheet1.xml", &kepala, " ", "</sheetData></worksheet>", 48 * 1024 * 1024);
    let Preview::Sheet { rows, truncated } = pv(&x, None, None) else { panic!("harus Sheet") };
    assert_eq!(rows, [["a"]]);
    assert!(truncated, "bagian XML melewati 16 MiB");
    // Dokumen biasa (jauh di bawah batas) tidak ditandai terpotong.
    let k = f.p("kecil.docx");
    tulis_docx(&k, &dokumen_docx(&par("satu")));
    assert!(matches!(pv(&k, None, None), Preview::Docx { truncated: false, .. }));
}

#[test]
fn r36_r37_docx_satu_paragraf_raksasa_dibatasi() {
    let f = Fixture::new();
    let p = f.p("raksasa.docx");
    let kepala = format!("<w:document xmlns:w=\"{NS_W}\"><w:body><w:p><w:r><w:t>");
    // 48 MB teks dalam satu <w:t>: dibaca paling banyak 16 MiB dan dipotong jadi 2000 karakter.
    tulis_zip_bom(&p, "word/document.xml", &kepala, "kata ", "</w:t></w:r></w:p></w:body></w:document>", 48 * 1024 * 1024);
    let Preview::Docx { paragraphs, truncated, .. } = pv(&p, None, None) else { panic!("harus Docx") };
    assert!(truncated);
    assert_eq!(paragraphs.len(), 1);
    assert_eq!(paragraphs[0].chars().count(), MAKS_KARAKTER_PARAGRAF - 1, "dipotong lalu dirapikan (spasi ujung dibuang)");
}

#[test]
fn r36_r37_docx_total_karakter_dibatasi() {
    let f = Fixture::new();
    let p = f.p("panjang.docx");
    let satu = par(&"x".repeat(MAKS_KARAKTER_PARAGRAF));
    tulis_docx(&p, &dokumen_docx(&satu.repeat(500)));
    let Preview::Docx { paragraphs, truncated, .. } = pv(&p, None, None) else { panic!() };
    assert!(truncated);
    assert!(paragraphs.iter().map(|p| p.chars().count()).sum::<usize>() <= 200_000 + MAKS_KARAKTER_PARAGRAF);
    assert!(paragraphs.len() < 500);
}

// ---------------------------------------------------------------------------------------------
// xlsx
// ---------------------------------------------------------------------------------------------

const NS_S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn buku(sheet_pertama: &str, sheet_kedua: &str) -> String {
    format!(
        "<workbook xmlns=\"{NS_S}\" xmlns:r=\"{NS_R}\"><sheets><sheet name=\"A\" sheetId=\"1\" r:id=\"{sheet_pertama}\"/><sheet name=\"B\" sheetId=\"2\" r:id=\"{sheet_kedua}\"/></sheets></workbook>"
    )
}

const RELASI: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
    <Relationship Id=\"rId1\" Type=\"x\" Target=\"worksheets/sheet1.xml\"/>\
    <Relationship Id=\"rId2\" Type=\"x\" Target=\"/xl/worksheets/sheet2.xml\"/></Relationships>";

const GAYA: &str = "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
    <numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"dd/mm/yyyy\"/></numFmts>\
    <cellStyleXfs count=\"1\"><xf numFmtId=\"14\"/></cellStyleXfs>\
    <cellXfs count=\"3\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/></cellXfs></styleSheet>";

fn lembar(baris: &str) -> String {
    format!("<worksheet xmlns=\"{NS_S}\"><sheetData>{baris}</sheetData></worksheet>")
}

fn tulis_xlsx(path: &Path, sheet1: &str, sheet2: &str, bersama: &str) {
    tulis_zip(
        path,
        &[
            ("xl/workbook.xml", buku("rId1", "rId2").as_bytes()),
            ("xl/_rels/workbook.xml.rels", RELASI.as_bytes()),
            ("xl/styles.xml", GAYA.as_bytes()),
            ("xl/sharedStrings.xml", bersama.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet1.as_bytes()),
            ("xl/worksheets/sheet2.xml", sheet2.as_bytes()),
        ],
    );
}

fn string_bersama(isi: &[&str]) -> String {
    let si: String = isi.iter().map(|s| format!("<si><t>{s}</t></si>")).collect();
    format!("<sst xmlns=\"{NS_S}\">{si}</sst>")
}

#[test]
fn r37_xlsx_20_baris() {
    let f = Fixture::new();
    let p = f.p("data.xlsx");
    let mut baris = String::new();
    for r in 1..=30 {
        baris.push_str(&format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"s\"><v>{}</v></c><c r=\"B{r}\"><v>{r}.5</v></c></row>", r % 2));
    }
    tulis_xlsx(&p, &lembar(&baris), &lembar(""), &string_bersama(&["nol", "satu"]));
    let Preview::Sheet { rows, truncated } = pv(&p, None, None) else { panic!("harus Sheet") };
    assert_eq!(rows.len(), MAKS_BARIS);
    assert!(truncated);
    assert_eq!(rows[0], ["satu", "1.5"]);
    assert_eq!(rows[1], ["nol", "2.5"]);
    assert_eq!(rows[19], ["nol", "20.5"]);
}

#[test]
fn r37_xlsx_kurang_dari_20_baris_tidak_terpotong() {
    let f = Fixture::new();
    let p = f.p("kecil.xlsx");
    tulis_xlsx(&p, &lembar("<row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row>"), &lembar(""), &string_bersama(&[]));
    let Preview::Sheet { rows, truncated } = pv(&p, None, None) else { panic!() };
    assert_eq!(rows, [["1"], ["2"]]);
    assert!(!truncated);
}

#[test]
fn r37_xlsx_sheet_pertama_menurut_buku_bukan_urutan_file() {
    let f = Fixture::new();
    let p = f.p("dua.xlsx");
    // Sheet pertama di workbook.xml memakai rId2 -> sheet2.xml (jalur mutlak).
    tulis_zip(
        &p,
        &[
            ("xl/workbook.xml", buku("rId2", "rId1").as_bytes()),
            ("xl/_rels/workbook.xml.rels", RELASI.as_bytes()),
            ("xl/worksheets/sheet1.xml", lembar("<row><c t=\"inlineStr\"><is><t>salah</t></is></c></row>").as_bytes()),
            ("xl/worksheets/sheet2.xml", lembar("<row><c t=\"inlineStr\"><is><t>benar</t></is></c></row>").as_bytes()),
        ],
    );
    let Preview::Sheet { rows, .. } = pv(&p, None, None) else { panic!() };
    assert_eq!(rows, [["benar"]]);
}

#[test]
fn r37_xlsx_tipe_sel_tanggal_dan_celah_kolom() {
    let f = Fixture::new();
    let p = f.p("tipe.xlsx");
    let baris = "<row r=\"1\">\
        <c r=\"A1\" t=\"b\"><v>1</v></c>\
        <c r=\"C1\" s=\"1\"><v>45000</v></c>\
        <c r=\"D1\" s=\"2\"><v>45000.5</v></c>\
        <c r=\"E1\" t=\"inlineStr\"><is><r><t>ab</t></r><r><t>cd</t></r><rPh><t>JANGAN</t></rPh></is></c>\
        <c r=\"F1\" t=\"str\"><f>1+1</f><v>hasil</v></c>\
        <c r=\"G1\" t=\"e\"><v>#N/A</v></c>\
        <c r=\"H1\"><v>3.14</v></c>\
        <c r=\"I1\" t=\"s\"><v>0</v></c></row>";
    tulis_xlsx(&p, &lembar(baris), &lembar(""), &string_bersama(&["a &amp; b"]));
    let Preview::Sheet { rows, .. } = pv(&p, None, None) else { panic!() };
    assert_eq!(rows, [["BENAR", "", "2023-03-15", "2023-03-15", "abcd", "hasil", "#N/A", "3.14", "a & b"]]);
}

#[test]
fn r37_xlsx_rusak_menjadi_meta() {
    let f = Fixture::new();
    let a = f.p("bukan.xlsx");
    fs::write(&a, b"bukan zip").unwrap();
    assert!(matches!(pv(&a, None, None), Preview::Meta { .. }));
    let b = f.p("tanpa_sheet.xlsx");
    tulis_zip(&b, &[("xl/workbook.xml", b"<workbook/>")]);
    assert!(matches!(pv(&b, None, None), Preview::Meta { .. }));
    let c = f.p("xmlrusak.xlsx");
    tulis_xlsx(&c, "<worksheet><sheetData><row><c r=\"A1\"><v>1</v></c></row><row><c></q>", &lembar(""), &string_bersama(&[]));
    let Preview::Sheet { rows, .. } = pv(&c, None, None) else { panic!() };
    assert_eq!(rows[0], ["1"]);
}

#[test]
fn r36_r37_xlsx_bom_dibatasi() {
    let f = Fixture::new();
    // (1) Jutaan baris: berhenti setelah 20 baris.
    let a = f.p("bom_baris.xlsx");
    let kepala = format!("<worksheet xmlns=\"{NS_S}\"><sheetData>");
    let mut w = zip::ZipWriter::new(File::create(&a).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    w.start_file("xl/worksheets/sheet1.xml", o).unwrap();
    w.write_all(kepala.as_bytes()).unwrap();
    let blok = "<row><c t=\"inlineStr\"><is><t>x</t></is></c></row>".repeat(2000);
    for _ in 0..1500 {
        w.write_all(blok.as_bytes()).unwrap(); // ~ 144 MB
    }
    w.finish().unwrap();
    let Preview::Sheet { rows, truncated } = pv(&a, None, None) else { panic!("harus Sheet") };
    assert_eq!(rows.len(), MAKS_BARIS);
    assert!(truncated);

    // (2) Satu baris dengan 100.000 kolom: lebar paling banyak MAKS_KOLOM.
    let b = f.p("bom_kolom.xlsx");
    let sel: String = (0..100_000).map(|_| "<c t=\"inlineStr\"><is><t>y</t></is></c>").collect();
    tulis_xlsx(&b, &lembar(&format!("<row>{sel}</row>")), &lembar(""), &string_bersama(&[]));
    let Preview::Sheet { rows, truncated } = pv(&b, None, None) else { panic!() };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].len(), MAKS_KOLOM);
    assert!(truncated);

    // (3) Sel dengan teks 5 MB: dipotong; dan string bersama raksasa tidak dimuat penuh.
    let c = f.p("bom_sel.xlsx");
    let besar = "z".repeat(5 * 1024 * 1024);
    let lembar_c = lembar("<row><c t=\"s\"><v>1</v></c><c t=\"inlineStr\"><is><t>PLACEHOLDER</t></is></c></row>").replace("PLACEHOLDER", &besar);
    let mut bersama = format!("<sst xmlns=\"{NS_S}\"><si><t>nol</t></si><si><t>{besar}</t></si>");
    for _ in 0..200_000 {
        bersama.push_str("<si><t>tidak dibutuhkan</t></si>");
    }
    bersama.push_str("</sst>");
    tulis_xlsx(&c, &lembar_c, &lembar(""), &bersama);
    let Preview::Sheet { rows, .. } = pv(&c, None, None) else { panic!() };
    assert!(rows[0].iter().all(|s| s.chars().count() <= 500), "sel dipotong");
    assert_eq!(rows[0][0].chars().count(), 500);
}

// ---------------------------------------------------------------------------------------------
// Arsip
// ---------------------------------------------------------------------------------------------

#[test]
fn r37_arsip_daftar_entri_zip_tar_tgz_7z() {
    let f = Fixture::new();
    let isi: &[(&str, &[u8])] = &[("x/a.txt", b"halo"), ("x/b.csv", b"1,2")];
    tulis_zip(&f.p("a.zip"), isi);
    tulis_tar(&f.p("a.tar"), isi);
    tulis_tgz(&f.p("a.tar.gz"), isi);
    tulis_7z(&f.p("a.7z"), isi);
    for nama in ["a.zip", "a.tar", "a.tar.gz", "a.7z"] {
        let Preview::Arsip { listing, truncated } = pv(&f.p(nama), None, None) else { panic!("{nama}: harus Arsip") };
        assert_eq!(listing.status, ArchiveStatus::Ok, "{nama}");
        let mut path: Vec<&str> = listing.entries.iter().map(|e| e.path.as_str()).collect();
        path.sort_unstable();
        assert_eq!(path, ["x/a.txt", "x/b.csv"], "{nama}");
        assert_eq!(listing.total, 7);
        assert!(!truncated);
    }
}

#[test]
fn r36_r37_arsip_daftar_entri_dibatasi_10_ribu() {
    let f = Fixture::new();
    let p = f.p("banyak.zip");
    let mut w = zip::ZipWriter::new(File::create(&p).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for i in 0..10_500 {
        w.start_file(format!("d/{i}.txt"), o).unwrap();
    }
    w.finish().unwrap();
    let Preview::Arsip { listing, truncated } = pv(&p, None, None) else { panic!() };
    assert_eq!(listing.status, ArchiveStatus::Ok);
    assert_eq!(listing.entries.len(), 10_000);
    assert!(truncated);
}

#[test]
fn r37_arsip_entri_teks_dengan_sorot_di_semua_format() {
    let f = Fixture::new();
    let isi: &[(&str, &[u8])] = &[("x/zeta.txt", b"Zeta dan zeta lagi"), ("x/lain.bin", b"\x00\x01")];
    tulis_zip(&f.p("a.zip"), isi);
    tulis_tar(&f.p("a.tar"), isi);
    tulis_tgz(&f.p("a.tar.gz"), isi);
    tulis_tgz(&f.p("a.tgz"), isi);
    tulis_7z(&f.p("a.7z"), isi);
    for nama in ["a.zip", "a.tar", "a.tar.gz", "a.tgz", "a.7z"] {
        let r = pv(&f.p(nama), Some("zeta"), Some("x/zeta.txt"));
        assert_eq!(r, Preview::Teks { content: "Zeta dan zeta lagi".into(), truncated: false, hits: 2, ranges: vec![[0, 4], [9, 13]] }, "{nama}");
        // Entri biner: aturan yang sama dengan file teks.
        assert_eq!(pv(&f.p(nama), None, Some("x/lain.bin")), Preview::Meta { note: CATATAN_ENTRI_LAIN.into() }, "{nama}");
    }
}

#[test]
fn r37_arsip_entri_teks_dipotong_64kb_dan_aturan_nama_entri() {
    let f = Fixture::new();
    let besar = "abcdefghij".repeat(10_240);
    tulis_zip(&f.p("a.zip"), &[("dalam/log.log", besar.as_bytes()), ("dalam/biner.txt", b"MZ\x00\x00")]);
    let Preview::Teks { content, truncated, .. } = pv(&f.p("a.zip"), None, Some("dalam/log.log")) else { panic!() };
    assert!(truncated);
    assert_eq!(content.len(), MAKS_TEKS);
    // Path entri dengan garis miring terbalik dikenali sama (dinormalkan).
    assert!(matches!(pv(&f.p("a.zip"), None, Some("dalam\\log.log")), Preview::Teks { .. }));
    assert_eq!(pv(&f.p("a.zip"), None, Some("dalam/biner.txt")), Preview::Meta { note: "Tidak dipratinjau: file biner".into() });
}

#[test]
fn r37_arsip_entri_docx_dan_xlsx_di_dalam_zip() {
    let f = Fixture::new();
    let d = f.p("d.docx");
    tulis_docx(&d, &dokumen_docx(&par("zeta di dalam zip")));
    let x = f.p("x.xlsx");
    tulis_xlsx(&x, &lembar("<row><c t=\"inlineStr\"><is><t>sel</t></is></c></row>"), &lembar(""), &string_bersama(&[]));
    let (db, xb) = (fs::read(&d).unwrap(), fs::read(&x).unwrap());
    tulis_zip(&f.p("a.zip"), &[("a/d.docx", &db), ("a/x.xlsx", &xb)]);
    assert_eq!(
        pv(&f.p("a.zip"), Some("zeta"), Some("a/d.docx")),
        Preview::Docx { paragraphs: vec!["zeta di dalam zip".into()], hits: 1, ranges: vec![vec![[0, 4]]], truncated: false }
    );
    assert_eq!(pv(&f.p("a.zip"), None, Some("a/x.xlsx")), Preview::Sheet { rows: vec![vec!["sel".into()]], truncated: false });
}

#[test]
fn r37_arsip_entri_batas_20mb() {
    let f = Fixture::new();
    // Tepat 20 MB masih diintip (64 KiB pertama); 20 MB + 1 byte ditolak. Berkas zip tetap kecil.
    let p = f.p("a.zip");
    let mut w = zip::ZipWriter::new(File::create(&p).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (nama, ukuran) in [("pas.txt", 20 * 1024 * 1024usize), ("lebih.txt", 20 * 1024 * 1024 + 1)] {
        w.start_file(nama, o).unwrap();
        let blok = vec![b'a'; 1024 * 1024];
        let mut sisa = ukuran;
        while sisa > 0 {
            let n = sisa.min(blok.len());
            w.write_all(&blok[..n]).unwrap();
            sisa -= n;
        }
    }
    w.finish().unwrap();
    let Preview::Teks { content, truncated, .. } = pv(&p, None, Some("pas.txt")) else { panic!("20 MB pas harus Teks") };
    assert!(truncated);
    assert_eq!(content.len(), MAKS_TEKS);
    assert_eq!(pv(&p, None, Some("lebih.txt")), Preview::Meta { note: "Tidak dipratinjau: entri lebih dari 20 MB".into() });
}

const CATATAN_ENTRI_LAIN: &str = "Entri jenis ini perlu file di disk untuk dipratinjau, dan tidak diekstrak";

#[test]
fn r37_arsip_entri_heic_dan_jenis_butuh_shell_tetap_meta_tanpa_menulis_disk() {
    let f = Fixture::new();
    tulis_zip(&f.p("a.zip"), &[("a/x.heic", b"...."), ("a/x.tif", b"...."), ("a/x.mkv", b"....")]);
    let sebelum = nama_di_folder(f.path());
    for entri in ["a/x.heic", "a/x.tif", "a/x.mkv"] {
        assert_eq!(pv(&f.p("a.zip"), None, Some(entri)), Preview::Meta { note: CATATAN_ENTRI_LAIN.into() }, "{entri}");
    }
    assert_eq!(nama_di_folder(f.path()), sebelum, "tidak ada file yang dibuat");
}

fn magic_contoh() -> Vec<(&'static str, Vec<u8>, JenisInline, &'static str)> {
    let mp4 = [&[0u8, 0, 0, 0x18][..], b"ftypmp42", &[0; 8]].concat();
    vec![
        ("a/f.png", png_polos(4, 3), JenisInline::Gambar, "image/png"),
        ("a/f.jpg", jpeg_polos(8, 6, 0), JenisInline::Gambar, "image/jpeg"),
        ("a/f.jpeg", jpeg_polos(8, 6, 0), JenisInline::Gambar, "image/jpeg"),
        ("a/f.gif", gif_polos(8, 6), JenisInline::Gambar, "image/gif"),
        ("a/f.bmp", bmp_polos(8, 6), JenisInline::Gambar, "image/bmp"),
        ("a/f.webp", webp_vp8x(8, 6), JenisInline::Gambar, "image/webp"),
        ("a/d.pdf", b"%PDF-1.7\n%isi".to_vec(), JenisInline::Pdf, "application/pdf"),
        ("a/v.mp4", mp4.clone(), JenisInline::Video, "video/mp4"),
        ("a/v.webm", vec![0x1A, 0x45, 0xDF, 0xA3, 0, 0], JenisInline::Video, "video/webm"),
        ("a/l.mp3", b"ID3\x04\0\0".to_vec(), JenisInline::Audio, "audio/mpeg"),
        ("a/l2.mp3", vec![0xFF, 0xFB, 0x90, 0], JenisInline::Audio, "audio/mpeg"),
        ("a/l.wav", [&b"RIFF"[..], &[0; 4], b"WAVEfmt "].concat(), JenisInline::Audio, "audio/wav"),
        ("a/l.m4a", mp4, JenisInline::Audio, "audio/mp4"),
    ]
}

#[test]
fn r37_arsip_entri_foto_pdf_dan_media_dikirim_inline_tanpa_menulis_disk() {
    let f = Fixture::new();
    let contoh = magic_contoh();
    for (nama_arsip, bentuk) in [("a.zip", 0), ("a.tar", 1), ("a.tar.gz", 2), ("a.7z", 3)] {
        let isi: Vec<(&str, &[u8])> = contoh.iter().map(|(n, d, _, _)| (*n, &d[..])).collect();
        let p = f.p(nama_arsip);
        match bentuk {
            0 => tulis_zip(&p, &isi),
            1 => tulis_tar(&p, &isi),
            2 => tulis_tgz(&p, &isi),
            _ => tulis_7z(&p, &isi),
        }
        let sebelum = nama_di_folder(f.path());
        for (entri, data, jenis, mime) in &contoh {
            let r = pv(&p, None, Some(entri));
            let Preview::Inline { jenis: j, mime: m, data: d, exif } = r else { panic!("{nama_arsip}/{entri}: harus Inline, dapat {r:?}") };
            assert_eq!((j, m.as_str(), &d), (*jenis, *mime, data), "{nama_arsip}/{entri}");
            assert_eq!(exif.is_some(), *jenis == JenisInline::Gambar, "{entri}: EXIF/ukuran hanya untuk foto");
        }
        assert_eq!(nama_di_folder(f.path()), sebelum, "{nama_arsip}: tidak ada file yang dibuat");
    }
}

#[test]
fn r37_arsip_entri_inline_memuat_exif_dan_ukuran_dengan_orientasi() {
    let f = Fixture::new();
    let foto = jpeg_exif("Acme", "Cam 7", "2023:05:01 10:20:30", 4000, 3000, Some((640, 480)), 6);
    tulis_zip(&f.p("a.zip"), &[("f.jpg", &foto), ("n.png", &png_polos(30, 20))]);
    let Preview::Inline { exif, .. } = pv(&f.p("a.zip"), None, Some("f.jpg")) else { panic!() };
    let e = exif.unwrap();
    assert_eq!((e.width, e.height), (Some(480), Some(640)), "orientasi 6 menukar lebar dan tinggi");
    assert_eq!(e.taken.as_deref(), Some("2023-05-01 10:20:30"));
    assert_eq!(e.camera.as_deref(), Some("Acme Cam 7"));
    let Preview::Inline { exif, .. } = pv(&f.p("a.zip"), None, Some("n.png")) else { panic!() };
    let e = exif.unwrap();
    assert_eq!((e.width, e.height, e.taken, e.camera), (Some(30), Some(20), None, None));
}

#[test]
fn r37_arsip_entri_inline_isi_tidak_cocok_magic_adalah_meta() {
    let f = Fixture::new();
    tulis_zip(
        &f.p("a.zip"),
        &[("palsu.png", b"ini teks biasa"), ("palsu.pdf", b"MZ\x90\0"), ("palsu.mp4", b"abcdefghijkl"), ("palsu.mp3", b"zz"), ("palsu.bmp", b"BMxx"), ("palsu.webp", b"RIFF0000WAVE")],
    );
    for entri in ["palsu.png", "palsu.pdf", "palsu.mp4", "palsu.mp3", "palsu.bmp", "palsu.webp"] {
        let Preview::Meta { note } = pv(&f.p("a.zip"), None, Some(entri)) else { panic!("{entri}") };
        assert!(note.contains("tidak cocok"), "{entri}: {note}");
    }
}

#[test]
fn r37_arsip_entri_inline_lebih_20mb_adalah_meta() {
    let f = Fixture::new();
    let p = f.p("a.zip");
    let mut w = zip::ZipWriter::new(File::create(&p).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    w.start_file("besar.pdf", o).unwrap();
    w.write_all(b"%PDF-1.4\n").unwrap();
    let blok = vec![b'a'; 1024 * 1024];
    for _ in 0..21 {
        w.write_all(&blok).unwrap();
    }
    w.finish().unwrap();
    assert_eq!(pv(&p, None, Some("besar.pdf")), Preview::Meta { note: "Tidak dipratinjau: entri lebih dari 20 MB".into() });
}

#[test]
fn r37_serialisasi_inline_base64_dan_jenis() {
    let v = serde_json::to_value(Preview::Inline { jenis: JenisInline::Video, mime: "video/mp4".into(), data: b"foobar".to_vec(), exif: None }).unwrap();
    assert_eq!(v, serde_json::json!({"kind": "Inline", "jenis": "video", "mime": "video/mp4", "data": "Zm9vYmFy", "exif": null}));
}

#[test]
fn r37_foto_exif_orientasi_menukar_lebar_dan_tinggi() {
    let f = Fixture::new();
    for (orient, kata) in [(1u16, (640, 480)), (3, (640, 480)), (5, (480, 640)), (6, (480, 640)), (7, (480, 640)), (8, (480, 640)), (2, (640, 480))] {
        let p = f.p(&format!("o{orient}.jpg"));
        fs::write(&p, jpeg_exif("A", "B", "2020:01:01 00:00:00", 4000, 3000, Some((640, 480)), orient)).unwrap();
        let Preview::Gambar { exif, .. } = pv(&p, None, None) else { panic!() };
        let e = exif.unwrap();
        assert_eq!((e.width, e.height), (Some(kata.0), Some(kata.1)), "orientasi {orient}");
    }
    // Tanpa SOF: ukuran EXIF juga ikut ditukar.
    let q = f.p("tanpa_sof.jpg");
    fs::write(&q, jpeg_exif("A", "B", "2020:01:01 00:00:00", 4000, 3000, None, 8)).unwrap();
    let Preview::Gambar { exif, .. } = pv(&q, None, None) else { panic!() };
    let e = exif.unwrap();
    assert_eq!((e.width, e.height), (Some(3000), Some(4000)));
}

// --- rentang kata kunci ---------------------------------------------------------------------

#[test]
fn ac20_r37_rentang_zeta_tersusun_dan_terurai_dalam_unit_utf16() {
    let teks = "xx Z\u{e9}ta yy Ze\u{301}ta";
    for kw in ["zeta", "Z\u{e9}ta", "ZE\u{301}TA"] {
        assert_eq!(rentang_kata_kunci(teks, Some(kw)), [[3, 7], [11, 16]], "kata kunci {kw:?}");
    }
    // Isi rentang di string (indeks UTF-16) benar-benar kata itu.
    let u: Vec<u16> = teks.encode_utf16().collect();
    assert_eq!(String::from_utf16(&u[11..16]).unwrap(), "Ze\u{301}ta");
}

#[test]
fn ac20_r37_rentang_i_titik_hangul_emoji_awal_dan_akhir() {
    assert_eq!(rentang_kata_kunci("a\u{130}b", Some("i")), [[1, 2]], "İ dilipat menjadi i");
    assert_eq!(rentang_kata_kunci("\u{130}stanbul", Some("istanbul")), [[0, 8]]);
    // Hangul: tersusun tidak cocok dengan suku kata lain (한 bukan 하).
    assert_eq!(rentang_kata_kunci("한글 하", Some("하")), [[3, 4]]);
    assert_eq!(rentang_kata_kunci("한글 하", Some("한")), [[0, 1]]);
    // Terurai (jamo): satu suku kata = 3 unit, dan kata kunci tersusun tetap cocok.
    let terurai = "\u{1112}\u{1161}\u{11AB} \u{1112}\u{1161}";
    assert_eq!(rentang_kata_kunci(terurai, Some("하")), [[4, 6]]);
    assert_eq!(rentang_kata_kunci(terurai, Some("한")), [[0, 3]]);
    // Emoji (2 unit UTF-16) sebelum kecocokan menggeser indeks.
    assert_eq!(rentang_kata_kunci("😀 zeta", Some("zeta")), [[3, 7]]);
    assert_eq!(rentang_kata_kunci("😀😀zeta😀", Some("zeta")), [[4, 8]]);
    // Awal dan akhir teks, serta tanpa tumpang tindih.
    assert_eq!(rentang_kata_kunci("zeta x ZETA", Some("zeta")), [[0, 4], [7, 11]]);
    assert_eq!(rentang_kata_kunci("aaa", Some("aa")), [[0, 2]]);
    assert_eq!(rentang_kata_kunci("zeta", Some("zeta")), [[0, 4]]);
    assert_eq!(rentang_kata_kunci("zeta", Some("")), Vec::<[u32; 2]>::new());
    assert_eq!(rentang_kata_kunci("zeta", None), Vec::<[u32; 2]>::new());
    assert_eq!(rentang_kata_kunci("", Some("a")), Vec::<[u32; 2]>::new());
}

#[test]
fn ac20_r37_hits_sama_dengan_jumlah_rentang_pada_teks_dan_docx() {
    let f = Fixture::new();
    let p = f.p("a.txt");
    fs::write(&p, "😀 Zéta, Ze\u{301}ta, zeta").unwrap();
    let Preview::Teks { content, hits, ranges, .. } = pv(&p, Some("zeta"), None) else { panic!() };
    assert_eq!(hits as usize, ranges.len());
    assert_eq!(ranges, [[3, 7], [9, 14], [16, 20]]);
    let u: Vec<u16> = content.encode_utf16().collect();
    assert_eq!(String::from_utf16(&u[9..14]).unwrap(), "Ze\u{301}ta");
    // docx: rentang per paragraf.
    let d = f.p("a.docx");
    tulis_docx(&d, &dokumen_docx(&format!("{}{}{}", par("zeta di awal"), par("tanpa"), par("😀 akhir Z\u{e9}ta"))));
    let Preview::Docx { paragraphs, hits, ranges, .. } = pv(&d, Some("zeta"), None) else { panic!() };
    assert_eq!(paragraphs.len(), 3);
    assert_eq!(ranges, vec![vec![[0, 4]], vec![], vec![[9, 13]]]);
    assert_eq!(hits, 2);
}

// --- xlsx: unescape atribut ----------------------------------------------------------------

#[test]
fn r37_xlsx_atribut_entitas_dibuka_pada_format_dan_target() {
    let f = Fixture::new();
    let p = f.p("entitas.xlsx");
    let gaya = "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
        <numFmts count=\"1\"><numFmt numFmtId=\"170\" formatCode=\"dd&quot;/&quot;mm&quot;/&quot;yyyy\"/></numFmts>\
        <cellXfs count=\"2\"><xf numFmtId=\"0\"/><xf numFmtId=\"170\"/></cellXfs></styleSheet>";
    let relasi = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"x\" Target=\"worksheets/a&amp;b.xml\"/></Relationships>";
    tulis_zip(
        &p,
        &[
            ("xl/workbook.xml", buku("rId1", "rId2").as_bytes()),
            ("xl/_rels/workbook.xml.rels", relasi.as_bytes()),
            ("xl/styles.xml", gaya.as_bytes()),
            ("xl/worksheets/a&b.xml", lembar("<row><c s=\"1\"><v>45000</v></c></row>").as_bytes()),
        ],
    );
    // Bila `&amp;` di Target tidak dibuka, sheet tidak ditemukan; bila format `&quot;` tidak dibuka,
    // kutipnya tetap dalam kode dan tanggalnya tidak dikenali (hanya `dd`/`mm`/`yyyy` di dalam kutip).
    assert_eq!(pv(&p, None, None), Preview::Sheet { rows: vec![vec!["2023-03-15".into()]], truncated: false });
}

// --- jalur dan pintasan murni --------------------------------------------------------------

#[test]
fn r36_jalur_biasa_hanya_drive_dan_unc() {
    for ok in [r"C:\a\b.txt", r"c:/a/b.txt", r"\\?\C:\a\b.txt", r"\\server\share\a.txt", r"\\?\UNC\server\share\a.txt", r"D:\.tmpAbC\nul2.txt", r"C:\a\CONSOLE.txt", r"C:\a\COM10.txt", r"C:\a\x.com.txt"] {
        assert!(jalur_biasa(Path::new(ok)), "{ok}");
    }
    for buruk in [
        r"\\.\pipe\x", r"\\.\NUL", r"\\?\GLOBALROOT\Device\Null", r"\\?\pipe\x", r"relatif.txt", r"C:relatif.txt", r"C:\a\NUL", r"C:\a\nul.txt", r"C:\a\Com1",
        r"C:\a\LPT3.log", r"C:\a\CON ", r"C:\a\aux.", r"C:\a\b.txt:aliran", r"\\?\UNC\", r"\\", "C:\\a\\COM\u{b9}.txt", "",
    ] {
        assert!(!jalur_biasa(Path::new(buruk)), "{buruk}");
    }
}

#[test]
fn r36_jenis_pintasan_tanpa_thumbnail_dan_jenis_yang_perlu_konfirmasi() {
    for n in ["a.lnk", "a.URL", "a.scf", "a.library-ms", "a.searchconnector-ms", "a.search-ms", "a.website", "a.appref-ms", "C:/x/y.Lnk"] {
        assert!(shell::tanpa_thumbnail(n), "{n}");
    }
    for n in ["a.png", "a.heic", "lnk", "a.txt", "a.lnk.png"] {
        assert!(!shell::tanpa_thumbnail(n), "{n}");
    }
    for n in [
        "a.exe", "a.EXE", "a.com", "a.bat", "a.cmd", "a.ps1", "a.vbs", "a.vbe", "a.js", "a.jse", "a.wsf", "a.wsh", "a.msi", "a.msp", "a.scr", "a.pif", "a.cpl", "a.hta", "a.reg", "a.jar",
        "a.lnk", "a.url", "a.docm", "a.xlsm", "a.py", "a.msc", "a.exe ", "a.exe.", "C:/x/Setup.Exe",
    ] {
        assert!(shell::perlu_konfirmasi(n), "{n}");
    }
    for n in ["a.txt", "a.png", "a.pdf", "a.docx", "a.xlsx", "a.zip", "a.mp4", "a.TXT", "a.txt ", "a.pdf.", "C:/x/Foto.JPG"] {
        assert!(!shell::perlu_konfirmasi(n), "{n}");
    }
}

#[test]
fn r36_open_default_daftar_izin_hanya_jenis_yang_dikenal_aman() {
    // Aman tanpa konfirmasi: gambar, audio, video, teks/data non-skrip, pdf, dokumen kantor tanpa makro, html, arsip.
    for e in [
        "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "tif", "tiff", "ico", "mp3", "wav", "flac", "m4a", "ogg", "mp4", "mkv", "webm", "avi", "mov", "txt", "md", "csv", "tsv", "json",
        "xml", "log", "yaml", "yml", "ini", "toml", "pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "doc", "xls", "ppt", "html", "htm", "zip", "7z", "rar", "tar", "gz", "tgz",
    ] {
        assert!(!shell::perlu_konfirmasi(format!("C:/x/a.{e}")), "{e} aman");
    }
    // Perlu konfirmasi: jenis tak dikenal, tanpa ekstensi, makro, dan sumber/skrip yang bisa dijalankan Windows.
    for e in [
        "jnlp", "xll", "mdb", "accdb", "job", "vsto", "docm", "xlsm", "xlsb", "pptm", "js", "vbs", "py", "ps1", "exe", "dll", "svg", "iso", "xyz", "zzz123", "application", "settingcontent-ms", "rb", "pl", "lnk",
    ] {
        assert!(shell::perlu_konfirmasi(format!("C:/x/a.{e}")), "{e} perlu konfirmasi");
    }
    for n in ["C:/x/tanpa_ekstensi", "C:/x/exe", "", "C:/x/.txt_bukan", "C:/x/a."] {
        assert!(shell::perlu_konfirmasi(n), "{n:?} perlu konfirmasi");
    }
    // Aliran data (`:` setelah huruf drive) selalu perlu konfirmasi, juga untuk jenis aman.
    for n in [r"C:\x\a.txt:aliran", r"C:\x\a.txt:aliran:$DATA", r"\\?\C:\x\a.txt:z.exe", "a.txt:aliran", r"C:\x\a:b.txt", r"C:\x\a.exe:b.pdf"] {
        assert!(shell::perlu_konfirmasi(n), "{n}");
    }
    assert!(!shell::perlu_konfirmasi(r"\\?\C:\x\a.txt"));
}

/// Panggilan akhir ke Shell yang tercatat untuk path ini. Di test, langkah akhir hanya mencatat (lihat
/// `shell::rekaman`): tidak ada test yang bisa membuka aplikasi atau Explorer.
fn panggilan(p: &Path) -> Vec<shell::Peluncuran> {
    let w = shell::untuk_shell(p);
    shell::rekaman()
        .into_iter()
        .filter(|c| matches!(c, shell::Peluncuran::Buka(x) | shell::Peluncuran::Tampilkan(x) | shell::Peluncuran::Thumbnail(x) if *x == w))
        .collect()
}

#[test]
fn r36_open_default_file_berbahaya_tanpa_konfirmasi_ditolak_sebelum_shell() {
    let f = Fixture::new();
    for nama in ["a.bat", "a.exe", "a.ps1", "a.lnk", "tanpa_ekstensi"] {
        let p = f.p(nama);
        fs::write(&p, "echo x").unwrap();
        let r = shell::open_default(&p, false);
        assert!(matches!(r, Err(shell::BukaGalat::PerluKonfirmasi(ref t)) if t.contains("Konfirmasi")), "{nama}: {r:?}");
        assert!(panggilan(&p).is_empty(), "{nama}: ditolak, tidak boleh sampai ke langkah akhir");
        // Sudah dikonfirmasi: tepat satu panggilan akhir dengan path yang benar (hanya dicatat).
        assert_eq!(shell::open_default(&p, true), Ok(()), "{nama}");
        assert_eq!(panggilan(&p), [shell::Peluncuran::Buka(shell::untuk_shell(&p))], "{nama}");
    }
    // Jenis aman tidak perlu konfirmasi.
    let t = f.p("a.txt");
    fs::write(&t, "x").unwrap();
    assert_eq!(shell::open_default(&t, false), Ok(()));
    assert_eq!(panggilan(&t), [shell::Peluncuran::Buka(shell::untuk_shell(&t))]);
    // File hilang: galat, tanpa panggilan akhir.
    let h = f.p("hilang.exe");
    assert!(matches!(shell::open_default(&h, true), Err(shell::BukaGalat::Gagal(_))));
    assert!(panggilan(&h).is_empty());
}

#[test]
fn shell_reveal_dan_thumbnail_yang_diizinkan_tercatat_satu_kali() {
    let f = Fixture::new();
    let a = f.p("a.png");
    fs::write(&a, png_polos(4, 4)).unwrap();
    let d = f.dir("folder");
    assert_eq!(shell::reveal(&a), Ok(()));
    assert_eq!(panggilan(&a), [shell::Peluncuran::Tampilkan(shell::untuk_shell(&a))]);
    assert_eq!(shell::reveal(&d), Ok(()), "reveal menerima folder");
    assert_eq!(panggilan(&d), [shell::Peluncuran::Tampilkan(shell::untuk_shell(&d))]);
    // Thumbnail: langkah akhir hanya mencatat (tanpa Shell sungguhan, jadi None).
    assert_eq!(shell::thumbnail(&a, 128), None);
    assert_eq!(panggilan(&a).len(), 2);
    assert_eq!(panggilan(&a)[1], shell::Peluncuran::Thumbnail(shell::untuk_shell(&a)));
}
fn nama_di_folder(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn r37_arsip_bersarang_tidak_dibuka_dan_entri_hilang_meta() {
    let f = Fixture::new();
    let dalam = f.p("dalam.zip");
    tulis_zip(&dalam, &[("a.txt", b"isi")]);
    let bytes = fs::read(&dalam).unwrap();
    tulis_zip(&f.p("luar.zip"), &[("sub/dalam.zip", &bytes), ("sub/dalam.tar.gz", b"xx"), ("a.txt", b"ok")]);
    assert_eq!(pv(&f.p("luar.zip"), None, Some("sub/dalam.zip")), Preview::Meta { note: "Arsip di dalam arsip tidak dibuka".into() });
    assert_eq!(pv(&f.p("luar.zip"), None, Some("sub/dalam.tar.gz")), Preview::Meta { note: "Arsip di dalam arsip tidak dibuka".into() });
    assert!(matches!(pv(&f.p("luar.zip"), None, Some("tidak/ada.txt")), Preview::Meta { .. }));
    // Entri diminta dari file yang bukan arsip.
    let t = f.p("biasa.txt");
    fs::write(&t, "x").unwrap();
    assert!(matches!(pv(&t, None, Some("a.txt")), Preview::Meta { .. }));
}

#[test]
fn r37_arsip_rusak_dan_terkunci_tidak_panik() {
    let f = Fixture::new();
    fs::write(f.p("rusak.zip"), b"PK\x03\x04 bukan zip").unwrap();
    let Preview::Arsip { listing, .. } = pv(&f.p("rusak.zip"), None, None) else { panic!() };
    assert_eq!(listing.status, ArchiveStatus::Rusak);
    assert!(matches!(pv(&f.p("rusak.zip"), None, Some("a.txt")), Preview::Meta { .. }));
}

#[test]
fn r37_read_entry_cancel_berhenti_dan_read_entry_tetap_bekerja() {
    let f = Fixture::new();
    let isi: &[(&str, &[u8])] = &[("a.txt", b"isi file")];
    tulis_zip(&f.p("a.zip"), isi);
    tulis_tar(&f.p("a.tar"), isi);
    tulis_tgz(&f.p("a.tar.gz"), isi);
    tulis_7z(&f.p("a.7z"), isi);
    let batal = AtomicBool::new(true);
    let jalan = AtomicBool::new(false);
    for nama in ["a.zip", "a.tar", "a.tar.gz", "a.7z"] {
        let p = f.p(nama);
        assert_eq!(read_entry_cancel(&p, "a.txt", 1024, TGZ_LIMIT_BAWAAN, &batal), Err(ArchiveError::Dibatalkan), "{nama}");
        assert_eq!(read_entry_cancel(&p, "a.txt", 1024, TGZ_LIMIT_BAWAAN, &jalan).unwrap(), b"isi file", "{nama}");
        assert_eq!(read_entry(&p, "a.txt", 1024).unwrap(), b"isi file", "{nama}");
    }
}

// ---------------------------------------------------------------------------------------------
// Foto, PDF, media, jenis lain
// ---------------------------------------------------------------------------------------------

#[test]
fn r37_foto_ekstensi_ditampilkan_langsung() {
    let f = Fixture::new();
    let kasus: Vec<(&str, Vec<u8>, (u32, u32))> = vec![
        ("a.png", png_polos(30, 20), (30, 20)),
        ("a.gif", gif_polos(31, 21), (31, 21)),
        ("a.bmp", bmp_polos(32, -22), (32, 22)),
        ("a.webp", webp_vp8x(33, 23), (33, 23)),
        ("b.webp", webp_vp8l(34, 24), (34, 24)),
        ("c.webp", webp_vp8(35, 25), (35, 25)),
        ("a.jpg", jpeg_polos(36, 26, 0), (36, 26)),
        ("b.jpeg", jpeg_polos(37, 27, 0), (37, 27)),
        ("B.PNG", png_polos(5, 6), (5, 6)),
    ];
    for (nama, bytes, (w, h)) in kasus {
        let p = f.p(nama);
        fs::write(&p, bytes).unwrap();
        let Preview::Gambar { path, exif } = pv(&p, None, None) else { panic!("{nama}: harus Gambar") };
        assert_eq!(path, p, "{nama}");
        let e = exif.expect(nama);
        assert_eq!((e.width, e.height), (Some(w), Some(h)), "{nama}");
        assert_eq!((e.taken, e.camera), (None, None), "{nama}");
    }
}

#[test]
fn r37_foto_ukuran_dari_header_walau_app_segmen_besar() {
    // 3 segmen APP2 besar sebelum SOF: tidak boleh dianggap tak ada ukuran.
    let mut j = vec![0xFF, 0xD8];
    for _ in 0..3 {
        j.extend_from_slice(&[0xFF, 0xE2, 0xFF, 0xFF]);
        j.extend(vec![0u8; 0xFFFD]);
    }
    j.extend_from_slice(&jpeg_polos(800, 600, 0)[2..]);
    assert_eq!(dimensi_gambar(&j), Some((800, 600)));
}

#[test]
fn r37_foto_dimensi_header_tidak_valid_adalah_none() {
    assert_eq!(dimensi_gambar(b""), None);
    assert_eq!(dimensi_gambar(b"bukan gambar sama sekali"), None);
    assert_eq!(dimensi_gambar(&png_polos(3, 3)[..20]), None, "PNG terpotong di IHDR");
    assert_eq!(dimensi_gambar(&gif_polos(0, 5)), None, "ukuran 0 bukan ukuran");
    assert_eq!(dimensi_gambar(&[0xFF, 0xD8, 0xFF, 0xD9]), None);
    let mut j = vec![0xFF, 0xD8];
    j.extend(std::iter::repeat_n([0xFF, 0xE1, 0, 2], 10_000).flatten());
    assert_eq!(dimensi_gambar(&j), None, "loop segmen dibatasi");
    assert_eq!(dimensi_gambar(&webp_vp8x(10, 10)[..20]), None);
}

#[test]
fn r37_foto_ukuran_tidak_diketahui_adalah_none_bukan_nol() {
    let f = Fixture::new();
    let p = f.p("rusak.png");
    fs::write(&p, b"bukan png").unwrap();
    let Preview::Gambar { exif, .. } = pv(&p, None, None) else { panic!() };
    assert_eq!(exif, None, "tanpa ukuran dan tanpa EXIF");
}

#[test]
fn r37_foto_exif_tanggal_kamera_dan_ukuran() {
    let f = Fixture::new();
    // SOF (640x480) menang atas PixelXDimension EXIF (4000x3000).
    let p = f.p("foto.jpg");
    fs::write(&p, jpeg_exif("Acme", "Cam 7", "2023:05:01 10:20:30", 4000, 3000, Some((640, 480)), 1)).unwrap();
    let Preview::Gambar { exif, .. } = pv(&p, None, None) else { panic!() };
    let e = exif.expect("exif");
    assert_eq!((e.width, e.height), (Some(640), Some(480)));
    assert_eq!(e.taken.as_deref(), Some("2023-05-01 10:20:30"));
    assert_eq!(e.camera.as_deref(), Some("Acme Cam 7"));
    // Model yang sudah diawali merek tidak digandakan.
    let q = f.p("foto2.jpg");
    fs::write(&q, jpeg_exif("Acme", "ACME Cam 7", "2024:01:02 03:04:05", 10, 20, Some((10, 20)), 1)).unwrap();
    let Preview::Gambar { exif, .. } = pv(&q, None, None) else { panic!() };
    assert_eq!(exif.unwrap().camera.as_deref(), Some("ACME Cam 7"));
}

#[test]
fn r37_foto_exif_tanpa_sof_memakai_ukuran_exif_dan_tanggal_kosong_diabaikan() {
    let f = Fixture::new();
    let p = f.p("tanpa_sof.jpg");
    fs::write(&p, jpeg_exif("", "", "    :  :     :  :  ", 4000, 3000, None, 1)).unwrap();
    let Preview::Gambar { exif, .. } = pv(&p, None, None) else { panic!() };
    let e = exif.expect("exif");
    assert_eq!((e.width, e.height), (Some(4000), Some(3000)));
    assert_eq!(e.taken, None, "tanggal isian kosong bukan tanggal");
    assert_eq!(e.camera, None);
}

#[test]
fn r36_r37_pdf_dan_media_memakai_penampil_bawaan() {
    let f = Fixture::new();
    for (nama, pdf) in [("a.pdf", true), ("a.PDF", true), ("a.mp4", false), ("a.webm", false), ("a.mp3", false), ("a.wav", false), ("a.m4a", false)] {
        let p = f.p(nama);
        fs::write(&p, b"data").unwrap();
        let r = pv(&p, None, None);
        if pdf {
            assert_eq!(r, Preview::Pdf { path: p.clone() }, "{nama}");
        } else {
            assert_eq!(r, Preview::Media { path: p.clone() }, "{nama}");
        }
    }
}

#[test]
fn r36_r37_heic_dan_jenis_lain_memakai_thumbnail_shell() {
    let f = Fixture::new();
    for nama in ["a.heic", "a.tif", "a.mkv", "a.exe", "a.xyz", "tanpa_ekstensi", "a.pptx", "a.rar"] {
        let p = f.p(nama);
        fs::write(&p, b"data").unwrap();
        assert_eq!(pv_thumb(&p, thumb_ada), Preview::Thumbnail { png: vec![1, 2, 3] }, "{nama}");
        // Tanpa thumbnail Shell: metadata saja dengan keterangan, tidak panik.
        assert!(matches!(pv_thumb(&p, thumb_tidak), Preview::Meta { .. }), "{nama}");
    }
}

#[test]
fn r36_tidak_dikenal_meta_atau_thumbnail_tanpa_panik() {
    // Thumbnail Shell diganti palsu: jenis tak dikenal hanya boleh Meta atau Thumbnail.
    let f = Fixture::new();
    let p = f.p("aneh.zzzz");
    fs::write(&p, b"data aneh").unwrap();
    for t in [thumb_ada as fn(&Path, u32) -> Option<Vec<u8>>, thumb_tidak] {
        let r = pv_thumb(&p, t);
        assert!(matches!(r, Preview::Meta { .. } | Preview::Thumbnail { .. }), "{r:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// R-36: read-only, hanya-online, waktu, panik, pekerja terbengkalai
// ---------------------------------------------------------------------------------------------

#[test]
fn r36_pratinjau_tidak_pernah_mengubah_file() {
    let f = Fixture::new();
    tulis_docx(&f.p("a.docx"), &dokumen_docx(&par("isi")));
    tulis_xlsx(&f.p("a.xlsx"), &lembar("<row><c><v>1</v></c></row>"), &lembar(""), &string_bersama(&[]));
    tulis_zip(&f.p("a.zip"), &[("x.txt", b"isi")]);
    tulis_7z(&f.p("a.7z"), &[("x.txt", b"isi")]);
    fs::write(f.p("a.txt"), "isi").unwrap();
    fs::write(f.p("a.png"), png_polos(4, 4)).unwrap();
    fs::write(f.p("a.jpg"), jpeg_exif("A", "B", "2020:01:01 00:00:00", 1, 1, Some((1, 1)), 1)).unwrap();
    fs::write(f.p("a.pdf"), b"%PDF").unwrap();
    fs::write(f.p("a.heic"), b"x").unwrap();
    let ambil = |d: &Path| -> Vec<(String, Vec<u8>, std::time::SystemTime)> {
        let mut v: Vec<_> = fs::read_dir(d)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap())
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let sebelum = ambil(f.path());
    for (n, _, _) in &sebelum {
        pv(&f.p(n), Some("isi"), None);
    }
    pv(&f.p("a.zip"), None, Some("x.txt"));
    pv(&f.p("a.7z"), None, Some("x.txt"));
    assert_eq!(ambil(f.path()), sebelum, "isi, waktu ubah, dan daftar file tidak boleh berubah");
}

#[test]
fn r36_file_hilang_dan_folder_adalah_meta() {
    let f = Fixture::new();
    assert_eq!(pv(&f.p("tidak_ada.txt"), None, None), Preview::Meta { note: "File tidak ditemukan".into() });
    let d = f.dir("folder.txt");
    assert!(matches!(pv(&d, None, None), Preview::Meta { .. }));
}

static THUMB_DIPANGGIL: AtomicBool = AtomicBool::new(false);

fn thumb_pelapor(_: &Path, _: u32) -> Option<Vec<u8>> {
    THUMB_DIPANGGIL.store(true, Ordering::SeqCst);
    Some(vec![9])
}

#[cfg(windows)]
#[test]
fn r36_file_hanya_online_tidak_dibuka() {
    let f = Fixture::new();
    // Tiap jenis: bila dibuka hasilnya bukan Meta (isinya valid). Semuanya harus Meta berketerangan.
    fs::write(f.p("a.txt"), "zeta").unwrap();
    fs::write(f.p("a.png"), png_polos(4, 4)).unwrap();
    fs::write(f.p("a.jpg"), jpeg_exif("A", "B", "2020:01:01 00:00:00", 1, 1, Some((1, 1)), 1)).unwrap();
    tulis_docx(&f.p("a.docx"), &dokumen_docx(&par("zeta")));
    tulis_xlsx(&f.p("a.xlsx"), &lembar("<row><c><v>1</v></c></row>"), &lembar(""), &string_bersama(&[]));
    tulis_zip(&f.p("a.zip"), &[("x.txt", b"zeta")]);
    fs::write(f.p("a.heic"), b"x").unwrap();
    fs::write(f.p("a.pdf"), b"%PDF").unwrap();
    let catatan = Preview::Meta { note: "Tidak dipratinjau: hanya tersimpan online".into() };
    for n in ["a.txt", "a.png", "a.jpg", "a.docx", "a.xlsx", "a.zip", "a.heic", "a.pdf"] {
        tandai_hanya_online(&f.p(n));
        let p = f.p(n);
        let r = dengan_batas(30, move || {
            preview_opsi(&p, Some("zeta"), None, Opsi { anggaran: Duration::from_secs(10), pool: Pool::baru(4), thumbnail: thumb_pelapor, pengait: PengaitUji::Tidak })
        });
        assert_eq!(r, catatan, "{n}");
    }
    let r = pv(&f.p("a.zip"), None, Some("x.txt"));
    assert_eq!(r, catatan, "entri arsip hanya-online");
    assert!(!THUMB_DIPANGGIL.load(Ordering::SeqCst), "thumbnail Shell tidak boleh disentuh");
    // Thumbnail langsung ke Shell juga menolak, bahkan untuk gambar yang bisa dibuatkan thumbnail.
    assert_eq!(shell::thumbnail(&f.p("a.png"), 512), None);
    assert_eq!(shell::thumbnail(&f.p("a.heic"), 512), None);
}

#[test]
fn r36_lewat_anggaran_meta_dan_pekerja_dibatalkan() {
    let pool = Pool::baru(4);
    let f = Fixture::new();
    let p = f.p("a.txt");
    fs::write(&p, "x").unwrap();
    let mulai = Instant::now();
    let r = dengan_batas(10, move || {
        preview_opsi(&p, None, None, Opsi { anggaran: Duration::from_millis(150), pool, thumbnail: thumb_ada, pengait: PengaitUji::Tidur })
    });
    assert!(mulai.elapsed() < Duration::from_secs(3), "pemanggil tidak boleh menunggu pekerja");
    assert!(mulai.elapsed() >= Duration::from_millis(150));
    let Preview::Meta { note } = r else { panic!("harus Meta") };
    assert!(note.contains("batas waktu"), "{note}");
    // Tanda batal sampai ke thread yang telat: ia berhenti sendiri dan hitungan kembali ke nol.
    let tunggu = Instant::now();
    while pool.terbengkalai() != 0 {
        assert!(tunggu.elapsed() < Duration::from_secs(5), "pekerja tidak berhenti setelah dibatalkan");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn r36_pekerja_terbengkalai_dibatasi_lalu_langsung_meta() {
    let pool = Pool::baru(2);
    let f = Fixture::new();
    let p = f.p("a.txt");
    fs::write(&p, "isi").unwrap();
    let lepas = Arc::new(AtomicBool::new(false));
    let macet = |anggaran: Duration| {
        let (p, lepas) = (p.clone(), lepas.clone());
        dengan_batas(20, move || {
            let mulai = Instant::now();
            let r = preview_opsi(&p, None, None, Opsi { anggaran, pool, thumbnail: thumb_ada, pengait: PengaitUji::Macet(lepas) });
            (r, mulai.elapsed())
        })
    };
    for _ in 0..2 {
        let (r, _) = macet(Duration::from_millis(80));
        assert!(matches!(r, Preview::Meta { .. }));
    }
    assert_eq!(pool.terbengkalai(), 2);
    // Ketiga: anggaran 8 detik, tetapi langsung dikembalikan karena batas pekerja terbengkalai tercapai.
    let (r, lama) = macet(Duration::from_secs(8));
    assert!(lama < Duration::from_secs(2), "tidak boleh memulai pekerja baru: {lama:?}");
    let Preview::Meta { note } = r else { panic!() };
    assert!(note.contains("ditunda"), "{note}");
    assert_eq!(pool.terbengkalai(), 2);
    // Setelah pekerja selesai, pratinjau berjalan lagi.
    lepas.store(true, Ordering::SeqCst);
    let tunggu = Instant::now();
    while pool.terbengkalai() != 0 {
        assert!(tunggu.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
    let r = dengan_batas(10, move || preview_opsi(&p, None, None, opsi_dasar(Duration::from_secs(5), pool)));
    assert!(matches!(r, Preview::Teks { .. }), "{r:?}");
}

#[test]
fn r36_panik_di_parser_menjadi_meta() {
    let pool = Pool::baru(4);
    let f = Fixture::new();
    let p = f.p("a.txt");
    fs::write(&p, "isi").unwrap();
    let r = dengan_batas(10, move || {
        preview_opsi(&p, None, None, Opsi { anggaran: Duration::from_secs(5), pool, thumbnail: thumb_ada, pengait: PengaitUji::Panik })
    });
    let Preview::Meta { note } = r else { panic!("harus Meta") };
    assert!(note.contains("gagal"), "{note}");
    assert_eq!(pool.terbengkalai(), 0, "panik bukan thread terbengkalai");
}

#[test]
fn r36_panik_pada_thumbnail_menjadi_meta() {
    fn thumb_panik(_: &Path, _: u32) -> Option<Vec<u8>> {
        panic!("panik uji thumbnail");
    }
    let f = Fixture::new();
    let p = f.p("a.xyz");
    fs::write(&p, "x").unwrap();
    assert!(matches!(pv_thumb(&p, thumb_panik), Preview::Meta { .. }));
}

#[test]
fn r36_pratinjau_bawaan_memakai_anggaran_2_detik_dan_pool_bersama() {
    // `preview` (tanpa opsi) berfungsi untuk teks dan tidak meninggalkan pekerja.
    let f = Fixture::new();
    let p = f.p("a.txt");
    fs::write(&p, "halo zeta").unwrap();
    let r = dengan_batas(10, move || preview(&p, Some("zeta"), None));
    assert_eq!(r, Preview::Teks { content: "halo zeta".into(), truncated: false, hits: 1, ranges: vec![[5, 9]] });
}

// ---------------------------------------------------------------------------------------------
// Serialisasi ke frontend
// ---------------------------------------------------------------------------------------------

#[test]
fn r37_serialisasi_thumbnail_base64_dan_tag_jenis() {
    let v = serde_json::to_value(Preview::Thumbnail { png: b"foobar".to_vec() }).unwrap();
    assert_eq!(v, serde_json::json!({"kind": "Thumbnail", "png": "Zm9vYmFy"}));
    let v = serde_json::to_value(Preview::Meta { note: "x".into() }).unwrap();
    assert_eq!(v, serde_json::json!({"kind": "Meta", "note": "x"}));
    let v = serde_json::to_value(Preview::Gambar { path: PathBuf::from("a.png"), exif: Some(lega_core::preview::Exif { width: Some(1), height: None, taken: None, camera: None }) }).unwrap();
    assert_eq!(v["kind"], "Gambar");
    assert_eq!(v["path"], "a.png");
    assert_eq!(v["exif"]["height"], serde_json::Value::Null, "ukuran tak diketahui menjadi null, bukan 0");
    assert_eq!(base64(&[0xFB, 0xFF]), "+/8=");
}

// ---------------------------------------------------------------------------------------------
// shell.rs: fungsi murni dan galat file hilang (tidak menyentuh Shell)
// ---------------------------------------------------------------------------------------------

#[test]
fn shell_untuk_shell_membuang_awalan_verbatim() {
    assert_eq!(shell::untuk_shell(Path::new(r"\\?\C:\a b\c,d.txt")), r"C:\a b\c,d.txt");
    assert_eq!(shell::untuk_shell(Path::new(r"\\?\UNC\server\share\x.txt")), r"\\server\share\x.txt");
    assert_eq!(shell::untuk_shell(Path::new(r"C:\biasa\x.txt")), r"C:\biasa\x.txt");
    assert_eq!(shell::untuk_shell(Path::new(r#"D:\kutip "x" & y\é😀.txt"#)), r#"D:\kutip "x" & y\é😀.txt"#);
}

#[test]
fn shell_galat_shellexecute_berbahasa_indonesia() {
    for kode in [0, 2, 3, 5, 8, 26, 27, 31, 32, 1] {
        let t = shell::galat_shellexecute(kode);
        assert!(!t.is_empty());
        assert!(!t.to_lowercase().contains("error"), "{kode}: {t}");
    }
    assert!(shell::galat_shellexecute(31).contains("aplikasi"));
    assert!(shell::galat_shellexecute(2).contains("tidak ditemukan"));
    assert!(shell::galat_shellexecute(5).contains("ditolak"));
}

#[test]
fn shell_file_hilang_galat_tanpa_menyentuh_shell() {
    let f = Fixture::new();
    let hilang = f.p("tidak ada, x.txt");
    assert_eq!(shell::open_default(&hilang, true), Err(shell::BukaGalat::Gagal("File atau foldernya tidak ditemukan".to_string())));
    assert_eq!(shell::reveal(&hilang), Err("File atau foldernya tidak ditemukan".to_string()));
    assert_eq!(shell::thumbnail(&hilang, 512), None);
    assert!(panggilan(&hilang).is_empty());
}

/// Baca potongan PNG: (jenis, data), CRC diverifikasi.
fn potongan_png(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut i = 8;
    let mut out = vec![];
    while i < png.len() {
        let n = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
        let jenis: [u8; 4] = png[i + 4..i + 8].try_into().unwrap();
        let data = png[i + 8..i + 8 + n].to_vec();
        let crc = u32::from_be_bytes(png[i + 8 + n..i + 12 + n].try_into().unwrap());
        let mut c = 0xFFFF_FFFFu32;
        for &b in jenis.iter().chain(&data) {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        assert_eq!(!c, crc, "CRC potongan {}", String::from_utf8_lossy(&jenis));
        out.push((jenis, data));
        i += 12 + n;
    }
    out
}

/// (lebar, tinggi, piksel RGBA) dari PNG buatan `bgra_ke_png`.
fn urai_png(png: &[u8]) -> (u32, u32, Vec<u8>) {
    use std::io::Read;
    let p = potongan_png(png);
    assert_eq!(p.iter().map(|(j, _)| &j[..]).collect::<Vec<_>>(), [&b"IHDR"[..], b"IDAT", b"IEND"]);
    let ih = &p[0].1;
    let (w, h) = (u32::from_be_bytes(ih[0..4].try_into().unwrap()), u32::from_be_bytes(ih[4..8].try_into().unwrap()));
    assert_eq!(&ih[8..], [8, 6, 0, 0, 0]);
    let mut mentah = vec![];
    flate2::read::ZlibDecoder::new(&p[1].1[..]).read_to_end(&mut mentah).unwrap();
    let baris = w as usize * 4;
    assert_eq!(mentah.len(), (baris + 1) * h as usize);
    let mut rgba = vec![];
    for b in mentah.chunks(baris + 1) {
        assert_eq!(b[0], 0, "filter None");
        rgba.extend_from_slice(&b[1..]);
    }
    (w, h, rgba)
}

#[test]
fn shell_bgra_ke_png_urutan_warna_orientasi_dan_alfa() {
    // 2x2 BGRA, baris atas lebih dulu: merah, hijau / biru, putih setengah transparan (premultiplied).
    let bgra = [
        0, 0, 255, 255, /* merah */ 0, 255, 0, 255, /* hijau */ 255, 0, 0, 255, /* biru */ 64, 64, 64, 128, /* abu 25% premult */
    ];
    let (w, h, rgba) = urai_png(&shell::bgra_ke_png(2, 2, &bgra, true).unwrap());
    assert_eq!((w, h), (2, 2));
    assert_eq!(&rgba[0..4], [255, 0, 0, 255], "merah di kiri atas (BGR -> RGB, baris atas dulu)");
    assert_eq!(&rgba[4..8], [0, 255, 0, 255]);
    assert_eq!(&rgba[8..12], [0, 0, 255, 255], "baris kedua tetap di bawah");
    assert_eq!(&rgba[12..16], [128, 128, 128, 128], "premultiplied dibagi balik: 64 * 255 / 128, dibulatkan");
    // Tanpa premultiplied nilai warna dipertahankan.
    let (_, _, rgba) = urai_png(&shell::bgra_ke_png(2, 2, &bgra, false).unwrap());
    assert_eq!(&rgba[12..16], [64, 64, 64, 128]);
}

#[test]
fn shell_bgra_ke_png_alfa_nol_semua_dianggap_buram() {
    let (_, _, rgba) = urai_png(&shell::bgra_ke_png(2, 1, &[10, 20, 30, 0, 40, 50, 60, 0], true).unwrap());
    assert_eq!(rgba, [30, 20, 10, 255, 60, 50, 40, 255]);
    // Bila ada satu piksel beralfa, alfa nol di piksel lain tetap transparan.
    let (_, _, rgba) = urai_png(&shell::bgra_ke_png(2, 1, &[10, 20, 30, 0, 40, 50, 60, 255], true).unwrap());
    assert_eq!(rgba[3], 0);
}

#[test]
fn shell_bgra_ke_png_menolak_ukuran_tidak_cocok() {
    assert_eq!(shell::bgra_ke_png(2, 2, &[0; 15], false), None);
    assert_eq!(shell::bgra_ke_png(0, 2, &[], false), None);
    assert_eq!(shell::bgra_ke_png(u32::MAX, u32::MAX, &[0; 4], false), None);
}

/// Pemanggilan Shell sungguhan (thumbnail PNG lewat IShellItemImageFactory). Tidak menampilkan jendela,
/// tetapi memuat penyedia thumbnail Shell, jadi hanya jalan bila diminta: `cargo test -- --ignored`.
#[cfg(windows)]
#[test]
#[ignore = "memanggil Shell Windows sungguhan"]
fn shell_thumbnail_nyata_png_valid() {
    let f = Fixture::new();
    let p = f.p("foto.png");
    let mut piksel = vec![];
    for y in 0..64u32 {
        for x in 0..64u32 {
            piksel.extend_from_slice(&[0, (y * 4) as u8, (x * 4) as u8, 255]); // BGRA: merah naik ke kanan, hijau ke bawah
        }
    }
    fs::write(&p, shell::bgra_ke_png(64, 64, &piksel, false).unwrap()).unwrap();
    shell::izinkan_thumbnail_nyata(true);
    let png = shell::thumbnail(&p, 128);
    shell::izinkan_thumbnail_nyata(false);
    let png = png.expect("thumbnail Shell");
    let (w, h, rgba) = urai_png(&png);
    assert!(w <= 128 && h <= 128 && w > 0 && h > 0, "{w}x{h}");
    // Orientasi dan urutan kanal: merah naik ke kanan, hijau naik ke bawah.
    let px = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..][..4];
    assert!(px(w - 2, 1)[0] > px(1, 1)[0] + 100, "merah harus naik ke kanan");
    assert!(px(1, h - 2)[1] > px(1, 1)[1] + 100, "hijau harus naik ke bawah");
    assert_eq!(px(w / 2, h / 2)[3], 255);
}

// ---------------------------------------------------------------------------------------------
// Putaran perbaikan 1: hanya file biasa, pintasan, dan perbaikan kecil
// ---------------------------------------------------------------------------------------------

const CATATAN_BUKAN_BIASA: &str = "Tidak dipratinjau: bukan file biasa";
const CATATAN_TAUTAN: &str = "Tidak dipratinjau: tautan tidak diikuti";

fn harus_meta_cepat(p: &Path, catatan: &str) {
    let mulai = Instant::now();
    let r = pv(p, None, None);
    assert_eq!(r, Preview::Meta { note: catatan.to_string() }, "{}", p.display());
    assert!(mulai.elapsed() < Duration::from_secs(2), "{}: tidak boleh menunggu", p.display());
}

#[cfg(windows)]
#[test]
fn r36_jalur_perangkat_dan_pipa_ditolak_sebelum_dibuka() {
    let f = Fixture::new();
    for lurus in [
        r"\\.\pipe\lega-uji-tidak-ada",
        r"\\.\NUL",
        r"\\.\C:",
        r"\\?\GLOBALROOT\Device\Null",
        r"\\?\pipe\x",
        r"relatif.txt",
        r"C:relatif.txt",
    ] {
        harus_meta_cepat(Path::new(lurus), CATATAN_BUKAN_BIASA);
    }
    // Nama perangkat di dalam folder biasa (Win32 menafsirkannya sebagai perangkat), dan aliran data.
    for nama in ["NUL", "nul.txt", "CON", "aux.log", "COM1", "lpt9.md", "CONIN$", "NUL.tar.gz", "NUL ."] {
        harus_meta_cepat(&f.p(nama), CATATAN_BUKAN_BIASA);
    }
    fs::write(f.p("a.txt"), "x").unwrap();
    harus_meta_cepat(&f.p("a.txt:aliran"), CATATAN_BUKAN_BIASA);
}

#[cfg(windows)]
#[test]
fn r36_pipa_bernama_sungguhan_tidak_membuat_pekerja_macet() {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT};
    use windows::core::PCWSTR;
    let nama = format!(r"\\.\pipe\lega-uji-{}-{}", std::process::id(), Instant::now().elapsed().as_nanos());
    let w: Vec<u16> = std::ffi::OsStr::new(&nama).encode_wide().chain([0]).collect();
    // SAFETY: `w` berakhir NUL; handle pipa ditutup di akhir test.
    let h = unsafe { CreateNamedPipeW(PCWSTR(w.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 512, 512, 0, None) };
    assert!(!h.is_invalid(), "pipa gagal dibuat");
    harus_meta_cepat(Path::new(&nama), CATATAN_BUKAN_BIASA);
    // SAFETY: handle milik test ini.
    unsafe { windows::Win32::Foundation::CloseHandle(h).unwrap() };
}

#[cfg(windows)]
#[test]
fn r36_junction_dan_symlink_tidak_diikuti() {
    let f = Fixture::new();
    f.dir("asli");
    fs::write(f.p("asli/a.txt"), "isi").unwrap();
    let j = f.junction("tautan", "asli");
    harus_meta_cepat(&j, CATATAN_TAUTAN);
    // Symlink file memerlukan hak khusus; bila tidak ada, bagian ini dilewati.
    if std::os::windows::fs::symlink_file(f.p("asli/a.txt"), f.p("s.txt")).is_ok() {
        harus_meta_cepat(&f.p("s.txt"), CATATAN_TAUTAN);
        let arsip = f.p("z.zip");
        tulis_zip(&arsip, &[("a.txt", b"x")]);
        if std::os::windows::fs::symlink_file(&arsip, f.p("s.zip")).is_ok() {
            harus_meta_cepat(&f.p("s.zip"), CATATAN_TAUTAN);
        }
    }
}

static THUMB_PINTASAN: AtomicBool = AtomicBool::new(false);

fn thumb_pintasan(_: &Path, _: u32) -> Option<Vec<u8>> {
    THUMB_PINTASAN.store(true, Ordering::SeqCst);
    Some(vec![1])
}

#[test]
fn r36_pintasan_tidak_dibuatkan_thumbnail_shell() {
    let f = Fixture::new();
    for ext in ["lnk", "url", "scf", "library-ms", "searchconnector-ms", "search-ms", "website", "appref-ms", "LNK", "theme", "themepack", "settingcontent-ms", "desklink", "mydocs", "glk", "pif"] {
        let p = f.p(&format!("x.{ext}"));
        fs::write(&p, "[InternetShortcut]\nURL=file://server.invalid/x").unwrap();
        let r = pv_thumb(&p, thumb_pintasan);
        let Preview::Meta { note } = r else { panic!("{ext}: harus Meta") };
        assert!(note.to_lowercase().contains("pintasan"), "{ext}: {note}");
    }
    assert!(!THUMB_PINTASAN.load(Ordering::SeqCst), "thumbnail Shell tidak boleh disentuh untuk pintasan");
    // Jenis lain tetap boleh.
    let q = f.p("x.heic");
    fs::write(&q, "x").unwrap();
    assert!(matches!(pv_thumb(&q, thumb_pintasan), Preview::Thumbnail { .. }));
}

#[test]
fn r37_docx_kotak_teks_dalam_paragraf_tidak_menghilangkan_teks_luar() {
    let f = Fixture::new();
    let p = f.p("kotak.docx");
    let isi = "<w:p><w:r><w:t>sebelum </w:t></w:r><w:r><w:pict><w:txbxContent><w:p><w:r><w:t>dalam kotak</w:t></w:r></w:p></w:txbxContent></w:pict></w:r><w:r><w:t>sesudah</w:t></w:r></w:p>";
    tulis_docx(&p, &dokumen_docx(isi));
    let Preview::Docx { paragraphs, .. } = pv(&p, None, None) else { panic!() };
    assert_eq!(paragraphs, ["dalam kotak", "sebelum sesudah"]);
}

#[test]
fn r37_docx_alternatecontent_fallback_tidak_menggandakan_teks() {
    let f = Fixture::new();
    let p = f.p("alt.docx");
    let isi = "<w:p><w:r><mc:AlternateContent xmlns:mc=\"urn:mc\"><mc:Choice Requires=\"wps\"><w:txbxContent><w:p><w:r><w:t>satu kali</w:t></w:r></w:p></w:txbxContent></mc:Choice>\
               <mc:Fallback><w:pict><w:txbxContent><w:p><w:r><w:t>satu kali</w:t></w:r></w:p></w:txbxContent></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>";
    tulis_docx(&p, &dokumen_docx(isi));
    let Preview::Docx { paragraphs, .. } = pv(&p, Some("satu"), None) else { panic!() };
    assert_eq!(paragraphs, ["satu kali"]);
}

#[test]
fn r37_xml_rusak_di_tengah_menandai_terpotong() {
    let f = Fixture::new();
    let d = f.p("rusak.docx");
    tulis_docx(&d, &format!("<w:document xmlns:w=\"{NS_W}\"><w:body>{}<w:p><w:r><w:t>x</w:q></w:p>", par("sebelum")));
    let Preview::Docx { truncated, .. } = pv(&d, None, None) else { panic!() };
    assert!(truncated);
    let x = f.p("rusak.xlsx");
    tulis_xlsx(&x, "<worksheet><sheetData><row><c r=\"A1\"><v>1</v></c></row><row><c></q>", &lembar(""), &string_bersama(&[]));
    let Preview::Sheet { truncated, .. } = pv(&x, None, None) else { panic!() };
    assert!(truncated);
}

#[test]
fn r37_teks_bom_utf32_bukan_utf16() {
    let teks = "Zeta é 😀";
    let mut le = vec![0xFF, 0xFE, 0, 0];
    le.extend(teks.chars().flat_map(|c| (c as u32).to_le_bytes()));
    let mut be = vec![0, 0, 0xFE, 0xFF];
    be.extend(teks.chars().flat_map(|c| (c as u32).to_be_bytes()));
    for b in [le, be] {
        let Preview::Teks { content, .. } = teks_dari_bytes(&b, None) else { panic!("harus Teks") };
        assert_eq!(content, teks);
    }
}

#[test]
fn r37_xlsx_waktu_saja_dan_angka_15_digit() {
    let f = Fixture::new();
    let p = f.p("waktu.xlsx");
    let baris = "<row r=\"1\">\
        <c r=\"A1\" s=\"3\"><v>0.5208333333333334</v></c>\
        <c r=\"B1\" s=\"4\"><v>45000.5</v></c>\
        <c r=\"C1\"><v>0.30000000000000004</v></c>\
        <c r=\"D1\"><v>12345.678901234567</v></c>\
        <c r=\"E1\" s=\"2\"><v>45000.5</v></c></row>";
    tulis_zip(
        &p,
        &[
            ("xl/workbook.xml", buku("rId1", "rId2").as_bytes()),
            ("xl/_rels/workbook.xml.rels", RELASI.as_bytes()),
            ("xl/styles.xml", GAYA_WAKTU.as_bytes()),
            ("xl/worksheets/sheet1.xml", lembar(baris).as_bytes()),
        ],
    );
    let Preview::Sheet { rows, .. } = pv(&p, None, None) else { panic!() };
    assert_eq!(rows, [["12:30:00", "2023-03-15 12:00:00", "0.3", "12345.6789012346", "2023-03-15"]]);
}

const GAYA_WAKTU: &str = "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
    <numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"dd/mm/yyyy\"/><numFmt numFmtId=\"165\" formatCode=\"yyyy\\-mm\\-dd\\ hh:mm\"/></numFmts>\
    <cellXfs count=\"5\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/><xf numFmtId=\"21\"/><xf numFmtId=\"165\"/></cellXfs></styleSheet>";

// ---------------------------------------------------------------------------------------------
// Putaran perbaikan 2
// ---------------------------------------------------------------------------------------------

#[test]
fn r36_jalur_unc_pipa_dan_mailslot_ditolak() {
    for buruk in [
        r"\\localhost\pipe\x", r"\\127.0.0.1\pipe\x", r"\\?\UNC\localhost\pipe\x", r"\\LOCALHOST\PIPE\x", r"\\?\UNC\127.0.0.1\Pipe\a\b", r"\\localhost\mailslot\x",
        r"\\?\UNC\localhost\MailSlot\x", r"\\server\pipe", r"\\server\PIPE\",
    ] {
        assert!(!jalur_biasa(Path::new(buruk)), "{buruk}");
    }
    for ok in [r"\\server\share\pipe.txt", r"\\server\share\pipe\a.txt", r"\\?\UNC\server\data\mailslot.txt", r"\\server\pipes\a.txt"] {
        assert!(jalur_biasa(Path::new(ok)), "{ok}");
    }
}

#[cfg(windows)]
#[test]
fn r36_pratinjau_unc_pipa_adalah_meta_cepat() {
    for p in [r"\\localhost\pipe\lega-uji", r"\\127.0.0.1\pipe\lega-uji", r"\\?\UNC\localhost\pipe\lega-uji", r"\\localhost\mailslot\lega-uji"] {
        harus_meta_cepat(Path::new(p), CATATAN_BUKAN_BIASA);
    }
}

#[cfg(windows)]
#[test]
fn r36_foto_pdf_media_gagal_dibuka_adalah_meta() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new();
    let mut kunci = vec![];
    for (nama, isi) in [("a.png", png_polos(4, 4)), ("a.jpg", jpeg_polos(4, 4, 0)), ("a.pdf", b"%PDF-1.4".to_vec()), ("a.mp4", b"xxxxftypmp42".to_vec()), ("a.mp3", b"ID3".to_vec())] {
        let p = f.p(nama);
        fs::write(&p, isi).unwrap();
        // Dibuka eksklusif (share_mode 0): pembukaan oleh pratinjau gagal dengan pelanggaran berbagi.
        kunci.push(fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap());
        let r = pv(&p, None, None);
        assert_eq!(r, Preview::Meta { note: "File tidak bisa dibuka".into() }, "{nama}");
    }
    drop(kunci);
    assert!(matches!(pv(&f.p("a.png"), None, None), Preview::Gambar { .. }));
    assert!(matches!(pv(&f.p("a.pdf"), None, None), Preview::Pdf { .. }));
    assert!(matches!(pv(&f.p("a.mp4"), None, None), Preview::Media { .. }));
}

fn xlsx_format(kode: &str, nilai: &str, gaya_id: u32) -> String {
    let f = Fixture::new();
    let p = f.p("fmt.xlsx");
    let kode = kode.replace('&', "&amp;").replace('"', "&quot;");
    let gaya = format!(
        "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><numFmts count=\"1\"><numFmt numFmtId=\"170\" formatCode=\"{kode}\"/></numFmts>\
         <cellXfs count=\"2\"><xf numFmtId=\"{gaya_id}\"/><xf numFmtId=\"{gaya_id}\"/></cellXfs></styleSheet>"
    );
    let sheet = lembar(&format!("<row><c s=\"1\"><v>{nilai}</v></c></row>"));
    tulis_zip(
        &p,
        &[
            ("xl/workbook.xml", buku("rId1", "rId2").as_bytes()),
            ("xl/_rels/workbook.xml.rels", RELASI.as_bytes()),
            ("xl/styles.xml", gaya.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ],
    );
    let Preview::Sheet { rows, .. } = pv(&p, None, None) else { panic!("harus Sheet") };
    rows[0][0].clone()
}

#[test]
fn r37_xlsx_kurung_mata_uang_dan_warna_bukan_waktu() {
    for kode in ["[$USD] #,##0.00", "[$SEK] #,##0.00", "[$CHF] #,##0.00", "[$-421]#,##0.00", "[White]0.00", "[Red]0.00", "[Blue]#,##0", "[Color10]0.00", "[$CHF-807] #,##0.00", "[>=100]0.0;0.00"] {
        assert_eq!(xlsx_format(kode, "1500", 170), "1500", "{kode}");
    }
}

#[test]
fn r37_xlsx_kurung_waktu_berlalu_dan_id_bawaan_waktu() {
    // [h]:mm di atas 24 jam menampilkan total jam.
    assert_eq!(xlsx_format("[h]:mm", "1.5", 170), "36:00:00");
    assert_eq!(xlsx_format("[hh]:mm:ss", "2.25", 170), "54:00:00");
    // Semua kode waktu berlalu ditampilkan sebagai total jam `J:MM:DD` (bukan total menit/detik).
    assert_eq!(xlsx_format("[mm]:ss", "0.5", 170), "12:00:00");
    assert_eq!(xlsx_format("[h]:mm", "0.5", 170), "12:00:00");
    // Id bawaan 32-35 hanya waktu, 46 elapsed.
    for id in [32, 33, 34, 35] {
        assert_eq!(xlsx_format("General", "45000.5", id), "12:00:00", "id {id}");
    }
    assert_eq!(xlsx_format("General", "1.5", 46), "36:00:00");
    // Format tanggal-jam kustom dan tanggal saja tidak berubah.
    assert_eq!(xlsx_format("yyyy-mm-dd hh:mm", "45000.5", 170), "2023-03-15 12:00:00");
    assert_eq!(xlsx_format("[Red]dd/mm/yyyy", "45000.5", 170), "2023-03-15");
}

#[test]
fn shell_semua_pintu_publik_menolak_jalur_bukan_file_biasa() {
    let f = Fixture::new();
    fs::write(f.p("a.txt"), "x").unwrap();
    let buruk = [r"\\.\pipe\x", r"\\localhost\pipe\x", r"\\?\UNC\localhost\mailslot\x", r"\\.\NUL", "relatif.txt"];
    for b in buruk {
        let p = Path::new(b);
        assert!(matches!(shell::open_default(p, true), Err(shell::BukaGalat::Gagal(_))), "open_default {b}");
        assert!(shell::reveal(p).is_err(), "reveal {b}");
        assert_eq!(shell::thumbnail(p, 128), None, "thumbnail {b}");
        assert!(panggilan(p).is_empty(), "{b}: tidak boleh sampai ke langkah akhir");
    }
    for nama in ["NUL", "con.txt", "a.txt:aliran"] {
        let p = f.p(nama);
        assert!(matches!(shell::open_default(&p, true), Err(shell::BukaGalat::Gagal(_))), "open_default {nama}");
        assert!(shell::reveal(&p).is_err(), "reveal {nama}");
        assert_eq!(shell::thumbnail(&p, 128), None, "thumbnail {nama}");
        assert!(panggilan(&p).is_empty(), "{nama}: tidak boleh sampai ke langkah akhir");
    }
    // Folder: open_default dan thumbnail butuh file biasa.
    let d = f.dir("folder");
    assert!(matches!(shell::open_default(&d, true), Err(shell::BukaGalat::Gagal(_))));
    assert_eq!(shell::thumbnail(&d, 128), None);
    assert!(panggilan(&d).is_empty());
}

#[cfg(windows)]
#[test]
fn shell_open_default_dan_thumbnail_menolak_tautan_dan_reveal_hanya_hanya_online_tanpa_unduh() {
    let f = Fixture::new();
    f.dir("asli");
    let j = f.junction("tautan", "asli");
    assert!(matches!(shell::open_default(&j, true), Err(shell::BukaGalat::Gagal(_))), "junction tidak dibuka");
    assert_eq!(shell::thumbnail(&j, 128), None);
    assert!(panggilan(&j).is_empty());
    // Hanya-online: thumbnail menolak (tidak mengunduh).
    fs::write(f.p("o.png"), png_polos(4, 4)).unwrap();
    tandai_hanya_online(&f.p("o.png"));
    assert_eq!(shell::thumbnail(&f.p("o.png"), 128), None);
    assert!(panggilan(&f.p("o.png")).is_empty(), "hanya-online tidak sampai ke Shell");
    // `reveal` menerima file hanya-online (memilihnya di Explorer tidak mengunduh); `open_default` juga,
    // karena pengguna sengaja membukanya.
    let o = f.p("o.png");
    assert_eq!(shell::reveal(&o), Ok(()));
    assert_eq!(panggilan(&o), [shell::Peluncuran::Tampilkan(shell::untuk_shell(&o))]);
    assert_eq!(shell::open_default(&o, false), Ok(()));
    assert_eq!(panggilan(&o).len(), 2);
}

#[cfg(windows)]
#[test]
fn shell_aliran_data_nyata_ditolak_oleh_penjaga_jalur() {
    // Aliran NTFS sungguhan: ada di disk dan `is_file()`, jadi hanya `jalur_biasa` yang menolaknya.
    let f = Fixture::new();
    let utama = f.p("a.txt");
    fs::write(&utama, "x").unwrap();
    let ads = f.p("a.txt:aliran.txt");
    fs::write(&ads, "tersembunyi").unwrap();
    assert!(fs::symlink_metadata(&ads).unwrap().is_file(), "aliran harus tampak sebagai file");
    assert!(matches!(shell::open_default(&ads, true), Err(shell::BukaGalat::Gagal(_))));
    assert!(shell::reveal(&ads).is_err());
    assert_eq!(shell::thumbnail(&ads, 128), None);
    assert!(panggilan(&ads).is_empty(), "tidak boleh sampai ke langkah akhir");
    harus_meta_cepat(&ads, CATATAN_BUKAN_BIASA);
}

#[test]
fn shell_mode_uji_aktif_di_test_jadi_peluncuran_hanya_dicatat() {
    const { assert!(lega_core::MODE_UJI, "test lega-core harus berjalan dengan perekam, bukan Shell sungguhan") };
}

#[test]
fn r36_jalur_normalisasi_titik_dan_spasi_ditolak() {
    for buruk in [
        r"\\localhost\.\pipe\x.txt", r"\\localhost\x\..\pipe\x.txt", r"\\localhost\pipe.\x.txt", r"\\localhost\pipe \x.txt", r"\\localhost\\pipe\x.txt",
        r"\\?\UNC\localhost\.\pipe\x", r"\\?\UNC\localhost\pipe.\x", r"C:\a\..\b.txt", r"C:\a\.\b.txt", r"\\?\C:\a\..\b.txt", r"C:\a\b.txt.", r"C:\a\b.txt ",
        r"C:\a.\b.txt", r"C:\a \b.txt", r"\\?\C:\a\b.", r"C:/a/../b.txt", r"\\server\share\..\x",
    ] {
        assert!(!jalur_biasa(Path::new(buruk)), "{buruk}");
    }
    for ok in [r"C:\a\laporan.v1.2.txt", r"C:\a\.tmpAbC\x.txt", r"C:\a\b..c.txt", r"\\?\C:\a\laporan.v1.2.txt", r"\\server\share\a.b.c", r"C:\a b\c d.txt"] {
        assert!(jalur_biasa(Path::new(ok)), "{ok}");
    }
}

// ------------------------------------------------------------------ R-36/R-2: pembukaan file diperiksa pada pegangan

#[test]
fn r36_r2_buka_file_menolak_folder_junction_dan_symlink_dan_menerima_file_biasa() {
    let fx = Fixture::new();
    let biasa = fx.file("biasa.txt", 10);
    assert!(lega_core::preview::buka_file(&biasa).is_ok());
    let folder = fx.dir("folder");
    assert!(lega_core::preview::buka_file(&folder).is_err(), "folder bukan file");
    #[cfg(windows)]
    {
        let j = fx.junction("tautan_folder", "folder");
        assert!(lega_core::preview::buka_file(&j).is_err(), "junction tidak diikuti dan bukan file");
        // Symlink file butuh hak khusus (mode pengembang); dilewati bila tidak bisa dibuat.
        let s = fx.p("tautan_file.txt");
        if std::os::windows::fs::symlink_file(&biasa, &s).is_ok() {
            assert!(lega_core::preview::buka_file(&s).is_err(), "symlink file tidak diikuti");
        }
        assert!(lega_core::preview::buka_file(Path::new("NUL")).is_err(), "perangkat ditolak");
    }
}
