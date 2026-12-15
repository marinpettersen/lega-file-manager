//! Pemeriksaan isi arsip (R-20 kelompok 3, R-21) dan pembacaan satu entri arsip untuk pratinjau.
//!
//! Arsip adalah masukan tidak tepercaya, jadi ketahanan lebih penting daripada fitur:
//! - **Hanya membaca daftar, tidak pernah mengekstrak** (R-21). zip dan 7z dibaca dari
//!   direktori/header-nya; tar dilewati per header tanpa membaca isi (dengan `seek`); tar.gz
//!   harus didekompresi berurutan.
//! - **Ambang R-21** (`tgz_limit`, bawaan 2 GiB) adalah ukuran file tar.gz di disk, dicek dari
//!   metadata sebelum file dibuka. Penjaga terpisah melawan bom dekompresi membatasi byte hasil
//!   dekompresi ([`BOM_DEKOMPRESI_BAWAAN`], 16 GiB); pembatalan dicek di setiap pembacaan.
//! - Jumlah entri per arsip dibatasi [`MAKS_ENTRI`]; rekaman nama panjang GNU dan PAX dibatasi
//!   1 MiB per rekaman sebelum dibaca ke memori. Lebih dari batas = `TerlaluBesar` / `Rusak`.
//! - File yang hanya tersimpan online (OneDrive dan sejenisnya) tidak pernah dibuka karena
//!   membukanya mengunduh isinya.
//! - Tidak pernah panik dan tidak pernah `Err` dari [`list_entries`]: setiap arsip dibungkus
//!   `catch_unwind` (parser pihak ketiga bisa panik pada masukan jahat); panik = `Rusak`. Ini hanya
//!   bekerja bila profil release memakai `panic = "unwind"` (dijaga oleh test).
//! - Path entri hanya dinormalkan (`\` jadi `/`) dan dibandingkan sebagai teks. Tidak pernah
//!   dipakai untuk menyentuh sistem berkas, jadi `..` dan path mutlak aman (hanya tampil).
//!
//! Pemetaan status: kesalahan urai = `Rusak`; zip dengan entri terenkripsi atau 7z dengan
//! header/isi terenkripsi = `Terkunci` (zip yang namanya terbaca tetap menyertakan entrinya);
//! file yang tidak bisa dibuka (dipakai proses lain, akses ditolak, hilang) = `TidakBisaDibuka`;
//! ekstensi lain = `TidakDidukung`.

use std::cell::Cell;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::Serialize;

use crate::scan::{atribut, hanya_online};
use crate::search::{Hit, KindFilter, MatchGroup, SearchOpts, mulai_dengan, normalize};
use crate::tree::{NodeId, Tree};

/// Ambang bawaan R-21: ukuran file tar.gz di disk, 2 GiB.
pub const TGZ_LIMIT_BAWAAN: u64 = 2 * 1024 * 1024 * 1024;
/// Penjaga bom dekompresi tar.gz: byte hasil dekompresi paling banyak 16 GiB.
pub const BOM_DEKOMPRESI_BAWAAN: u64 = 16 * 1024 * 1024 * 1024;
/// Batas bawaan satu entri yang dibaca untuk pratinjau: 20 MiB.
pub const BACA_MAKS_BAWAAN: u64 = 20 * 1024 * 1024;
/// Entri maksimal per arsip; lebih dari ini = `TerlaluBesar`.
pub const MAKS_ENTRI: usize = 200_000;
/// Rekaman tar nama panjang GNU / PAX paling besar 1 MiB.
const BATAS_REKAMAN_TAR: u64 = 1024 * 1024;
/// Anggaran memori header 7z (KiB). Header jahat yang meminta lebih = `TerlaluBesar`.
const BATAS_MEM_7Z_KB: usize = 256 * 1024;
/// Data 7z yang harus didekompresi sebelum entri target (blok solid) paling banyak sebesar ini.
const BATAS_SOLID_7Z: u64 = TGZ_LIMIT_BAWAAN;
/// Satu path entri paling panjang 64 KiB (path Windows berhenti sekitar 32 KiB); lebih = `Rusak`.
const MAKS_PATH: usize = 64 * 1024;
/// Total byte path yang disimpan per arsip (semua format): 64 MiB; lebih = `TerlaluBesar`.
pub const MAKS_BYTE_PATH: u64 = 64 * 1024 * 1024;
const JEDA_PROGRES: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ArchiveStatus {
    Ok,
    TerlaluBesar,
    Terkunci,
    Rusak,
    TidakDidukung,
    /// Placeholder cloud (OneDrive): membukanya akan mengunduh isinya, jadi tidak dibuka.
    HanyaOnline,
    /// Tidak bisa dibuka (dipakai proses lain, akses ditolak, atau hilang): bukan rusak.
    TidakBisaDibuka,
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
    /// Terisi bila `status == Ok`, dan untuk zip/7z `Terkunci` yang namanya terbaca. Kosong untuk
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

/// Kegagalan membaca satu entri.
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
    /// Arsip hanya tersimpan online; tidak dibuka agar tidak mengunduhnya.
    HanyaOnline,
    TidakBisaDibuka,
    /// Entri jarang (sparse) GNU: data di arsip hanya potongan terkemas, bukan isi file.
    EntriJarang,
    /// Pembacaan dihentikan lewat `cancel` (`read_entry_cancel`).
    Dibatalkan,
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
            ArchiveError::HanyaOnline => "Arsip hanya tersimpan online dan tidak dibuka",
            ArchiveError::TidakBisaDibuka => "Arsip tidak bisa dibuka",
            ArchiveError::EntriJarang => "Entri jarang (sparse) di arsip tar belum bisa dibaca",
            ArchiveError::Dibatalkan => "Pembacaan entri dibatalkan",
        })
    }
}

