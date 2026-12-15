//! Pemeriksaan isi arsip (R-20 kelompok 3, R-21) dan pembacaan satu entri untuk pratinjau (R-37).
//!
//! Arsip adalah masukan tidak tepercaya, jadi ketahanan lebih penting daripada fitur:
//! - **Hanya membaca daftar, tidak pernah mengekstrak** (R-21). zip dan 7z dibaca dari
//!   direktori/header-nya; tar dilewati per header tanpa membaca isi (dengan `seek`); tar.gz
//!   harus didekompresi berurutan sehingga dibatasi `tgz_limit` byte hasil dekompresi.
//! - Jumlah entri per arsip dibatasi [`MAKS_ENTRI`]; lebih dari itu = `TerlaluBesar`.
//! - Tidak pernah panik dan tidak pernah `Err` dari [`list_entries`]: setiap arsip dibungkus
//!   `catch_unwind` (parser pihak ketiga bisa panik pada masukan jahat); panik = `Rusak`.
//! - Path entri hanya dinormalkan (`\` jadi `/`) dan dibandingkan sebagai teks. Tidak pernah
//!   dipakai untuk menyentuh sistem berkas, jadi `..` dan path mutlak aman (hanya tampil).
//!
//! Pemetaan status: kesalahan urai apa pun = `Rusak`; zip dengan entri terenkripsi atau 7z
//! dengan header/isi terenkripsi = `Terkunci` (zip yang namanya terbaca tetap menyertakan
//! entrinya); format lain (rar, xz, gz tunggal, ...) = `TidakDidukung`.

use std::cell::Cell;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::Serialize;

use crate::category::{FileKind, file_kind_of};
use crate::protect::{ProtectCtx, is_protected};
use crate::search::{Hit, KindFilter, MatchGroup, SearchOpts, mulai_dengan, name_score, normalize};
use crate::tree::{NodeId, Tree};

/// Ambang bawaan tar.gz (R-21): 2 GiB hasil dekompresi.
pub const TGZ_LIMIT_BAWAAN: u64 = 2 * 1024 * 1024 * 1024;
/// Batas bawaan satu entri yang dibaca untuk pratinjau (R-37): 20 MiB.
pub const BACA_MAKS_BAWAAN: u64 = 20 * 1024 * 1024;
/// Entri maksimal per arsip; lebih dari ini = `TerlaluBesar`.
pub const MAKS_ENTRI: usize = 200_000;
/// Anggaran memori header 7z (KiB). Header jahat yang meminta lebih = `TerlaluBesar`.
const BATAS_MEM_7Z_KB: usize = 256 * 1024;
/// Data 7z yang harus didekompresi sebelum entri target (blok solid) paling banyak sebesar ini.
const BATAS_SOLID_7Z: u64 = TGZ_LIMIT_BAWAAN;
const JEDA_PROGRES: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ArchiveStatus {
    Ok,
    TerlaluBesar,
    Terkunci,
    Rusak,
    TidakDidukung,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// Path di dalam arsip, `\` sudah jadi `/`. Tidak pernah dipakai untuk menyentuh disk.
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listing {
    pub status: ArchiveStatus,
    /// Terisi bila `status == Ok`, dan untuk zip `Terkunci` yang namanya terbaca. Kosong untuk
    /// status lain.
    pub entries: Vec<Entry>,
    /// Jumlah ukuran asli (belum dikompresi) semua entri file, dalam byte.
    pub total: u64,
}

impl Listing {
    fn kosong(status: ArchiveStatus) -> Listing {
        Listing { status, entries: Vec::new(), total: 0 }
    }

    fn dari(status: ArchiveStatus, entries: Vec<Entry>) -> Listing {
        let total = entries.iter().filter(|e| !e.is_dir).fold(0u64, |a, e| a.saturating_add(e.size));
        Listing { status, entries, total }
    }
}

/// Jenis arsip yang bisa diperiksa, dikenali dari ekstensi nama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Tar,
    Tgz,
    SevenZ,
}

/// Jenis arsip dari nama file (tanpa membedakan huruf besar-kecil); `None` = tidak didukung.
pub fn archive_kind(name: &str) -> Option<ArchiveKind> {
    let n = name.to_lowercase();
    if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
        Some(ArchiveKind::Tgz)
    } else if n.ends_with(".tar") {
        Some(ArchiveKind::Tar)
    } else if n.ends_with(".zip") {
        Some(ArchiveKind::Zip)
    } else if n.ends_with(".7z") {
        Some(ArchiveKind::SevenZ)
    } else {
        None
    }
}

