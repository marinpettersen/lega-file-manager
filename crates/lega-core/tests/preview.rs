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
    MAKS_BARIS, MAKS_KARAKTER_PARAGRAF, MAKS_KOLOM, MAKS_PARAGRAF, MAKS_TEKS, Opsi, PengaitUji, Pool, Preview, base64, dimensi_gambar, preview, preview_opsi,
    teks_dari_bytes,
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
fn jpeg_exif(make: &str, model: &str, taken: &str, ex_w: u32, ex_h: u32, sof: Option<(u16, u16)>) -> Vec<u8> {
    let z = |s: &str| [s.as_bytes(), &[0]].concat();
    let (make, model, taken) = (z(make), z(model), z(taken));
    // Nilai <= 4 byte disimpan langsung di entri; yang lebih panjang di area data, sesudah IFD0
    // (di 8: 2 + 3*12 + 4 = 42 byte, jadi data mulai di 50).
    let mut data: Vec<u8> = vec![];
    let nilai = |s: &Vec<u8>, data: &mut Vec<u8>| -> u32 {
        if s.len() <= 4 {
            u32::from_le_bytes([s[0], *s.get(1).unwrap_or(&0), *s.get(2).unwrap_or(&0), *s.get(3).unwrap_or(&0)])
        } else {
            let o = 50 + data.len() as u32;
            data.extend(s);
            o
        }
    };
    let v_make = nilai(&make, &mut data);
    let v_model = nilai(&model, &mut data);
    while data.len() % 2 == 1 {
        data.push(0);
    }
    let off_exif = 50 + data.len() as u32;
    let off_taken = off_exif + 2 + 3 * 12 + 4;
    let mut t = b"II*\0".to_vec();
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&3u16.to_le_bytes());
    t.extend(entri_tiff(0x010F, 2, make.len() as u32, v_make));
    t.extend(entri_tiff(0x0110, 2, model.len() as u32, v_model));
    t.extend(entri_tiff(0x8769, 4, 1, off_exif));
    t.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(t.len(), 50);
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
    let Preview::Teks { content, truncated, hits } = pv(&p, None, None) else { panic!("harus Teks") };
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
    assert_eq!(pv(&p, None, None), Preview::Teks { content: "halo\ndunia".into(), truncated: false, hits: 0 });
    let kosong = f.p("kosong.txt");
    fs::write(&kosong, "").unwrap();
    assert_eq!(pv(&kosong, None, None), Preview::Teks { content: String::new(), truncated: false, hits: 0 });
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
    assert_eq!(r, Preview::Teks { content: "halo zeta".into(), truncated: false, hits: 1 });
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
        assert_eq!(pv(&p, Some("zeta"), None), Preview::Teks { content: teks.into(), truncated: false, hits: 2 }, "{nama}");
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
    let Preview::Docx { paragraphs, hits, truncated } = pv(&p, Some("zeta"), None) else { panic!("harus Docx") };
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
    assert_eq!(rows, [["BENAR", "", "2023-03-15", "2023-03-15 12:00:00", "abcd", "hasil", "#N/A", "3.14", "a & b"]]);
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
        assert_eq!(r, Preview::Teks { content: "Zeta dan zeta lagi".into(), truncated: false, hits: 2 }, "{nama}");
        // Entri biner: aturan yang sama dengan file teks.
        assert_eq!(pv(&f.p(nama), None, Some("x/lain.bin")), Preview::Meta { note: "Entri ini tidak bisa dipratinjau tanpa mengekstraknya ke disk".into() }, "{nama}");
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
        Preview::Docx { paragraphs: vec!["zeta di dalam zip".into()], hits: 1, truncated: false }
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

#[test]
fn r37_arsip_entri_butuh_path_tidak_diekstrak() {
    let f = Fixture::new();
    let png = png_polos(4, 4);
    tulis_zip(&f.p("a.zip"), &[("a/foto.png", &png), ("a/doc.pdf", b"%PDF-1.4"), ("a/lagu.mp3", b"ID3"), ("a/x.heic", b"....")]);
    let sebelum = nama_di_folder(f.path());
    for entri in ["a/foto.png", "a/doc.pdf", "a/lagu.mp3", "a/x.heic"] {
        let r = pv(&f.p("a.zip"), None, Some(entri));
        assert_eq!(r, Preview::Meta { note: "Entri ini tidak bisa dipratinjau tanpa mengekstraknya ke disk".into() }, "{entri}");
    }
    assert_eq!(nama_di_folder(f.path()), sebelum, "tidak ada file yang dibuat");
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
    fs::write(&p, jpeg_exif("Acme", "Cam 7", "2023:05:01 10:20:30", 4000, 3000, Some((640, 480)))).unwrap();
    let Preview::Gambar { exif, .. } = pv(&p, None, None) else { panic!() };
    let e = exif.expect("exif");
    assert_eq!((e.width, e.height), (Some(640), Some(480)));
    assert_eq!(e.taken.as_deref(), Some("2023-05-01 10:20:30"));
    assert_eq!(e.camera.as_deref(), Some("Acme Cam 7"));
    // Model yang sudah diawali merek tidak digandakan.
    let q = f.p("foto2.jpg");
    fs::write(&q, jpeg_exif("Acme", "ACME Cam 7", "2024:01:02 03:04:05", 10, 20, Some((10, 20)))).unwrap();
    let Preview::Gambar { exif, .. } = pv(&q, None, None) else { panic!() };
    assert_eq!(exif.unwrap().camera.as_deref(), Some("ACME Cam 7"));
}

#[test]
fn r37_foto_exif_tanpa_sof_memakai_ukuran_exif_dan_tanggal_kosong_diabaikan() {
    let f = Fixture::new();
    let p = f.p("tanpa_sof.jpg");
    fs::write(&p, jpeg_exif("", "", "    :  :     :  :  ", 4000, 3000, None)).unwrap();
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
    fs::write(f.p("a.jpg"), jpeg_exif("A", "B", "2020:01:01 00:00:00", 1, 1, Some((1, 1)))).unwrap();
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
    fs::write(f.p("a.jpg"), jpeg_exif("A", "B", "2020:01:01 00:00:00", 1, 1, Some((1, 1)))).unwrap();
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
    assert_eq!(r, Preview::Teks { content: "halo zeta".into(), truncated: false, hits: 1 });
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
    let hilang = f.p("tidak ada, \"x\".txt");
    assert_eq!(shell::open_default(&hilang), Err("File atau foldernya tidak ditemukan".to_string()));
    assert_eq!(shell::reveal(&hilang), Err("File atau foldernya tidak ditemukan".to_string()));
    assert_eq!(shell::thumbnail(&hilang, 512), None);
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
    let png = shell::thumbnail(&p, 128).expect("thumbnail Shell");
    let (w, h, rgba) = urai_png(&png);
    assert!(w <= 128 && h <= 128 && w > 0 && h > 0, "{w}x{h}");
    // Orientasi dan urutan kanal: merah naik ke kanan, hijau naik ke bawah.
    let px = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..][..4];
    assert!(px(w - 2, 1)[0] > px(1, 1)[0] + 100, "merah harus naik ke kanan");
    assert!(px(1, h - 2)[1] > px(1, 1)[1] + 100, "hijau harus naik ke bawah");
    assert_eq!(px(w / 2, h / 2)[3], 255);
}