impl std::error::Error for ArchiveError {}

fn galat_dari_status(s: ArchiveStatus) -> ArchiveError {
    match s {
        ArchiveStatus::Ok | ArchiveStatus::Rusak => ArchiveError::Rusak,
        ArchiveStatus::TerlaluBesar => ArchiveError::TerlaluBesar,
        ArchiveStatus::Terkunci => ArchiveError::Terkunci,
        ArchiveStatus::TidakDidukung => ArchiveError::TidakDidukung,
        ArchiveStatus::HanyaOnline => ArchiveError::HanyaOnline,
        ArchiveStatus::TidakBisaDibuka => ArchiveError::TidakBisaDibuka,
    }
}

/// Batas per arsip yang bisa diturunkan lewat `test-hooks`.
#[derive(Clone, Copy)]
struct Batas {
    entri: usize,
    bom: u64,
    byte_path: u64,
}

const BATAS_BAWAAN: Batas = Batas { entri: MAKS_ENTRI, bom: BOM_DEKOMPRESI_BAWAAN, byte_path: MAKS_BYTE_PATH };

/// Pembukuan memori path yang disimpan: tiap path <= 64 KiB, jumlah semuanya <= `maks`.
struct Anggaran {
    total: u64,
    maks: u64,
}

impl Anggaran {
    fn tambah(&mut self, path: &str) -> Result<(), ArchiveStatus> {
        if path.len() > MAKS_PATH {
            return Err(ArchiveStatus::Rusak);
        }
        self.total = self.total.saturating_add(path.len() as u64);
        if self.total > self.maks { Err(ArchiveStatus::TerlaluBesar) } else { Ok(()) }
    }
}

fn norm_path(p: &str) -> String {
    p.replace('\\', "/")
}

/// Keputusan sebelum file dibuka, murni dari atribut dan ukuran: hanya-online tidak dibuka, dan
/// tar.gz di atas `tgz_limit` (ukuran file di disk, R-21) tidak diperiksa.
fn periksa_awal(attrs: u32, ukuran: u64, kind: ArchiveKind, tgz_limit: u64) -> Result<(), ArchiveStatus> {
    if hanya_online(attrs) {
        Err(ArchiveStatus::HanyaOnline)
    } else if kind == ArchiveKind::Tgz && ukuran > tgz_limit {
        Err(ArchiveStatus::TerlaluBesar)
    } else {
        Ok(())
    }
}

/// Baca metadata (tidak mengunduh placeholder) lalu `periksa_awal`.
fn prakiraan(path: &Path, kind: ArchiveKind, tgz_limit: u64) -> Result<(), ArchiveStatus> {
    let md = fs::metadata(path).map_err(|_| ArchiveStatus::TidakBisaDibuka)?;
    if !md.is_file() {
        return Err(ArchiveStatus::TidakBisaDibuka);
    }
    periksa_awal(atribut(&md), md.len(), kind, tgz_limit)
}

/// Pengait uji: nama berisi penanda ini memicu panik di dalam penguraian.
#[cfg(feature = "test-hooks")]
fn picu_panik(path: &Path) {
    if path.file_name().is_some_and(|n| n.to_string_lossy().contains("__panik__")) {
        panic!("panik uji");
    }
}

#[cfg(not(feature = "test-hooks"))]
fn picu_panik(_: &Path) {}

// ---------------------------------------------------------------------------------------------
// Daftar entri
// ---------------------------------------------------------------------------------------------

/// Daftar isi arsip tanpa mengekstrak (R-21). Tidak pernah panik dan tidak pernah gagal: masalah
/// dilaporkan lewat `status`. `tgz_limit` = ambang ukuran file tar.gz di disk (bawaan
/// [`TGZ_LIMIT_BAWAAN`]). `cancel` diperiksa setiap entri dan setiap pembacaan tar.gz; bila
/// dibatalkan, hasil **sebagian** dengan status `Ok` dikembalikan, jadi pemanggil harus memeriksa
/// `cancel` dan membuangnya.
pub fn list_entries(path: &Path, tgz_limit: u64, cancel: &AtomicBool) -> Listing {
    list_impl(path, tgz_limit, BATAS_BAWAAN, cancel)
}

/// Seperti [`list_entries`] dengan batas entri, bom dekompresi, dan total byte path yang bisa diubah (uji).
#[cfg(feature = "test-hooks")]
pub fn list_entries_batas(path: &Path, tgz_limit: u64, maks_entri: usize, bom: u64, byte_path: u64, cancel: &AtomicBool) -> Listing {
    list_impl(path, tgz_limit, Batas { entri: maks_entri, bom, byte_path }, cancel)
}