/// Kegagalan membaca satu entri (R-37).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    /// Entri tidak ada di arsip.
    TidakDitemukan,
    /// Entri adalah folder.
    BukanFile,
    /// Ukuran entri (tertulis atau nyata) melebihi batas, atau arsip melewati batas pemeriksaan.
    TerlaluBesar,
    Terkunci,
    Rusak,
    TidakDidukung,
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ArchiveError::TidakDitemukan => "Entri tidak ditemukan di dalam arsip",
            ArchiveError::BukanFile => "Entri ini folder, bukan file",
            ArchiveError::TerlaluBesar => "Entri terlalu besar untuk dibaca",
            ArchiveError::Terkunci => "Arsip terkunci (berkata sandi)",
            ArchiveError::Rusak => "Arsip rusak",
            ArchiveError::TidakDidukung => "Format arsip belum didukung",
        })
    }
}

impl std::error::Error for ArchiveError {}

fn norm_path(p: &str) -> String {
    p.replace('\\', "/")
}

// ---------------------------------------------------------------------------------------------
// Daftar entri
// ---------------------------------------------------------------------------------------------

/// Daftar isi arsip tanpa mengekstrak (R-21). Tidak pernah panik dan tidak pernah gagal: masalah
/// dilaporkan lewat `status`. `tgz_limit` = batas byte hasil dekompresi untuk tar.gz (bawaan
/// [`TGZ_LIMIT_BAWAAN`]). `cancel` diperiksa setiap entri; bila dibatalkan, hasil **sebagian**
/// dengan status `Ok` dikembalikan, jadi pemanggil harus memeriksa `cancel` dan membuangnya.
///
/// File yang tidak bisa dibuka (hilang, terkunci proses lain) dilaporkan `Rusak`.
pub fn list_entries(path: &Path, tgz_limit: u64, cancel: &AtomicBool) -> Listing {
    list_impl(path, tgz_limit, MAKS_ENTRI, cancel)
}

/// Seperti [`list_entries`] dengan batas entri yang bisa diubah (hanya untuk uji).
#[cfg(feature = "test-hooks")]
pub fn list_entries_batas(path: &Path, tgz_limit: u64, maks_entri: usize, cancel: &AtomicBool) -> Listing {
    list_impl(path, tgz_limit, maks_entri, cancel)
}

fn list_impl(path: &Path, tgz_limit: u64, maks: usize, cancel: &AtomicBool) -> Listing {
    let nama = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(kind) = archive_kind(&nama) else {
        return Listing::kosong(ArchiveStatus::TidakDidukung);
    };
    let r = catch_unwind(AssertUnwindSafe(|| match kind {
        ArchiveKind::Zip => list_zip(path, maks, cancel),
        ArchiveKind::Tar => list_tar(path, maks, cancel),
        ArchiveKind::Tgz => list_tgz(path, tgz_limit, maks, cancel),
        ArchiveKind::SevenZ => list_7z(path, maks),
    }));
    r.unwrap_or_else(|_| Listing::kosong(ArchiveStatus::Rusak))
}

fn buka(path: &Path) -> Result<BufReader<File>, ()> {
    File::open(path).map(BufReader::new).map_err(|_| ())
}

fn nama_zip(e: &zip::read::ZipFileEntry<'_>) -> String {
    let s = e.name().map(|c| c.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(e.name_raw()).into_owned());
    norm_path(&s)
}

fn list_zip(path: &Path, maks: usize, cancel: &AtomicBool) -> Listing {
    let Ok(f) = buka(path) else { return Listing::kosong(ArchiveStatus::Rusak) };
    let z = match zip::ZipArchive::new(f) {
        Ok(z) => z,
        Err(zip::result::ZipError::InvalidPassword) => return Listing::kosong(ArchiveStatus::Terkunci),
        Err(_) => return Listing::kosong(ArchiveStatus::Rusak),
    };
    if z.len() > maks {
        return Listing::kosong(ArchiveStatus::TerlaluBesar);
    }
    let mut entries = Vec::with_capacity(z.len());
    let mut terkunci = false;
    for i in 0..z.len() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(e) = z.by_index_data(i) else { return Listing::kosong(ArchiveStatus::Rusak) };
        terkunci |= e.encrypted();
        entries.push(Entry { path: nama_zip(&e), size: e.size(), is_dir: e.is_dir() });
    }
    Listing::dari(if terkunci { ArchiveStatus::Terkunci } else { ArchiveStatus::Ok }, entries)
}

