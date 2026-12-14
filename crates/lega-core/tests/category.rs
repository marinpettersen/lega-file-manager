//! Tes kategori file (R-9): pemetaan ekstensi ke kategori dan jenis file.

use lega_core::{Category, FileKind, category_of, file_kind_of};

#[test]
fn r9_kategori_ekstensi() {
    assert_eq!(category_of("a.MP4"), Category::Media);
    assert_eq!(category_of("b.tar.gz"), Category::Arsip);
    assert_eq!(category_of("c.rs"), Category::Kode);
    assert_eq!(category_of("d.dll"), Category::App);
    assert_eq!(category_of("e.xlsx"), Category::Doc);
    assert_eq!(category_of("noext"), Category::Lainnya);
    assert_eq!(file_kind_of("x.vhdx"), FileKind::ImageDisk);
    assert_eq!(file_kind_of("setup.msi"), FileKind::Installer);
}

#[test]
fn r9_ekstensi_ganda_dan_tepi() {
    assert_eq!(category_of("data.TAR.XZ"), Category::Arsip);
    assert_eq!(file_kind_of("data.tgz"), FileKind::Arsip);
    assert_eq!(category_of("disk.iso"), Category::Arsip);
    assert_eq!(file_kind_of("disk.iso"), FileKind::ImageDisk);
    assert_eq!(category_of(".gitignore"), Category::Lainnya);
    assert_eq!(category_of("akhir."), Category::Lainnya);
    assert_eq!(category_of("foto é 😀.jpg"), Category::Media);
    assert_eq!(file_kind_of("foto.jpg"), FileKind::Gambar);
    assert_eq!(file_kind_of("lagu.flac"), FileKind::Audio);
    assert_eq!(file_kind_of("catatan.txt"), FileKind::Teks);
    assert_eq!(file_kind_of("laporan.pdf"), FileKind::Dokumen);
    assert_eq!(file_kind_of("film.mkv"), FileKind::Video);
    assert_eq!(file_kind_of("app.exe"), FileKind::Installer);
    assert_eq!(file_kind_of("x.zzz"), FileKind::Lainnya);
}

#[test]
fn r9_kategori_serde_huruf_kecil() {
    assert_eq!(serde_json::to_string(&Category::Arsip).unwrap(), "\"arsip\"");
    assert_eq!(serde_json::to_string(&Category::Lainnya).unwrap(), "\"lainnya\"");
}