fn list_impl(path: &Path, tgz_limit: u64, b: Batas, cancel: &AtomicBool) -> Listing {
    let nama = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(kind) = archive_kind(&nama) else {
        return Listing::kosong(ArchiveStatus::TidakDidukung);
    };
    if let Err(s) = prakiraan(path, kind, tgz_limit) {
        return Listing::kosong(s);
    }
    let r = catch_unwind(AssertUnwindSafe(|| {
        picu_panik(path);
        match kind {
            ArchiveKind::Zip => list_zip(path, b, cancel),
            ArchiveKind::Tar => list_tar(path, b, cancel),
            ArchiveKind::Tgz => list_tgz(path, b, cancel),
            ArchiveKind::SevenZ => list_7z(path, b, cancel),
        }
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

fn list_zip(path: &Path, b: Batas, cancel: &AtomicBool) -> Listing {
    let Ok(f) = buka(path) else { return Listing::kosong(ArchiveStatus::TidakBisaDibuka) };
    let z = match zip::ZipArchive::new(f) {
        Ok(z) => z,
        Err(zip::result::ZipError::InvalidPassword) => return Listing::kosong(ArchiveStatus::Terkunci),
        Err(_) => return Listing::kosong(ArchiveStatus::Rusak),
    };
    if z.len() > b.entri {
        return Listing::kosong(ArchiveStatus::TerlaluBesar);
    }
    let mut ang = Anggaran { total: 0, maks: b.byte_path };
    let mut entries = Vec::with_capacity(z.len());
    let mut terkunci = false;
    for i in 0..z.len() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(e) = z.by_index_data(i) else { return Listing::kosong(ArchiveStatus::Rusak) };
        terkunci |= e.encrypted();
        let nama = nama_zip(&e);
        if let Err(s) = ang.tambah(&nama) {
            return Listing::kosong(s);
        }
        entries.push(Entry { path: nama, size: e.size(), is_dir: e.is_dir() });
    }
    Listing::dari(if terkunci { ArchiveStatus::Terkunci } else { ArchiveStatus::Ok }, entries)
}

// --- tar --------------------------------------------------------------------------------------
//
// Header tar dibaca sendiri (hanya `tar::Header` dipakai untuk mengurai satu blok), supaya rekaman
// nama panjang GNU dan PAX bisa dibatasi sebelum masuk memori. Perpustakaan `tar` membaca rekaman
// itu utuh tanpa batas, dan arsip kecil tapi berpenyakit bisa meminta gigabyte.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sebab {
    Tidak,
    Besar,
    Batal,
}

/// Pembungkus pembaca tar.gz: menghitung byte hasil dekompresi, berhenti bila melewati `limit`
/// (bom) atau dibatalkan. Alasannya dititipkan di `sebab` karena `io::Error` terlalu miskin.
struct Terbatas<'a, R> {
    inner: R,
    dibaca: u64,
    limit: u64,
    cancel: &'a AtomicBool,
    sebab: Rc<Cell<Sebab>>,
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

/// Sumber tar yang bisa melewati `n` byte (tar polos: `seek`; tar.gz: baca dan buang).
trait Sumber: Read {
    fn lewati(&mut self, n: u64) -> io::Result<()>;
}

struct Polos {
    r: BufReader<File>,
    len: u64,
    pos: u64,
}

impl Read for Polos {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.r.read(buf)?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Sumber for Polos {
    fn lewati(&mut self, n: u64) -> io::Result<()> {
        // `seek` tidak gagal di luar ujung file: entri yang isinya melewati ujung = terpotong.
        if self.pos.checked_add(n).is_none_or(|p| p > self.len) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.r.seek_relative(n as i64)?;
        self.pos += n;
        Ok(())
    }
}

impl<R: Read> Sumber for Terbatas<'_, R> {
    fn lewati(&mut self, n: u64) -> io::Result<()> {
        let c = io::copy(&mut Read::by_ref(self).take(n), &mut io::sink())?;
        if c < n { Err(io::ErrorKind::UnexpectedEof.into()) } else { Ok(()) }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Gagal {
    Besar,
    Rusak,
    Batal,
}

#[derive(Debug)]
struct MetaTar {
    path: String,
    /// Ukuran file sebenarnya (untuk entri jarang: ukuran asli).
    size: u64,
    /// Byte data di arsip (untuk entri jarang: data terkemas).
    data: u64,
    dir: bool,
    /// Entri jarang GNU (typeflag `S`): data di arsip hanya potongan terkemas.
    jarang: bool,
}

enum Aksi {
    /// Lewati data entri ini dan lanjut.
    Lewati,
    /// Berhenti (pemanggil sudah membaca yang dibutuhkan).
    Selesai,
}

fn gagal_io(sebab: &Cell<Sebab>) -> Gagal {
    match sebab.get() {
        Sebab::Besar => Gagal::Besar,
        Sebab::Batal => Gagal::Batal,
        Sebab::Tidak => Gagal::Rusak,
    }
}

/// Baca satu blok 512 byte; `None` bila file berakhir tepat di batas blok.
fn baca_blok<R: Read>(r: &mut R) -> io::Result<Option<[u8; 512]>> {
    let mut b = [0u8; 512];
    let mut n = 0;
    while n < 512 {
        let k = r.read(&mut b[n..])?;
        if k == 0 {
            return if n == 0 { Ok(None) } else { Err(io::ErrorKind::UnexpectedEof.into()) };
        }
        n += k;
    }
    Ok(Some(b))
}

/// Angka oktal tar (spasi/NUL di ujung dibuang); bila bit tertinggi menyala, biner besar-di-depan.
fn oktal(b: &[u8]) -> Option<u64> {
    if b.first().is_some_and(|&x| x & 0x80 != 0) {
        let mut v = u64::from(b[0] & 0x7f);
        for &x in &b[1..] {
            v = v.checked_mul(256)?.checked_add(u64::from(x))?;
        }
        return Some(v);
    }
    let t: Vec<u8> = b.iter().copied().skip_while(|&x| x == b' ').take_while(|&x| x != 0 && x != b' ').collect();
    if t.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(std::str::from_utf8(&t).ok()?, 8).ok()
}

/// Rekaman nama panjang / PAX: ukuran dibatasi 1 MiB sebelum dibaca, lalu padding dilewati.
fn baca_rekaman<R: Sumber>(r: &mut R, size: u64, sebab: &Cell<Sebab>) -> Result<Vec<u8>, Gagal> {
    if size > BATAS_REKAMAN_TAR {
        return Err(Gagal::Rusak);
    }
    let mut v = Vec::with_capacity(size as usize);
    Read::by_ref(r).take(size).read_to_end(&mut v).map_err(|_| gagal_io(sebab))?;
    if v.len() as u64 != size {
        return Err(Gagal::Rusak);
    }
    r.lewati(size.next_multiple_of(512) - size).map_err(|_| gagal_io(sebab))?;
    Ok(v)
}

/// Urai rekaman PAX "LEN kunci=nilai\n": hanya `path` dan `size` yang dipakai.
fn urai_pax(b: &[u8]) -> Result<(Option<String>, Option<u64>), Gagal> {
    let (mut path, mut size) = (None, None);
    let mut i = 0;
    while i < b.len() {
        let sp = b[i..].iter().position(|&c| c == b' ').ok_or(Gagal::Rusak)?;
        let len: usize = std::str::from_utf8(&b[i..i + sp]).ok().and_then(|s| s.parse().ok()).ok_or(Gagal::Rusak)?;
        if len < sp + 3 || i.checked_add(len).is_none_or(|e| e > b.len()) || b[i + len - 1] != b'\n' {
            return Err(Gagal::Rusak);
        }
        let rek = &b[i + sp + 1..i + len - 1];
        if let Some(eq) = rek.iter().position(|&c| c == b'=') {
            match &rek[..eq] {
                b"path" => path = Some(String::from_utf8_lossy(&rek[eq + 1..]).into_owned()),
                b"size" => size = std::str::from_utf8(&rek[eq + 1..]).ok().and_then(|s| s.parse().ok()),
                _ => {}
            }
        }
        i += len;
    }
    Ok((path, size))
}

/// Telusuri header tar. `tiap` dipanggil untuk setiap entri nyata (rekaman nama panjang/PAX sudah
/// diterapkan); ia boleh membaca datanya sendiri dan mengembalikan `Selesai`, atau `Lewati`.
fn jelajah<R: Sumber>(
    r: &mut R,
    cancel: &AtomicBool,
    sebab: &Cell<Sebab>,
    mut tiap: impl FnMut(&MetaTar, &mut R) -> Result<Aksi, Gagal>,
) -> Result<(), Gagal> {
    let (mut nama_tunda, mut size_tunda): (Option<String>, Option<u64>) = (None, None);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Gagal::Batal);
        }
        let blok = match baca_blok(r) {
            Ok(Some(b)) => b,
            Ok(None) => return Ok(()),
            Err(_) => return Err(gagal_io(sebab)),
        };
        if blok.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let h = tar::Header::from_byte_slice(&blok);
        // Checksum: jumlah byte dengan kolom checksum dianggap spasi. Tar lama menulisnya dengan byte
        // bertanda (nama non-ASCII), jadi kedua bentuk diterima.
        let (mut tak_bertanda, mut bertanda) = (0i64, 0i64);
        for (i, &b) in blok.iter().enumerate() {
            let b = if (148..156).contains(&i) { b' ' } else { b };
            tak_bertanda += i64::from(b);
            bertanda += i64::from(b as i8);
        }
        let tertulis = i64::from(h.cksum().map_err(|_| Gagal::Rusak)?);
        if tertulis != tak_bertanda && tertulis != bertanda {
            return Err(Gagal::Rusak);
        }
        let size = h.entry_size().map_err(|_| Gagal::Rusak)?;
        let t = h.entry_type();
        if t.is_gnu_longname() {
            let v = baca_rekaman(r, size, sebab)?;
            let akhir = v.iter().position(|&c| c == 0).unwrap_or(v.len());
            nama_tunda = Some(String::from_utf8_lossy(&v[..akhir]).into_owned());
        } else if t.is_gnu_longlink() || t.is_pax_global_extensions() {
            baca_rekaman(r, size, sebab)?;
        } else if t.is_pax_local_extensions() {
            let (p, s) = urai_pax(&baca_rekaman(r, size, sebab)?)?;
            nama_tunda = p.or(nama_tunda);
            size_tunda = s.or(size_tunda);
        } else {
            let path = nama_tunda.take().unwrap_or_else(|| String::from_utf8_lossy(&h.path_bytes()).into_owned());
            let data = size_tunda.take().unwrap_or(size);
            let path = norm_path(&path);
            if path.len() > MAKS_PATH {
                return Err(Gagal::Rusak);
            }
            let jarang = t.is_gnu_sparse();
            let mut asli = data;
            if jarang {
                // Ukuran asli di offset 483 (12 byte). Blok perluasan (512 byte, penanda lanjut di
                // byte 504) berada di antara header dan data.
                asli = oktal(&blok[483..495]).ok_or(Gagal::Rusak)?;
                let mut lanjut = blok[482] != 0;
                while lanjut {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(Gagal::Batal);
                    }
                    match baca_blok(r) {
                        Ok(Some(e)) => lanjut = e[504] != 0,
                        Ok(None) => return Err(Gagal::Rusak),
                        Err(_) => return Err(gagal_io(sebab)),
                    }
                }
            }
            let meta = MetaTar { dir: t.is_dir() || path.ends_with('/'), path, size: asli, data, jarang };
            match tiap(&meta, r)? {
                Aksi::Selesai => return Ok(()),
                Aksi::Lewati => {
                    r.lewati(meta.data).map_err(|_| gagal_io(sebab))?;
                    let pad = meta.data.checked_next_multiple_of(512).ok_or(Gagal::Rusak)? - meta.data;
                    match r.lewati(pad) {
                        Ok(()) => {}
                        // Padding terakhir hilang: datanya lengkap, jadi arsip dianggap berakhir di sini.
                        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && sebab.get() == Sebab::Tidak => return Ok(()),
                        Err(_) => return Err(gagal_io(sebab)),
                    }
                }
            }
        }
    }
}