/// Pembungkus pembaca tar.gz: menghitung byte hasil dekompresi dan menghentikan bila melewati
/// batas atau dibatalkan. Alasan henti dititipkan di `sebab` karena `tar` hanya meneruskan `io::Error`.
struct Terbatas<'a, R> {
    inner: R,
    dibaca: u64,
    limit: u64,
    cancel: &'a AtomicBool,
    sebab: Rc<Cell<Sebab>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sebab {
    Tidak,
    Besar,
    Batal,
}

impl<R: Read> Read for Terbatas<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            self.sebab.set(Sebab::Batal);
            return Err(io::Error::other("dibatalkan"));
        }
        let n = self.inner.read(buf)?;
        self.dibaca = self.dibaca.saturating_add(n as u64);
        if self.dibaca > self.limit {
            self.sebab.set(Sebab::Besar);
            return Err(io::Error::other("melewati batas dekompresi"));
        }
        Ok(n)
    }
}

/// Hasil menelusuri header tar: entri, atau alasan berhenti.
enum Telusur {
    Selesai(Vec<Entry>),
    Status(ArchiveStatus),
}

fn tar_dir(t: tar::EntryType, path: &str) -> bool {
    t.is_dir() || path.ends_with('/')
}

fn telusur_tar<'a, R: Read + 'a>(
    iter: impl Iterator<Item = io::Result<tar::Entry<'a, R>>>,
    maks: usize,
    cancel: &AtomicBool,
    sebab: &Cell<Sebab>,
    panjang_file: Option<u64>,
) -> Telusur {
    let gagal = |sebab: &Cell<Sebab>| match sebab.get() {
        Sebab::Besar => Telusur::Status(ArchiveStatus::TerlaluBesar),
        _ => Telusur::Status(ArchiveStatus::Rusak),
    };
    let mut out = Vec::new();
    for e in iter {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let e = match e {
            Ok(e) => e,
            Err(_) => {
                if sebab.get() == Sebab::Batal {
                    break;
                }
                return gagal(sebab);
            }
        };
        let t = e.header().entry_type();
        if t.is_pax_global_extensions() || t.is_pax_local_extensions() || t.is_gnu_longname() || t.is_gnu_longlink() {
            continue;
        }
        if out.len() >= maks {
            return Telusur::Status(ArchiveStatus::TerlaluBesar);
        }
        // Tar polos dilewati dengan `seek`, yang tidak gagal di luar ujung file: entri yang isinya
        // melewati ujung file berarti terpotong.
        if panjang_file.is_some_and(|n| e.raw_file_position().saturating_add(e.size()) > n) {
            return Telusur::Status(ArchiveStatus::Rusak);
        }
        let path = norm_path(&String::from_utf8_lossy(&e.path_bytes()));
        let is_dir = tar_dir(t, &path);
        out.push(Entry { path, size: e.size(), is_dir });
    }
    Telusur::Selesai(out)
}

fn hasil_tar(t: Telusur) -> Listing {
    match t {
        Telusur::Selesai(v) => Listing::dari(ArchiveStatus::Ok, v),
        Telusur::Status(s) => Listing::kosong(s),
    }
}

fn list_tar(path: &Path, maks: usize, cancel: &AtomicBool) -> Listing {
    let Ok(f) = buka(path) else { return Listing::kosong(ArchiveStatus::Rusak) };
    let panjang = f.get_ref().metadata().map(|m| m.len()).ok();
    let mut ar = tar::Archive::new(f);
    // Dengan `seek`, isi entri dilewati tanpa dibaca.
    let Ok(it) = ar.entries_with_seek() else { return Listing::kosong(ArchiveStatus::Rusak) };
    hasil_tar(telusur_tar(it, maks, cancel, &Cell::new(Sebab::Tidak), panjang))
}

