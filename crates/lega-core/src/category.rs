//! Kategori file menurut ekstensi (R-9). Satu tabel ekstensi tunggal untuk warna
//! petak (Category) dan filter File Besar / pratinjau (FileKind).

use serde::{Deserialize, Serialize};

/// Kategori untuk warna petak peta disk (R-9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// Aplikasi & cache
    App,
    /// Dokumen
    Doc,
    /// Media
    Media,
    /// Arsip & unduhan
    Arsip,
    /// Kode & toolchain
    Kode,
    /// Lainnya
    Lainnya,
}

/// Jenis file untuk filter File Besar dan pemilihan pratinjau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Video,
    Arsip,
    ImageDisk,
    Installer,
    Gambar,
    Dokumen,
    Teks,
    Audio,
    Lainnya,
}

/// Ekstensi (huruf kecil) dari nama file. Ekstensi ganda `tar.*` dikembalikan utuh.
/// Nama tanpa titik, berawalan titik saja (`.gitignore`), atau berakhiran titik
/// tidak punya ekstensi.
fn ekstensi(file_name: &str) -> Option<String> {
    let nama = file_name.to_lowercase();
    for ganda in ["tar.gz", "tar.xz", "tar.bz2", "tar.zst"] {
        if nama.len() > ganda.len() && nama.ends_with(&format!(".{ganda}")) {
            return Some(ganda.to_string());
        }
    }
    let (dasar, ext) = nama.rsplit_once('.')?;
    if dasar.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_string())
}

fn klasifikasi(file_name: &str) -> (Category, FileKind) {
    use Category as C;
    use FileKind as K;
    let Some(ext) = ekstensi(file_name) else {
        return (C::Lainnya, K::Lainnya);
    };
    match ext.as_str() {
        // Media: video
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg"
        | "3gp" => (C::Media, K::Video),
        // Media: audio
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" | "mid" => {
            (C::Media, K::Audio)
        }
        // Media: gambar
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "heif"
        | "raw" | "cr2" | "nef" | "arw" | "dng" | "psd" | "ico" | "svg" => (C::Media, K::Gambar),
        // Arsip
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "tgz" | "tar.gz"
        | "tar.xz" | "tar.bz2" | "tar.zst" | "cab" => (C::Arsip, K::Arsip),
        // Citra disk dan mesin virtual
        "iso" | "vhd" | "vhdx" | "img" | "vmdk" | "vdi" | "wim" | "esd" => {
            (C::Arsip, K::ImageDisk)
        }
        // Installer
        "msi" | "exe" | "msix" | "appx" | "msp" => (C::App, K::Installer),
        // Aplikasi, pustaka, dan cache
        "dll" | "sys" | "ocx" | "drv" | "cache" | "tmp" | "dmp" | "etl" | "pak" | "asar"
        | "apk" | "lnk" | "pdb" | "obj" | "bak" | "old" => (C::App, K::Lainnya),
        // Dokumen: format kantor dan PDF
        "pdf" | "doc" | "docx" | "dot" | "dotx" | "odt" | "rtf" | "epub" | "xls" | "xlsx"
        | "xlsm" | "ods" | "ppt" | "pptx" | "odp" | "pub" | "vsdx" | "mobi" => {
            (C::Doc, K::Dokumen)
        }
        // Dokumen: teks biasa
        "txt" | "md" | "log" | "csv" | "tsv" | "ini" | "cfg" | "conf" | "nfo" => {
            (C::Doc, K::Teks)
        }
        // Kode dan toolchain
        "rs" | "js" | "jsx" | "mjs" | "cjs" | "tsx" | "ts" | "py" | "java" | "kt" | "c" | "h"
        | "cpp" | "hpp" | "cc" | "cs" | "go" | "rb" | "php" | "swift" | "sh" | "ps1" | "bat"
        | "cmd" | "html" | "htm" | "css" | "scss" | "json" | "toml" | "yaml" | "yml" | "xml"
        | "sql" | "lock" | "gradle" | "vue" | "svelte" | "lua" | "dart" | "r" | "pyc"
        | "rlib" | "rmeta" | "o" | "a" | "lib" | "jar" | "class" | "whl" | "node" => {
            let teks = !matches!(
                ext.as_str(),
                "pyc" | "rlib" | "rmeta" | "o" | "a" | "lib" | "jar" | "class" | "whl" | "node"
            );
            (C::Kode, if teks { K::Teks } else { K::Lainnya })
        }
        _ => (C::Lainnya, K::Lainnya),
    }
}

/// Kategori warna petak untuk satu nama file (R-9).
pub fn category_of(file_name: &str) -> Category {
    klasifikasi(file_name).0
}

/// Jenis file untuk filter File Besar dan pratinjau.
pub fn file_kind_of(file_name: &str) -> FileKind {
    klasifikasi(file_name).1
}