fn daftar_tar<R: Sumber>(r: &mut R, b: Batas, cancel: &AtomicBool, sebab: &Cell<Sebab>) -> Listing {
    let mut out: Vec<Entry> = Vec::new();
    let mut ang = Anggaran { total: 0, maks: b.byte_path };
    let hasil = jelajah(r, cancel, sebab, |m, _| {
        if out.len() >= b.entri {
            return Err(Gagal::Besar);
        }
        ang.tambah(&m.path).map_err(|s| if s == ArchiveStatus::TerlaluBesar { Gagal::Besar } else { Gagal::Rusak })?;
        out.push(Entry { path: m.path.clone(), size: m.size, is_dir: m.dir });
        Ok(Aksi::Lewati)
    });
    match hasil {
        Ok(()) | Err(Gagal::Batal) => Listing::dari(ArchiveStatus::Ok, out),
        Err(Gagal::Besar) => Listing::kosong(ArchiveStatus::TerlaluBesar),
        Err(Gagal::Rusak) => Listing::kosong(ArchiveStatus::Rusak),
    }
}

fn buka_polos(path: &Path) -> Result<Polos, ()> {
    let f = File::open(path).map_err(|_| ())?;
    let len = f.metadata().map_err(|_| ())?.len();
    Ok(Polos { r: BufReader::new(f), len, pos: 0 })
}