fn list_tgz(path: &Path, limit: u64, maks: usize, cancel: &AtomicBool) -> Listing {
    let Ok(f) = buka(path) else { return Listing::kosong(ArchiveStatus::Rusak) };
    let sebab = Rc::new(Cell::new(Sebab::Tidak));
    let r = Terbatas { inner: flate2::read::GzDecoder::new(f), dibaca: 0, limit, cancel, sebab: sebab.clone() };
    let mut ar = tar::Archive::new(r);
    let Ok(it) = ar.entries() else {
        return Listing::kosong(if sebab.get() == Sebab::Besar { ArchiveStatus::TerlaluBesar } else { ArchiveStatus::Rusak });
    };
    hasil_tar(telusur_tar(it, maks, cancel, &sebab, None))
}

fn status_7z(e: &sevenz_rust2::Error) -> ArchiveStatus {
    use sevenz_rust2::Error as E;
    match e {
        E::PasswordRequired | E::MaybeBadPassword(_) => ArchiveStatus::Terkunci,
        // Tanpa fitur `aes256` (sengaja, agar ringan) coder AES dilaporkan sebagai metode tak dikenal.
        E::UnsupportedCompressionMethod(m) if m.to_ascii_uppercase().contains("AES") => ArchiveStatus::Terkunci,
        E::MaxMemLimited { .. } | E::EntryLimitExceeded { .. } => ArchiveStatus::TerlaluBesar,
        _ => ArchiveStatus::Rusak,
    }
}

fn list_7z(path: &Path, maks: usize) -> Listing {
    let Ok(mut f) = buka(path) else { return Listing::kosong(ArchiveStatus::Rusak) };
    let ar = match sevenz_rust2::Archive::read_with_memory_limit(&mut f, &sevenz_rust2::Password::empty(), BATAS_MEM_7Z_KB) {
        Ok(a) => a,
        Err(e) => return Listing::kosong(status_7z(&e)),
    };
    if ar.files.len() > maks {
        return Listing::kosong(ArchiveStatus::TerlaluBesar);
    }
    let entries: Vec<Entry> = ar
        .files
        .iter()
        .map(|e| Entry { path: norm_path(e.name()), size: e.size(), is_dir: e.is_directory() })
        .collect();
    let terkunci = (0..ar.files.len()).any(|i| ar.is_file_encrypted(i));
    Listing::dari(if terkunci { ArchiveStatus::Terkunci } else { ArchiveStatus::Ok }, entries)
}

// ---------------------------------------------------------------------------------------------
// Baca satu entri (R-37)
// ---------------------------------------------------------------------------------------------

/// Baca isi satu entri, paling banyak `max` byte (bawaan [`BACA_MAKS_BAWAAN`]). Ukuran tertulis
/// maupun nyata yang melebihi `max` = `TerlaluBesar`: isi dialirkan lewat `take(max + 1)` dan
/// tidak pernah mempercayai ukuran tertulis saja. `entry` adalah `Entry::path` dari [`list_entries`].
/// Path entri hanya dibandingkan sebagai teks, tidak pernah dipakai untuk membuka file di disk.
/// Untuk tar.gz berlaku [`TGZ_LIMIT_BAWAAN`]; lihat [`read_entry_limit`].
pub fn read_entry(path: &Path, entry: &str, max: u64) -> Result<Vec<u8>, ArchiveError> {
    read_entry_limit(path, entry, max, TGZ_LIMIT_BAWAAN)
}

/// Seperti [`read_entry`] dengan `tgz_limit` sendiri: penelusuran tar.gz berhenti dengan
/// `TerlaluBesar` begitu byte hasil dekompresi melewatinya. Untuk 7z solid, blok yang harus
/// didekompresi sebelum entri target dibatasi 2 GiB.
pub fn read_entry_limit(path: &Path, entry: &str, max: u64, tgz_limit: u64) -> Result<Vec<u8>, ArchiveError> {
    let nama = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = archive_kind(&nama).ok_or(ArchiveError::TidakDidukung)?;
    let entry = norm_path(entry);
    catch_unwind(AssertUnwindSafe(|| match kind {
        ArchiveKind::Zip => baca_zip(path, &entry, max),
        ArchiveKind::Tar => baca_tar(path, &entry, max),
        ArchiveKind::Tgz => baca_tgz(path, &entry, max, tgz_limit),
        ArchiveKind::SevenZ => baca_7z(path, &entry, max),
    }))
    .unwrap_or(Err(ArchiveError::Rusak))
}

/// Baca paling banyak `max` byte; lebih dari itu = `TerlaluBesar`. Galat baca = `rusak`.
fn baca_terbatas(r: &mut dyn Read, max: u64, rusak: ArchiveError) -> Result<Vec<u8>, ArchiveError> {
    let mut buf = Vec::new();
    r.take(max.saturating_add(1)).read_to_end(&mut buf).map_err(|_| rusak)?;
    if buf.len() as u64 > max {
        return Err(ArchiveError::TerlaluBesar);
    }
    Ok(buf)
}

fn baca_zip(path: &Path, entry: &str, max: u64) -> Result<Vec<u8>, ArchiveError> {
    let f = buka(path).map_err(|_| ArchiveError::Rusak)?;
    let mut z = zip::ZipArchive::new(f).map_err(|_| ArchiveError::Rusak)?;
    let idx = (0..z.len())
        .find(|&i| z.by_index_data(i).is_ok_and(|e| nama_zip(&e) == entry))
        .ok_or(ArchiveError::TidakDitemukan)?;
    {
        let meta = z.by_index_data(idx).map_err(|_| ArchiveError::Rusak)?;
        if meta.is_dir() {
            return Err(ArchiveError::BukanFile);
        }
        if meta.encrypted() {
            return Err(ArchiveError::Terkunci);
        }
        if meta.size() > max {
            return Err(ArchiveError::TerlaluBesar);
        }
    }
    let mut zf = z.by_index(idx).map_err(|e| match e {
        zip::result::ZipError::InvalidPassword => ArchiveError::Terkunci,
        zip::result::ZipError::CompressionMethodNotSupported(_) => ArchiveError::TidakDidukung,
        _ => ArchiveError::Rusak,
    })?;
    baca_terbatas(&mut zf, max, ArchiveError::Rusak)
}

fn cari_tar<'a, R: Read + 'a>(
    iter: impl Iterator<Item = io::Result<tar::Entry<'a, R>>>,
    entry: &str,
    max: u64,
    sebab: &Cell<Sebab>,
) -> Result<Vec<u8>, ArchiveError> {
    let galat = |s: &Cell<Sebab>| if s.get() == Sebab::Besar { ArchiveError::TerlaluBesar } else { ArchiveError::Rusak };
    for e in iter {
        let mut e = e.map_err(|_| galat(sebab))?;
        let t = e.header().entry_type();
        if t.is_pax_global_extensions() || t.is_pax_local_extensions() || t.is_gnu_longname() || t.is_gnu_longlink() {
            continue;
        }
        if norm_path(&String::from_utf8_lossy(&e.path_bytes())) != entry {
            continue;
        }
        if t.is_dir() {
            return Err(ArchiveError::BukanFile);
        }
        if e.size() > max {
            return Err(ArchiveError::TerlaluBesar);
        }
        let r = baca_terbatas(&mut e, max, ArchiveError::Rusak);
        return match r {
            Err(ArchiveError::Rusak) => Err(galat(sebab)),
            r => r,
        };
    }
    Err(ArchiveError::TidakDitemukan)
}

fn baca_tar(path: &Path, entry: &str, max: u64) -> Result<Vec<u8>, ArchiveError> {
    let f = buka(path).map_err(|_| ArchiveError::Rusak)?;
    let mut ar = tar::Archive::new(f);
    let it = ar.entries_with_seek().map_err(|_| ArchiveError::Rusak)?;
    cari_tar(it, entry, max, &Cell::new(Sebab::Tidak))
}

fn baca_tgz(path: &Path, entry: &str, max: u64, limit: u64) -> Result<Vec<u8>, ArchiveError> {
    let f = buka(path).map_err(|_| ArchiveError::Rusak)?;
    let sebab = Rc::new(Cell::new(Sebab::Tidak));
    let tak_batal = AtomicBool::new(false);
    let r = Terbatas { inner: flate2::read::GzDecoder::new(f), dibaca: 0, limit, cancel: &tak_batal, sebab: sebab.clone() };
    let mut ar = tar::Archive::new(r);
    let it = ar.entries().map_err(|_| ArchiveError::Rusak)?;
    cari_tar(it, entry, max, &sebab)
}