fn list_tar(path: &Path, b: Batas, cancel: &AtomicBool) -> Listing {
    let Ok(mut p) = buka_polos(path) else { return Listing::kosong(ArchiveStatus::TidakBisaDibuka) };
    daftar_tar(&mut p, b, cancel, &Cell::new(Sebab::Tidak))
}

type Tgz<'a> = Terbatas<'a, flate2::read::GzDecoder<BufReader<File>>>;

fn buka_tgz<'a>(path: &Path, bom: u64, cancel: &'a AtomicBool, sebab: &Rc<Cell<Sebab>>) -> Result<Tgz<'a>, ()> {
    let f = buka(path)?;
    Ok(Terbatas { inner: flate2::read::GzDecoder::new(f), dibaca: 0, limit: bom, cancel, sebab: sebab.clone() })
}

fn list_tgz(path: &Path, b: Batas, cancel: &AtomicBool) -> Listing {
    let sebab = Rc::new(Cell::new(Sebab::Tidak));
    let Ok(mut r) = buka_tgz(path, b.bom, cancel, &sebab) else {
        return Listing::kosong(ArchiveStatus::TidakBisaDibuka);
    };
    daftar_tar(&mut r, b, cancel, &sebab)
}

// --- 7z ---------------------------------------------------------------------------------------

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

/// API sevenz-rust2 tidak punya titik batal: pembacaan header dan dekode blok tidak bisa dihentikan di
/// tengah. `cancel` hanya dicek sebelum membuka, sesudah header terbaca, dan per entri.
fn list_7z(path: &Path, b: Batas, cancel: &AtomicBool) -> Listing {
    if cancel.load(Ordering::Relaxed) {
        return Listing::dari(ArchiveStatus::Ok, Vec::new());
    }
    let Ok(mut f) = buka(path) else { return Listing::kosong(ArchiveStatus::TidakBisaDibuka) };
    let ar = match sevenz_rust2::Archive::read_with_memory_limit(&mut f, &sevenz_rust2::Password::empty(), BATAS_MEM_7Z_KB) {
        Ok(a) => a,
        Err(e) => return Listing::kosong(status_7z(&e)),
    };
    if ar.files.len() > b.entri {
        return Listing::kosong(ArchiveStatus::TerlaluBesar);
    }
    let mut ang = Anggaran { total: 0, maks: b.byte_path };
    let mut entries: Vec<Entry> = Vec::with_capacity(ar.files.len());
    for e in &ar.files {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let nama = norm_path(e.name());
        if let Err(s) = ang.tambah(&nama) {
            return Listing::kosong(s);
        }
        entries.push(Entry { path: nama, size: e.size(), is_dir: e.is_directory() });
    }
    let terkunci = (0..ar.files.len()).any(|i| ar.is_file_encrypted(i));
    Listing::dari(if terkunci { ArchiveStatus::Terkunci } else { ArchiveStatus::Ok }, entries)
}

// ---------------------------------------------------------------------------------------------
// Baca satu entri
// ---------------------------------------------------------------------------------------------

/// Baca isi satu entri, paling banyak `max` byte (bawaan [`BACA_MAKS_BAWAAN`]). Ukuran tertulis
/// maupun nyata yang melebihi `max` = `TerlaluBesar`: isi dialirkan lewat `take(max + 1)` dan
/// tidak pernah mempercayai ukuran tertulis saja. `entry` adalah `Entry::path` dari [`list_entries`].
/// Path entri hanya dibandingkan sebagai teks, tidak pernah dipakai untuk membuka file di disk.
/// Arsip hanya-online tidak dibuka (`HanyaOnline`). Untuk tar.gz berlaku [`TGZ_LIMIT_BAWAAN`];
/// lihat [`read_entry_limit`].
pub fn read_entry(path: &Path, entry: &str, max: u64) -> Result<Vec<u8>, ArchiveError> {
    read_entry_limit(path, entry, max, TGZ_LIMIT_BAWAAN)
}