fn baca_7z(path: &Path, entry: &str, max: u64) -> Result<Vec<u8>, ArchiveError> {
    use sevenz_rust2::{Archive, BlockDecoder, Password};
    let galat = |e: &sevenz_rust2::Error| match status_7z(e) {
        ArchiveStatus::Terkunci => ArchiveError::Terkunci,
        ArchiveStatus::TerlaluBesar => ArchiveError::TerlaluBesar,
        _ => match e {
            sevenz_rust2::Error::UnsupportedCompressionMethod(_) => ArchiveError::TidakDidukung,
            _ => ArchiveError::Rusak,
        },
    };
    let mut f = buka(path).map_err(|_| ArchiveError::Rusak)?;
    let pw = Password::empty();
    let ar = Archive::read_with_memory_limit(&mut f, &pw, BATAS_MEM_7Z_KB).map_err(|e| galat(&e))?;
    let idx = ar.files.iter().position(|e| norm_path(e.name()) == entry).ok_or(ArchiveError::TidakDitemukan)?;
    let file = &ar.files[idx];
    if file.is_directory() {
        return Err(ArchiveError::BukanFile);
    }
    if !file.has_stream {
        return Ok(Vec::new());
    }
    if ar.is_file_encrypted(idx) {
        return Err(ArchiveError::Terkunci);
    }
    if file.size() > max {
        return Err(ArchiveError::TerlaluBesar);
    }
    let blok = ar.stream_map.file_block_index[idx].ok_or(ArchiveError::Rusak)?;
    // Blok solid: semua data sebelum target harus didekompresi. Batasi totalnya.
    let awal = ar.stream_map.block_first_file_index[blok];
    let sebelum: u64 = ar.files[awal..idx].iter().fold(0u64, |a, e| a.saturating_add(e.size()));
    if sebelum > BATAS_SOLID_7Z {
        return Err(ArchiveError::TerlaluBesar);
    }
    let mut hasil: Option<Result<Vec<u8>, ArchiveError>> = None;
    let target: *const sevenz_rust2::ArchiveEntry = file;
    let dec = BlockDecoder::new_with_memory_limit(1, BATAS_MEM_7Z_KB, blok, &ar, &pw, &mut f);
    dec.for_each_entries(&mut |e, r| {
        if !std::ptr::eq(e, target) {
            return Ok(true); // dekoder menguras dan memverifikasi sisanya sendiri
        }
        hasil = Some(baca_terbatas(r, max, ArchiveError::Rusak));
        Ok(false)
    })
    .map_err(|e| galat(&e))?;
    hasil.unwrap_or(Err(ArchiveError::Rusak))
}

// ---------------------------------------------------------------------------------------------
// Pencarian di dalam arsip (R-20 kelompok 3)
// ---------------------------------------------------------------------------------------------

fn catatan(status: ArchiveStatus) -> Option<&'static str> {
    match status {
        ArchiveStatus::Ok => None,
        ArchiveStatus::Terkunci => Some("Arsip terkunci (berkata sandi)"),
        ArchiveStatus::Rusak => Some("Arsip rusak"),
        ArchiveStatus::TerlaluBesar => Some("Arsip terlalu besar untuk diperiksa"),
        ArchiveStatus::TidakDidukung => Some("Format arsip belum didukung"),
    }
}

struct Calon {
    tree_idx: usize,
    id: NodeId,
    path: PathBuf,
    nama: String,
    size: u64,
}