/// Seperti [`read_entry`] dengan `tgz_limit` sendiri (ukuran file tar.gz di disk). Untuk 7z solid,
/// data yang harus didekompresi sebelum entri target dibatasi 2 GiB.
pub fn read_entry_limit(path: &Path, entry: &str, max: u64, tgz_limit: u64) -> Result<Vec<u8>, ArchiveError> {
    baca_impl(path, entry, max, tgz_limit, BOM_DEKOMPRESI_BAWAAN, &TAK_PERNAH_BATAL)
}

/// Seperti [`read_entry_limit`] dengan `cancel`: dicek tiap entri yang dilewati dan tiap blok yang
/// dibaca, dan bila menyala hasilnya `Dibatalkan`. Dipakai pratinjau agar pembacaan yang melewati
/// anggaran waktu berhenti sendiri. Batasan: untuk 7z solid, dekompresi blok di dalam pustaka hanya
/// berhenti di batas entri.
/// Akibatnya pembaca 7z yang terlambat bisa menahan arsip tetap terbuka beberapa saat dan memblokir
/// pemindahan atau penghapusannya (dilewati dan dilaporkan, R-27).
pub fn read_entry_cancel(path: &Path, entry: &str, max: u64, tgz_limit: u64, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    baca_impl(path, entry, max, tgz_limit, BOM_DEKOMPRESI_BAWAAN, cancel)
}

static TAK_PERNAH_BATAL: AtomicBool = AtomicBool::new(false);

/// Pembungkus pembaca yang berhenti (galat, bukan `Interrupted` yang diulang `read_exact`) saat `cancel` menyala.
struct ReadBatal<'a> {
    r: &'a mut dyn Read,
    cancel: &'a AtomicBool,
}

impl Read for ReadBatal<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("dibatalkan"));
        }
        self.r.read(buf)
    }
}

fn cek_batal(cancel: &AtomicBool) -> Result<(), ArchiveError> {
    if cancel.load(Ordering::Relaxed) { Err(ArchiveError::Dibatalkan) } else { Ok(()) }
}

/// Seperti [`read_entry_limit`] dengan batas bom dekompresi yang bisa diubah (uji).
#[cfg(feature = "test-hooks")]
pub fn read_entry_batas(path: &Path, entry: &str, max: u64, tgz_limit: u64, bom: u64) -> Result<Vec<u8>, ArchiveError> {
    baca_impl(path, entry, max, tgz_limit, bom, &TAK_PERNAH_BATAL)
}

fn baca_impl(path: &Path, entry: &str, max: u64, tgz_limit: u64, bom: u64, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    let nama = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = archive_kind(&nama).ok_or(ArchiveError::TidakDidukung)?;
    prakiraan(path, kind, tgz_limit).map_err(galat_dari_status)?;
    cek_batal(cancel)?;
    let entry = norm_path(entry);
    let hasil = catch_unwind(AssertUnwindSafe(|| {
        picu_panik(path);
        match kind {
            ArchiveKind::Zip => baca_zip(path, &entry, max, cancel),
            ArchiveKind::Tar => baca_tar(path, &entry, max, cancel),
            ArchiveKind::Tgz => baca_tgz(path, &entry, max, bom, cancel),
            ArchiveKind::SevenZ => baca_7z(path, &entry, max, cancel),
        }
    }))
    .unwrap_or(Err(ArchiveError::Rusak));
    // Galat baca akibat pembatalan muncul sebagai Rusak/TidakDitemukan: nyatakan sebagai Dibatalkan.
    match hasil {
        Err(_) if cancel.load(Ordering::Relaxed) => Err(ArchiveError::Dibatalkan),
        h => h,
    }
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

fn baca_zip(path: &Path, entry: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    let f = buka(path).map_err(|_| ArchiveError::TidakBisaDibuka)?;
    let mut z = zip::ZipArchive::new(f).map_err(|_| ArchiveError::Rusak)?;
    let idx = (0..z.len())
        .find(|&i| !cancel.load(Ordering::Relaxed) && z.by_index_data(i).is_ok_and(|e| nama_zip(&e) == entry))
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
    baca_terbatas(&mut ReadBatal { r: &mut zf, cancel }, max, ArchiveError::Rusak)
}

fn cari_tar<R: Sumber>(r: &mut R, entry: &str, max: u64, sebab: &Cell<Sebab>, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    let mut hasil: Option<Result<Vec<u8>, ArchiveError>> = None;
    let j = jelajah(r, cancel, sebab, |m, r| {
        if m.path != entry {
            return Ok(Aksi::Lewati);
        }
        hasil = Some(if m.dir {
            Err(ArchiveError::BukanFile)
        } else if m.jarang {
            Err(ArchiveError::EntriJarang)
        } else if m.size > max {
            Err(ArchiveError::TerlaluBesar)
        } else {
            // Isi entri tar persis `m.size` byte; sisanya adalah header entri berikutnya.
            baca_terbatas(&mut Read::by_ref(r).take(m.data), max, ArchiveError::Rusak)
                .and_then(|v| if v.len() as u64 == m.data { Ok(v) } else { Err(ArchiveError::Rusak) })
        });
        Ok(Aksi::Selesai)
    });
    let besar = sebab.get() == Sebab::Besar;
    match (hasil, j) {
        (Some(Err(ArchiveError::Rusak)), _) => Err(if besar { ArchiveError::TerlaluBesar } else { ArchiveError::Rusak }),
        (Some(h), _) => h,
        (None, Err(Gagal::Besar)) => Err(ArchiveError::TerlaluBesar),
        (None, Err(Gagal::Rusak)) => Err(ArchiveError::Rusak),
        (None, Err(Gagal::Batal)) => Err(ArchiveError::Dibatalkan),
        (None, Ok(())) => Err(ArchiveError::TidakDitemukan),
    }
}

fn baca_tar(path: &Path, entry: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    let mut p = buka_polos(path).map_err(|_| ArchiveError::TidakBisaDibuka)?;
    cari_tar(&mut p, entry, max, &Cell::new(Sebab::Tidak), cancel)
}

fn baca_tgz(path: &Path, entry: &str, max: u64, bom: u64, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    let sebab = Rc::new(Cell::new(Sebab::Tidak));
    let mut r = buka_tgz(path, bom, cancel, &sebab).map_err(|_| ArchiveError::TidakBisaDibuka)?;
    cari_tar(&mut r, entry, max, &sebab, cancel)
}

fn baca_7z(path: &Path, entry: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>, ArchiveError> {
    use sevenz_rust2::{Archive, BlockDecoder, Password};
    let galat = |e: &sevenz_rust2::Error| match status_7z(e) {
        ArchiveStatus::Terkunci => ArchiveError::Terkunci,
        ArchiveStatus::TerlaluBesar => ArchiveError::TerlaluBesar,
        _ => match e {
            sevenz_rust2::Error::UnsupportedCompressionMethod(_) => ArchiveError::TidakDidukung,
            _ => ArchiveError::Rusak,
        },
    };
    let mut f = buka(path).map_err(|_| ArchiveError::TidakBisaDibuka)?;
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
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("dibatalkan").into());
        }
        if !std::ptr::eq(e, target) {
            return Ok(true); // dekoder menguras dan memverifikasi sisanya sendiri
        }
        hasil = Some(baca_terbatas(&mut ReadBatal { r, cancel }, max, ArchiveError::Rusak));
        Ok(false)
    })
    .map_err(|e| galat(&e))?;
    hasil.unwrap_or(Err(ArchiveError::Rusak))
}