/// Cari kata kunci di path entri semua arsip (R-20 kelompok 3, R-21). Mengembalikan `Hit` dengan
/// `group = Arsip`, `archive_hits` = jumlah entri (file maupun folder) yang path-nya, setelah
/// [`normalize`], mengandung kata kunci yang dinormalkan: hanya substring, tanpa fuzzy.
/// `relevant = false` (R-22). Urutan: `archive_hits` menurun, lalu path.
///
/// - Calon: file berjenis arsip (`FileKind::Arsip`) yang tidak terhapus, bukan tautan, dan **tidak
///   terlindungi** (R-12, makanya butuh `protect`). Format yang tidak didukung (rar, xz, ...)
///   ikut sebagai calon berstatus `TidakDidukung`.
/// - `o.archives == false` atau `o.kind == Folder` = tanpa hasil; `o.drives` membatasi per drive.
/// - Arsip berstatus bukan `Ok` hanya masuk bila **nama file arsipnya** cocok dengan kata kunci
///   (`name_score` bukan `None`), dengan `archive_note` berbahasa Indonesia. Arsip `Ok` tanpa entri
///   cocok dibuang.
/// - Arsip yang namanya cocok juga muncul di hasil `search_names`; pemanggil (UI, Tugas 19)
///   membuang duplikatnya.
/// - Berjalan paralel (rayon). `cancel` diperiksa antar arsip (dan dalam tiap arsip); bila
///   dibatalkan, hasilnya sebagian. `on_progress(selesai, total)` menghitung arsip, dibatasi tiap
///   100 ms, ditambah satu panggilan akhir. Kata kunci kosong = tanpa hasil dan tanpa panggilan.
/// - `tgz_limit`: ambang tar.gz (R-21), bawaan [`TGZ_LIMIT_BAWAAN`].
pub fn search_archives(
    trees: &[&Tree],
    kw: &str,
    o: &SearchOpts,
    protect: &ProtectCtx,
    tgz_limit: u64,
    on_progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Vec<Hit> {
    search_impl(trees, kw, o, protect, tgz_limit, MAKS_ENTRI, on_progress, cancel)
}

/// Seperti [`search_archives`] dengan batas entri yang bisa diubah (hanya untuk uji).
#[cfg(feature = "test-hooks")]
#[allow(clippy::too_many_arguments)]
pub fn search_archives_batas(
    trees: &[&Tree],
    kw: &str,
    o: &SearchOpts,
    protect: &ProtectCtx,
    tgz_limit: u64,
    maks_entri: usize,
    on_progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Vec<Hit> {
    search_impl(trees, kw, o, protect, tgz_limit, maks_entri, on_progress, cancel)
}

#[allow(clippy::too_many_arguments)]
fn search_impl(
    trees: &[&Tree],
    kw: &str,
    o: &SearchOpts,
    protect: &ProtectCtx,
    tgz_limit: u64,
    maks_entri: usize,
    on_progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Vec<Hit> {
    let kw_norm = normalize(kw.trim());
    if kw_norm.is_empty() || !o.archives || o.kind == KindFilter::Folder {
        return Vec::new();
    }
    let mut calon: Vec<Calon> = Vec::new();
    for (ti, t) in trees.iter().enumerate() {
        if let Some(drives) = &o.drives
            && !drives.iter().any(|d| mulai_dengan(&t.root_path, d))
        {
            continue;
        }
        for (i, n) in t.nodes.iter().enumerate() {
            if n.parent.is_none() || n.is_dir || n.link || file_kind_of(&n.name) != FileKind::Arsip {
                continue;
            }
            let id = NodeId(i as u32);
            if t.is_removed(id) {
                continue;
            }
            let path = t.path_of(id);
            if is_protected(&path, protect) {
                continue;
            }
            calon.push(Calon { tree_idx: ti, id, path, nama: n.name.to_string(), size: n.size });
        }
    }
    let total = calon.len() as u64;
    let selesai = AtomicU64::new(0);
    let terakhir = Mutex::new(Instant::now());
    let kw_norm = kw_norm.as_str();

    let mut hits: Vec<Hit> = calon
        .par_iter()
        .filter_map(|c| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let hit = periksa(c, kw, kw_norm, tgz_limit, maks_entri, cancel);
            if cancel.load(Ordering::Relaxed) {
                return None; // hasil sebagian dibuang
            }
            let n = selesai.fetch_add(1, Ordering::Relaxed) + 1;
            if let Ok(mut t) = terakhir.try_lock()
                && t.elapsed() >= JEDA_PROGRES
            {
                *t = Instant::now();
                on_progress(n, total);
            }
            hit
        })
        .collect();
    on_progress(selesai.load(Ordering::Relaxed), total);
    hits.sort_by(|a, b| b.archive_hits.cmp(&a.archive_hits).then_with(|| a.path.cmp(&b.path)));
    hits
}

fn periksa(c: &Calon, kw: &str, kw_norm: &str, tgz_limit: u64, maks: usize, cancel: &AtomicBool) -> Option<Hit> {
    let l = list_impl(&c.path, tgz_limit, maks, cancel);
    let hits = l.entries.iter().filter(|e| normalize(&e.path).contains(kw_norm)).count() as u32;
    if l.status == ArchiveStatus::Ok {
        if hits == 0 {
            return None;
        }
    } else if name_score(&c.nama, kw).is_none() {
        return None;
    }
    Some(Hit {
        id: c.id,
        tree_idx: c.tree_idx,
        path: c.path.clone(),
        is_dir: false,
        size: c.size,
        group: MatchGroup::Arsip,
        score: 1.0,
        archive_hits: hits,
        archive_note: catatan(l.status).map(str::to_string),
        relevant: false,
    })
}