// ---------------------------------------------------------------------------------------------
// Pencarian di dalam arsip (R-20 kelompok 3)
// ---------------------------------------------------------------------------------------------

/// Keterangan R-21 (teks persis dari SPEC) dan keterangan tambahan untuk status lain.
fn catatan(status: ArchiveStatus) -> Option<&'static str> {
    match status {
        ArchiveStatus::Ok => None,
        ArchiveStatus::Terkunci => Some("Terkunci"),
        ArchiveStatus::Rusak => Some("Rusak"),
        ArchiveStatus::TerlaluBesar => Some("Tidak diperiksa: terlalu besar"),
        ArchiveStatus::HanyaOnline => Some("Tidak diperiksa: hanya tersimpan online"),
        ArchiveStatus::TidakBisaDibuka => Some("Tidak bisa dibuka"),
        ArchiveStatus::TidakDidukung => Some("Tidak diperiksa: format belum didukung"),
    }
}

struct Calon {
    tree_idx: usize,
    id: NodeId,
    path: PathBuf,
    size: u64,
}

/// Cari kata kunci di path entri semua arsip (R-20 kelompok 3, R-21). Mengembalikan `Hit` dengan
/// `group = Arsip` dan `relevant = false` (R-22).
///
/// - Calon: file zip, tar, tar.gz/tgz, dan 7z (menurut ekstensi) yang tidak terhapus dan bukan
///   tautan. Format lain tidak ikut (kelompok 1 sudah menampilkannya lewat nama). Arsip terlindungi
///   (R-12) ikut dicocokkan seperti di `search_names`: R-12 hanya membuatnya tak bisa dipilih untuk
///   dipindah atau dihapus, dan backend yang menolaknya.
/// - `archive_hits` = jumlah **file** dalam arsip yang path-nya, setelah [`normalize`], mengandung
///   kata kunci yang dinormalkan (substring, tanpa fuzzy). Folder baru dihitung bila tidak ada
///   file yang cocok, jadi hasilnya tidak bergantung pada ada-tidaknya rekaman folder.
/// - Arsip `Ok` tanpa entri cocok dibuang. Arsip yang tidak diperiksa (terlalu besar, terkunci,
///   rusak, hanya online, tidak bisa dibuka) **selalu** tampil dengan `archive_note`; bila entrinya
///   terbaca (zip terkunci) jumlah cocoknya tetap dihitung.
/// - Urutan: arsip `Ok` dulu (`archive_hits` menurun, lalu path), lalu yang tidak diperiksa
///   (`archive_hits` menurun, lalu path).
/// - Arsip yang namanya cocok juga muncul di hasil `search_names`; UI (Tugas 19) membuang duplikat.
/// - `o.archives == false` atau `o.kind == Folder` = tanpa hasil; `o.drives` membatasi per drive.
/// - Berjalan paralel (rayon). `cancel` diperiksa antar arsip dan di dalam tiap arsip; bila
///   dibatalkan, hasilnya sebagian. `on_progress(selesai, total)` menghitung arsip, dibatasi tiap
///   100 ms, ditambah satu panggilan akhir. Kata kunci kosong = tanpa hasil dan tanpa panggilan.
/// - Memori path dibatasi: satu path > 64 KiB = `Rusak`, total path per arsip > 64 MiB = `TerlaluBesar` (semua format).
/// - `tgz_limit`: ambang R-21, ukuran file tar.gz di disk (bawaan [`TGZ_LIMIT_BAWAAN`]).
pub fn search_archives(
    trees: &[&Tree],
    kw: &str,
    o: &SearchOpts,
    tgz_limit: u64,
    on_progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Vec<Hit> {
    search_impl(trees, kw, o, tgz_limit, BATAS_BAWAAN, on_progress, cancel)
}

/// Seperti [`search_archives`] dengan batas entri dan bom dekompresi yang bisa diubah (uji).
#[cfg(feature = "test-hooks")]
#[allow(clippy::too_many_arguments)]
pub fn search_archives_batas(
    trees: &[&Tree],
    kw: &str,
    o: &SearchOpts,
    tgz_limit: u64,
    maks_entri: usize,
    bom: u64,
    byte_path: u64,
    on_progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Vec<Hit> {
    search_impl(trees, kw, o, tgz_limit, Batas { entri: maks_entri, bom, byte_path }, on_progress, cancel)
}

#[allow(clippy::too_many_arguments)]
fn search_impl(
    trees: &[&Tree],
    kw: &str,
    o: &SearchOpts,
    tgz_limit: u64,
    batas: Batas,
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
            if n.parent.is_none() || n.is_dir || n.link || archive_kind(&n.name).is_none() {
                continue;
            }
            let id = NodeId(i as u32);
            if t.is_removed(id) {
                continue;
            }
            calon.push(Calon { tree_idx: ti, id, path: t.path_of(id), size: n.size });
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
            let hit = periksa(c, kw_norm, tgz_limit, batas, cancel);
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
    hits.sort_by(|a, b| {
        a.archive_note
            .is_some()
            .cmp(&b.archive_note.is_some())
            .then_with(|| b.archive_hits.cmp(&a.archive_hits))
            .then_with(|| a.path.cmp(&b.path))
    });
    hits
}

fn periksa(c: &Calon, kw_norm: &str, tgz_limit: u64, batas: Batas, cancel: &AtomicBool) -> Option<Hit> {
    let l = list_impl(&c.path, tgz_limit, batas, cancel);
    let (mut file, mut folder) = (0u32, 0u32);
    for e in &l.entries {
        if normalize(&e.path).contains(kw_norm) {
            if e.is_dir {
                folder += 1;
            } else {
                file += 1;
            }
        }
    }
    let hits = if file > 0 { file } else { folder };
    if l.status == ArchiveStatus::Ok && hits == 0 {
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

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn periksa_awal_hanya_online_dan_ambang_file() {
        const OFFLINE: u32 = 0x1000;
        const RECALL_DATA: u32 = 0x0040_0000;
        const RECALL_OPEN: u32 = 0x0004_0000;
        for a in [OFFLINE, RECALL_DATA, RECALL_OPEN] {
            assert_eq!(periksa_awal(a, 1, ArchiveKind::Zip, 10), Err(ArchiveStatus::HanyaOnline));
        }
        assert_eq!(periksa_awal(0x20, 1, ArchiveKind::Zip, 10), Ok(()));
        assert_eq!(periksa_awal(0, 11, ArchiveKind::Tgz, 10), Err(ArchiveStatus::TerlaluBesar));
        assert_eq!(periksa_awal(0, 10, ArchiveKind::Tgz, 10), Ok(()));
        assert_eq!(periksa_awal(0, 11, ArchiveKind::Zip, 10), Ok(()));
    }

    /// Sumber tar tak berujung: satu header berukuran 1 TiB lalu nol selamanya. `cancel` dinyalakan
    /// setelah beberapa pembacaan; penelusuran harus berhenti di tengah entri, bukan setelah selesai.
    struct Tak<'a> {
        header: Vec<u8>,
        pos: usize,
        panggilan: u32,
        total: u64,
        cancel: &'a AtomicBool,
    }

    impl Read for Tak<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            assert!(self.total < 16 * 1024 * 1024, "penelusur tidak berhenti setelah dibatalkan");
            self.panggilan += 1;
            if self.panggilan == 5 {
                self.cancel.store(true, Ordering::Relaxed);
            }
            let n = buf.len().min(4096);
            for (i, b) in buf[..n].iter_mut().enumerate() {
                *b = self.header.get(self.pos + i).copied().unwrap_or(0);
            }
            self.pos += n;
            self.total += n as u64;
            Ok(n)
        }
    }

    #[test]
    fn pembatalan_di_tengah_entri_raksasa() {
        let mut h = tar::Header::new_gnu();
        h.set_path("raksasa.bin").unwrap();
        h.set_size(1 << 40);
        h.set_cksum();
        let cancel = AtomicBool::new(false);
        let sebab = Rc::new(Cell::new(Sebab::Tidak));
        let tak = Tak { header: h.as_bytes().to_vec(), pos: 0, panggilan: 0, total: 0, cancel: &cancel };
        let mut r = Terbatas { inner: tak, dibaca: 0, limit: u64::MAX, cancel: &cancel, sebab: sebab.clone() };
        let l = daftar_tar(&mut r, BATAS_BAWAAN, &cancel, &sebab);
        assert_eq!(l.status, ArchiveStatus::Ok);
        assert_eq!(l.entries.len(), 1, "entri terdaftar sebelum datanya dilewati");
        assert!(r.inner.total < 64 * 1024, "membaca {} byte setelah dibatalkan", r.inner.total);
        assert_eq!(sebab.get(), Sebab::Batal);
    }

    #[test]
    fn read_batal_berhenti_saat_cancel_menyala() {
        let cancel = AtomicBool::new(false);
        let mut sumber = io::Cursor::new(vec![7u8; 1024]);
        let mut r = ReadBatal { r: &mut sumber, cancel: &cancel };
        let mut b = [0u8; 16];
        assert_eq!(r.read(&mut b).unwrap(), 16);
        cancel.store(true, Ordering::Relaxed);
        assert!(r.read(&mut b).is_err());
        // `read_exact` tidak boleh mengulang tanpa akhir: galatnya bukan Interrupted.
        assert!(r.read_exact(&mut b).is_err());
    }
}
