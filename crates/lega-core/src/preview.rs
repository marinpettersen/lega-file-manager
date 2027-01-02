//! Pratinjau isi file (R-36, R-37). Berkas yang dipratinjau adalah masukan tidak tepercaya.
//!
//! - **Hanya membaca.** Tidak ada penulisan ke file, dan isi arsip tidak pernah diekstrak ke disk.
//! - **Hanya-online tidak dibuka**: membukanya akan mengunduh file dari cloud. Pemeriksaannya
//!   mendahului semua pembacaan (isi, EXIF, thumbnail Shell).
//! - **Anggaran waktu 2 detik** ([`ANGGARAN_WAKTU`]): kerja berjalan di thread sendiri dan pemanggil
//!   menunggu dengan `recv_timeout`. Lewat anggaran, hasilnya `Meta` dan thread diberi tanda batal
//!   (`cancel`) yang dicek di setiap loop yang dikendalikan modul ini (baca file, parser XML, entri
//!   arsip). Thread yang telat disebut "terbengkalai"; paling banyak [`MAKS_TERBENGKALAI`] boleh ada,
//!   sesudah itu pratinjau baru langsung `Meta` tanpa memulai thread. Batas ini lunak: pratinjau yang
//!   berjalan bersamaan boleh melewatinya sedikit. Panik di parser menjadi `Meta`.
//!   Pekerja yang telat membuat pemakaian file tetap berlangsung: pembaca 7z solid hanya berhenti di batas
//!   entri (dekompresi blok ada di dalam pustaka), jadi pekerja 7z yang terbengkalai bisa menahan arsip itu
//!   tetap terbuka beberapa saat dan memblokir pemindahan atau penghapusannya (R-27: dilewati dan
//!   dilaporkan, bukan gagal). Jumlahnya dibatasi pool.
//! - **Hanya file biasa** yang dibuka ([`jalur_biasa`], `symlink_metadata`, `GetFileType`): perangkat,
//!   pipa bernama, dan aliran data ditolak sebelum open; symlink/junction tidak diikuti (R-2). Pintasan
//!   (lnk, url, ...) tidak dibuatkan thumbnail Shell karena Shell menyelesaikan targetnya.
//! - **Batas ukuran** pada semua yang dibaca: teks 64 KiB; bagian XML docx/xlsx dibatasi byte
//!   *hasil dekompresi* (bukan ukuran tertulis di zip), jumlah dan panjang paragraf/sel/kolom dibatasi,
//!   DTD dan entitas tidak pernah diperluas; entri arsip paling besar 20 MB; daftar entri arsip yang
//!   dikirim paling banyak 10.000.
//!
//! Catatan untuk lapisan Tauri (Tugas 14): [`Preview`] diserialisasi dengan tag `"kind"`
//! (`{"kind":"Teks","content":...}`); `Thumbnail.png` dikirim sebagai **string base64** (bukan array
//! angka), jadi frontend memakai `data:image/png;base64,...`. Path dikirim sebagai string.

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Serialize, Serializer};

use crate::archive::{self, ArchiveError, Listing, TGZ_LIMIT_BAWAAN};
use crate::category::{FileKind, file_kind_of};
use crate::scan::{atribut, hanya_online};
use crate::search::normalize;

/// Anggaran waktu satu pratinjau (R-36).
pub const ANGGARAN_WAKTU: Duration = Duration::from_secs(2);
/// Teks yang diambil: 64 KiB pertama (R-37).
pub const MAKS_TEKS: usize = 64 * 1024;
/// Entri arsip yang boleh diintip: 20 MB (R-37).
pub const MAKS_ENTRI_ARSIP: u64 = 20 * 1024 * 1024;
/// Baris pertama sheet pertama xlsx (R-37).
pub const MAKS_BARIS: usize = 20;
/// Kolom per baris yang dikembalikan.
pub const MAKS_KOLOM: usize = 50;
/// Karakter per sel.
pub const MAKS_SEL: usize = 500;
/// Paragraf docx yang dikembalikan.
pub const MAKS_PARAGRAF: usize = 1000;
/// Karakter per paragraf docx.
pub const MAKS_KARAKTER_PARAGRAF: usize = 2000;
/// Total karakter docx yang dikembalikan.
pub const MAKS_KARAKTER_DOCX: usize = 200_000;
/// Byte hasil dekompresi satu bagian XML docx/xlsx yang boleh dibaca (anti bom zip).
pub const MAKS_BAGIAN_XML: u64 = 16 * 1024 * 1024;
/// Bagian kecil (daftar sheet, relasi, gaya) dibatasi lebih ketat.
const MAKS_BAGIAN_KECIL: u64 = 4 * 1024 * 1024;
/// Bagian string bersama xlsx.
const MAKS_BAGIAN_STRING: u64 = 32 * 1024 * 1024;
/// Entri arsip yang dikirim ke UI.
pub const MAKS_ENTRI_TAMPIL: usize = 10_000;
/// Thread terbengkalai (melewati anggaran, belum selesai) yang ditoleransi.
pub const MAKS_TERBENGKALAI: usize = 4;
/// Pembacaan EXIF dibatasi sebesar ini dari awal file.
const MAKS_BACA_EXIF: u64 = 16 * 1024 * 1024;
/// Segmen JPEG yang dilewati saat mencari ukuran gambar.
const MAKS_SEGMEN_JPEG: usize = 4096;

// ---------------------------------------------------------------------------------------------
// Tipe
// ---------------------------------------------------------------------------------------------

/// Metadata foto. Ukuran dibaca dari header gambar dan, kalau tidak ada, dari EXIF; tak diketahui = `None`
/// (UI menampilkan "Tidak tersedia", bukan 0, R-U5). Berbeda dari rancangan awal (`u32` biasa).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Exif {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Tanggal diambil, `YYYY-MM-DD HH:MM:SS`.
    pub taken: Option<String>,
    pub camera: Option<String>,
}

/// Rentang `[mulai, akhir)` dalam satuan unit kode UTF-16 (indeks string JavaScript) pada teks yang
/// dikembalikan.
pub type Rentang = [u32; 2];

/// Jenis isi yang dikirim langsung (base64) untuk entri arsip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JenisInline {
    Gambar,
    Pdf,
    Video,
    Audio,
}

/// Hasil pratinjau. `truncated` pada `Docx`, `Sheet`, dan `Arsip` menandai isi yang dipotong oleh batas
/// (tambahan terhadap rancangan awal agar UI bisa memberi keterangan).
///
/// `ranges` pada `Teks` = posisi kata kunci di `content`; pada `Docx` satu daftar per paragraf; jumlahnya
/// selalu sama dengan `hits`. `Inline` dipakai untuk entri arsip yang tidak punya path di disk: isinya
/// dikirim sebagai base64 beserta tipe MIME (dan EXIF untuk foto), tanpa menulis apa pun ke disk.
///
/// `Meta` hanya membawa keterangan. Ukuran, tanggal, dan jenis file dilengkapi UI dari pohon hasil
/// pindai (R-36: metadata ditampilkan di samping keterangan).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind")]
pub enum Preview {
    Gambar {
        #[serde(serialize_with = "ser_path")]
        path: PathBuf,
        exif: Option<Exif>,
    },
    Teks {
        content: String,
        truncated: bool,
        hits: u32,
        ranges: Vec<Rentang>,
    },
    Docx {
        paragraphs: Vec<String>,
        hits: u32,
        ranges: Vec<Vec<Rentang>>,
        truncated: bool,
    },
    Sheet {
        rows: Vec<Vec<String>>,
        truncated: bool,
    },
    Pdf {
        #[serde(serialize_with = "ser_path")]
        path: PathBuf,
    },
    Media {
        #[serde(serialize_with = "ser_path")]
        path: PathBuf,
    },
    Arsip {
        listing: Listing,
        truncated: bool,
    },
    Inline {
        jenis: JenisInline,
        mime: String,
        /// Dikirim ke frontend sebagai string base64.
        #[serde(serialize_with = "ser_base64")]
        data: Vec<u8>,
        /// Hanya untuk foto.
        exif: Option<Exif>,
    },
    Thumbnail {
        /// PNG; dikirim ke frontend sebagai string base64.
        #[serde(serialize_with = "ser_base64")]
        png: Vec<u8>,
    },
    Meta {
        note: String,
    },
}

fn ser_path<S: Serializer>(p: &Path, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&p.to_string_lossy())
}

fn ser_base64<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&base64(b))
}

/// Base64 standar (dengan padding).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn meta(note: impl Into<String>) -> Preview {
    Preview::Meta { note: note.into() }
}

// ---------------------------------------------------------------------------------------------
// Anggaran waktu dan thread terbengkalai
// ---------------------------------------------------------------------------------------------

/// Pembukuan thread yang melewati anggaran dan belum selesai.
pub struct Pool {
    terbengkalai: AtomicUsize,
    maks: usize,
}

impl Pool {
    const fn baru_const(maks: usize) -> Pool {
        Pool { terbengkalai: AtomicUsize::new(0), maks }
    }

    /// Jumlah thread terbengkalai yang masih berjalan.
    pub fn terbengkalai(&self) -> usize {
        self.terbengkalai.load(Ordering::Acquire)
    }
}

static POOL_BAWAAN: Pool = Pool::baru_const(MAKS_TERBENGKALAI);

/// Keadaan satu pekerjaan: 0 berjalan, 1 ditinggalkan (melewati anggaran), 2 selesai.
struct Kerja {
    cancel: AtomicBool,
    keadaan: AtomicU8,
}

type FungsiThumb = fn(&Path, u32) -> Option<Vec<u8>>;

#[derive(Clone)]
#[allow(dead_code)] // varian pengait hanya dibuat oleh `Opsi` (test-hooks)
enum Pengait {
    Tidak,
    /// Tidur sampai `cancel` menyala.
    Tidur,
    /// Macet sampai bendera dilepas (cancel diabaikan).
    Macet(Arc<AtomicBool>),
    Panik,
}

#[derive(Clone)]
struct Konteks {
    anggaran: Duration,
    pool: &'static Pool,
    thumbnail: FungsiThumb,
    #[cfg_attr(not(feature = "test-hooks"), allow(dead_code))]
    pengait: Pengait,
}

impl Konteks {
    fn bawaan() -> Konteks {
        Konteks { anggaran: ANGGARAN_WAKTU, pool: &POOL_BAWAAN, thumbnail: |p, px| crate::shell::thumbnail(p, px), pengait: Pengait::Tidak }
    }
}

/// Opsi uji (hanya dengan fitur `test-hooks`).
#[cfg(feature = "test-hooks")]
pub struct Opsi {
    pub anggaran: Duration,
    pub pool: &'static Pool,
    /// Pengganti `shell::thumbnail`.
    pub thumbnail: FungsiThumb,
    pub pengait: PengaitUji,
}

/// Pengait uji untuk `Opsi`.
#[cfg(feature = "test-hooks")]
#[derive(Clone)]
pub enum PengaitUji {
    Tidak,
    /// Tidur sampai `cancel` menyala (membuktikan bendera batal sampai ke thread).
    Tidur,
    /// Macet sampai bendera dilepas, mengabaikan `cancel`.
    Macet(Arc<AtomicBool>),
    /// Panik di dalam pekerja.
    Panik,
}

#[cfg(feature = "test-hooks")]
impl Pool {
    /// Pool terpisah dengan batas sendiri (bocor, umur `'static`) agar uji tidak saling mengganggu.
    pub fn baru(maks: usize) -> &'static Pool {
        Box::leak(Box::new(Pool::baru_const(maks)))
    }
}

#[cfg(feature = "test-hooks")]
pub fn preview_opsi(path: &Path, kw: Option<&str>, archive_entry: Option<&str>, o: Opsi) -> Preview {
    let pengait = match o.pengait {
        PengaitUji::Tidak => Pengait::Tidak,
        PengaitUji::Tidur => Pengait::Tidur,
        PengaitUji::Macet(b) => Pengait::Macet(b),
        PengaitUji::Panik => Pengait::Panik,
    };
    jalankan(path, kw, archive_entry, &Konteks { anggaran: o.anggaran, pool: o.pool, thumbnail: o.thumbnail, pengait })
}

/// Pratinjau satu file dalam anggaran 2 detik (R-36). `kw` = kata kunci Rapikan untuk disorot (dihitung
/// pada teks dan docx); `archive_entry` = path entri di dalam arsip yang ingin diintip.
pub fn preview(path: &Path, kw: Option<&str>, archive_entry: Option<&str>) -> Preview {
    jalankan(path, kw, archive_entry, &Konteks::bawaan())
}

fn jalankan(path: &Path, kw: Option<&str>, entry: Option<&str>, k: &Konteks) -> Preview {
    if k.pool.terbengkalai.load(Ordering::Acquire) >= k.pool.maks {
        return meta("Pratinjau ditunda: masih ada pratinjau lain yang belum selesai");
    }
    let kerja = Arc::new(Kerja { cancel: AtomicBool::new(false), keadaan: AtomicU8::new(0) });
    let (tx, rx) = mpsc::channel();
    let (path_o, kw_o, entry_o) = (path.to_path_buf(), kw.map(str::to_owned), entry.map(str::to_owned));
    let (kerja2, k2, pool) = (kerja.clone(), k.clone(), k.pool);
    let spawn = std::thread::Builder::new().name("lega-pratinjau".into()).spawn(move || {
        let hasil = catch_unwind(AssertUnwindSafe(|| kerjakan(&path_o, kw_o.as_deref(), entry_o.as_deref(), &kerja2.cancel, &k2)));
        let hasil = hasil.unwrap_or_else(|_| meta("Pratinjau gagal: isi file tidak bisa diurai"));
        let _ = tx.send(hasil);
        if kerja2.keadaan.swap(2, Ordering::AcqRel) == 1 {
            pool.terbengkalai.fetch_sub(1, Ordering::AcqRel);
        }
    });
    if spawn.is_err() {
        return meta("Pratinjau tidak bisa dimulai");
    }
    match rx.recv_timeout(k.anggaran) {
        Ok(p) => p,
        Err(_) => {
            kerja.cancel.store(true, Ordering::Release);
            if kerja.keadaan.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                k.pool.terbengkalai.fetch_add(1, Ordering::AcqRel);
                meta("Pratinjau dihentikan: melewati batas waktu 2 detik")
            } else {
                // Selesai tepat di batas: ambil hasilnya.
                rx.try_recv().unwrap_or_else(|_| meta("Pratinjau gagal: isi file tidak bisa diurai"))
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Pembaca terkendali
// ---------------------------------------------------------------------------------------------

/// Pembungkus `Read + Seek`: berhenti dengan galat saat `cancel` menyala (bukan `Interrupted`, yang
/// akan diulang `read_exact`) dan, bila `maks` diisi, menganggap file berakhir di `maks`.
struct Terkendali<'a, R> {
    r: R,
    cancel: &'a AtomicBool,
    maks: u64,
    pos: u64,
}

impl<'a, R> Terkendali<'a, R> {
    fn bebas(r: R, cancel: &'a AtomicBool) -> Self {
        Terkendali { r, cancel, maks: u64::MAX, pos: 0 }
    }

    fn dibatasi(r: R, cancel: &'a AtomicBool, maks: u64) -> Self {
        Terkendali { r, cancel, maks, pos: 0 }
    }
}

impl<R: Read> Read for Terkendali<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("dibatalkan"));
        }
        let sisa = self.maks.saturating_sub(self.pos);
        if sisa == 0 {
            return Ok(0);
        }
        let n = buf.len().min(usize::try_from(sisa).unwrap_or(usize::MAX));
        let n = self.r.read(&mut buf[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: Seek> Seek for Terkendali<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("dibatalkan"));
        }
        self.pos = self.r.seek(to)?;
        Ok(self.pos)
    }
}

/// Pembaca bagian XML: paling banyak `sisa` byte hasil dekompresi, lalu dianggap berakhir. `habis`
/// menyala bila batas itu tercapai.
struct BatasByte<'a, R> {
    r: R,
    sisa: u64,
    habis: &'a Cell<bool>,
    cancel: &'a AtomicBool,
}

impl<R: Read> Read for BatasByte<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("dibatalkan"));
        }
        if self.sisa == 0 {
            self.habis.set(true);
            return Ok(0);
        }
        let n = buf.len().min(usize::try_from(self.sisa).unwrap_or(usize::MAX));
        let n = self.r.read(&mut buf[..n])?;
        self.sisa -= n as u64;
        Ok(n)
    }
}

// ---------------------------------------------------------------------------------------------
// Jenis
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jenis {
    Gambar,
    Pdf,
    Media,
    Teks,
    Docx,
    Xlsx,
    Arsip,
    Lain,
}

fn ekstensi(nama: &str) -> String {
    nama.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

fn jenis_dari_nama(nama: &str) -> Jenis {
    if archive::archive_kind(nama).is_some() {
        return Jenis::Arsip;
    }
    match ekstensi(nama).as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" => Jenis::Gambar,
        "pdf" => Jenis::Pdf,
        "mp4" | "webm" | "mp3" | "wav" | "m4a" => Jenis::Media,
        "docx" => Jenis::Docx,
        "xlsx" => Jenis::Xlsx,
        _ if file_kind_of(nama) == FileKind::Teks => Jenis::Teks,
        _ => Jenis::Lain,
    }
}

// ---------------------------------------------------------------------------------------------
// Pekerja
// ---------------------------------------------------------------------------------------------

fn kerjakan(path: &Path, kw: Option<&str>, entry: Option<&str>, cancel: &AtomicBool, k: &Konteks) -> Preview {
    #[cfg(feature = "test-hooks")]
    match &k.pengait {
        Pengait::Tidak => {}
        Pengait::Tidur => {
            while !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            return meta("dibatalkan");
        }
        Pengait::Macet(lepas) => {
            while !lepas.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            return meta("dilepas");
        }
        Pengait::Panik => panic!("panik uji"),
    }
    // Pemeriksaan hanya-online mendahului semua pembacaan (isi, EXIF, thumbnail).
    // Hanya file biasa yang pernah dibuka: nama perangkat dan pipa bernama bisa memblokir pembaca selamanya.
    if !jalur_biasa(path) {
        return meta(CATATAN_BUKAN_BIASA);
    }
    // `symlink_metadata`: tautan (symlink, junction) tidak diikuti (R-2). Placeholder cloud juga reparse
    // point tetapi bukan tautan menurut `scan` (`is_symlink` hanya benar untuk tag name-surrogate), jadi
    // tetap sampai ke cek hanya-online di bawah.
    let md = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return meta("File tidak ditemukan"),
        Err(_) => return meta("File tidak bisa dibaca"),
    };
    if md.file_type().is_symlink() {
        return meta("Tidak dipratinjau: tautan tidak diikuti");
    }
    if hanya_online(atribut(&md)) {
        return meta("Tidak dipratinjau: hanya tersimpan online");
    }
    if md.is_dir() {
        return meta("Folder tidak punya pratinjau isi");
    }
    if !md.is_file() {
        return meta(CATATAN_BUKAN_BIASA);
    }
    let nama = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(e) = entry {
        return dari_entri(path, e, kw, cancel);
    }
    match jenis_dari_nama(&nama) {
        Jenis::Gambar => gambar(path, &ekstensi(&nama), cancel),
        // Foto, PDF, dan media dikirim sebagai path ke penampil; tetap dipastikan file biasa yang bisa dibuka.
        Jenis::Pdf => match buka_file(path) {
            Ok(_) => Preview::Pdf { path: path.to_path_buf() },
            Err(_) => meta("File tidak bisa dibuka"),
        },
        Jenis::Media => match buka_file(path) {
            Ok(_) => Preview::Media { path: path.to_path_buf() },
            Err(_) => meta("File tidak bisa dibuka"),
        },
        Jenis::Teks => match buka_file(path) {
            Ok(f) => teks_dari_pembaca(Terkendali::bebas(f, cancel), kw),
            Err(_) => meta("File tidak bisa dibuka"),
        },
        Jenis::Docx => match buka_file(path) {
            Ok(f) => docx_dari(Terkendali::bebas(BufReader::new(f), cancel), kw, cancel),
            Err(_) => meta("File tidak bisa dibuka"),
        },
        Jenis::Xlsx => match buka_file(path) {
            Ok(f) => xlsx_dari(Terkendali::bebas(BufReader::new(f), cancel), cancel),
            Err(_) => meta("File tidak bisa dibuka"),
        },
        Jenis::Arsip => match buka_file(path) {
            Ok(_) => daftar_arsip(path, cancel),
            Err(_) => meta("File tidak bisa dibuka"),
        },
        // Pintasan dan sejenisnya: Shell menyelesaikan targetnya (bisa menghubungi server lain dan
        // membocorkan kredensial Windows), jadi tidak pernah dibuatkan thumbnail.
        Jenis::Lain if crate::shell::tanpa_thumbnail(&nama) => meta("Pintasan tidak dipratinjau agar Windows tidak menghubungi server lain"),
        Jenis::Lain => match (k.thumbnail)(path, 512) {
            Some(png) => Preview::Thumbnail { png },
            None => meta("Tidak ada pratinjau untuk jenis file ini"),
        },
    }
}

const CATATAN_BUKAN_BIASA: &str = "Tidak dipratinjau: bukan file biasa";

/// Nama perangkat DOS yang oleh Win32 ditafsirkan sebagai perangkat di folder mana pun, dengan atau
/// tanpa ekstensi dan spasi/titik di ujung.
fn nama_perangkat(komponen: &str) -> bool {
    let t = komponen.trim_end_matches([' ', '.']);
    let dasar = t.split('.').next().unwrap_or("").trim_end_matches(' ').to_uppercase();
    matches!(dasar.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$")
        || ((dasar.starts_with("COM") || dasar.starts_with("LPT"))
            && dasar.chars().count() == 4
            && dasar.chars().nth(3).is_some_and(|c| matches!(c, '0'..='9' | '\u{00B9}' | '\u{00B2}' | '\u{00B3}')))
}

/// UNC: server dan share; share `pipe` dan `mailslot` (mis. `\\localhost\pipe\x`) adalah pipa/mailslot lokal.
fn unc_biasa(sisa: &str) -> bool {
    let mut komp = sisa.split(['\\', '/']).filter(|k| !k.is_empty());
    komp.next();
    if let Some(share) = komp.next() {
        let l = share.to_lowercase();
        if l == "pipe" || l == "mailslot" {
            return false;
        }
    }
    !sisa.is_empty() && komponen_biasa(sisa)
}

/// Komponen path yang dipakai apa adanya. Windows menormalkan path tanpa `\\?\`: `.` dan `..` dihilangkan,
/// titik dan spasi di ujung nama dibuang (`pipe.` menjadi `pipe`), jadi `\\localhost\.\pipe\x` dan
/// `\\localhost\x\..\pipe\x` sampai ke pipa. Semua komponen `.`/`..` dan komponen berakhir titik atau
/// spasi ditolak di semua bentuk path. Nama file yang benar-benar berakhir titik/spasi memang ada, tetapi
/// path biasa Lega tidak bisa membukanya tanpa `\\?\` (yang tidak menormalkan); tetap ditolak karena
/// tidak jelas aman, dan file seperti itu jarang. Titik di dalam nama (`laporan.v1.2.txt`) tidak apa-apa.
fn komponen_biasa(sisa: &str) -> bool {
    sisa.split(['\\', '/']).all(|k| {
        k.is_empty()
            || (k != "." && k != ".." && !k.ends_with(['.', ' ']) && !k.contains([':', '?', '*', '<', '>', '|', '"']) && !nama_perangkat(k))
    })
}

/// Hanya path file biasa: huruf drive (`C:\...`) atau UNC (`\\server\share\...`), dengan atau tanpa
/// awalan `\\?\`. Path relatif, `\\.\` (perangkat dan pipa), `\\?\` selain drive/UNC, nama perangkat
/// DOS (`NUL`, `COM1`, ...), dan aliran data (`:`) ditolak sebelum ada yang membuka.
pub fn jalur_biasa(p: &Path) -> bool {
    let s = p.to_string_lossy();
    if s.starts_with(r"\\.\") {
        return false;
    }
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return unc_biasa(unc);
    }
    let sisa = match s.strip_prefix(r"\\?\") {
        Some(r) => r,
        None => {
            if let Some(unc) = s.strip_prefix(r"\\") {
                return unc_biasa(unc);
            }
            &s
        }
    };
    let b = sisa.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') && komponen_biasa(&sisa[3..])
}

/// Buka file untuk dibaca. Di Windows pemeriksaan dilakukan pada PEGANGAN yang sudah terbuka, bukan pada path:
/// dibuka tanpa mengikuti tautan akhir (`FILE_FLAG_OPEN_REPARSE_POINT`), lalu harus berupa file disk (`GetFileType`),
/// bukan folder, bukan tautan name-surrogate (symlink, junction), dan bukan placeholder hanya-online. Reparse point lain
/// (file cloud yang sudah diunduh) dibuka ulang dengan cara biasa dan harus file yang sama (volume + file ID), sehingga
/// path yang ditukar di antara pemeriksaan dan pembukaan tidak bisa menjadi pipa, perangkat, atau tautan.
pub fn buka_file(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        buka_file_windows(path)
    }
    #[cfg(not(windows))]
    {
        File::open(path)
    }
}

#[cfg(windows)]
fn periksa_pegangan(f: &File) -> io::Result<(u32, u32, (u32, u64))> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_TAG_INFO, FILE_TYPE_DISK, FileAttributeTagInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx, GetFileType,
    };
    let h = HANDLE(f.as_raw_handle());
    // SAFETY: handle milik `f` yang masih terbuka; buffer keluaran milik kita dengan ukuran yang benar.
    unsafe {
        if GetFileType(h) != FILE_TYPE_DISK {
            return Err(io::Error::other("bukan file disk"));
        }
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        GetFileInformationByHandleEx(h, FileAttributeTagInfo, (&mut tag as *mut FILE_ATTRIBUTE_TAG_INFO).cast(), std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32)
            .map_err(|_| io::Error::other("atribut file tidak terbaca"))?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        GetFileInformationByHandle(h, &mut info).map_err(|_| io::Error::other("info file tidak terbaca"))?;
        let id = (info.dwVolumeSerialNumber, (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow));
        Ok((tag.FileAttributes, tag.ReparseTag, id))
    }
}

#[cfg(windows)]
fn buka_file_windows(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const ATTR_DIRECTORY: u32 = 0x10;
    const ATTR_REPARSE_POINT: u32 = 0x400;
    const TAG_NAME_SURROGATE: u32 = 0x2000_0000;
    let tolak = |m: &str| io::Error::other(m.to_string());
    let f = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let (attrs, tag, id) = periksa_pegangan(&f)?;
    if attrs & ATTR_DIRECTORY != 0 {
        return Err(tolak("folder"));
    }
    if hanya_online(attrs) {
        return Err(tolak("hanya tersimpan online"));
    }
    if attrs & ATTR_REPARSE_POINT == 0 {
        return Ok(f);
    }
    if tag & TAG_NAME_SURROGATE != 0 {
        return Err(tolak("tautan"));
    }
    // Reparse point non-surrogate (file cloud yang sudah diunduh): data hanya terbaca lewat pembukaan biasa. Harus
    // file yang sama dengan yang tadi diperiksa.
    let g = File::open(path)?;
    let (attrs2, _, id2) = periksa_pegangan(&g)?;
    if id2 != id || attrs2 & ATTR_DIRECTORY != 0 || hanya_online(attrs2) {
        return Err(tolak("file berubah saat dibuka"));
    }
    Ok(g)
}

fn daftar_arsip(path: &Path, cancel: &AtomicBool) -> Preview {
    let mut listing = archive::list_entries(path, TGZ_LIMIT_BAWAAN, cancel);
    let truncated = listing.entries.len() > MAKS_ENTRI_TAMPIL;
    listing.entries.truncate(MAKS_ENTRI_TAMPIL);
    Preview::Arsip { listing, truncated }
}

fn catatan_galat(e: &ArchiveError) -> String {
    match e {
        ArchiveError::TerlaluBesar => "Tidak dipratinjau: entri lebih dari 20 MB".to_string(),
        ArchiveError::HanyaOnline => "Tidak dipratinjau: hanya tersimpan online".to_string(),
        other => format!("Tidak dipratinjau: {other}"),
    }
}

/// Intip satu entri arsip (paling besar 20 MB) dengan aturan menurut nama entri sendiri. Foto, PDF, dan
/// media dikirim sebagai `Inline` (base64, tanpa menulis ke disk) setelah isinya dicocokkan dengan magic
/// bytes. Jenis yang butuh path untuk Shell (heic dan lain-lain) tetap `Meta`, dan arsip di dalam arsip
/// tidak dibuka.
fn dari_entri(path: &Path, entry: &str, kw: Option<&str>, cancel: &AtomicBool) -> Preview {
    let nama_entri = entry.rsplit(['/', '\\']).next().unwrap_or(entry);
    match jenis_dari_nama(nama_entri) {
        Jenis::Arsip => return meta("Arsip di dalam arsip tidak dibuka"),
        Jenis::Lain => return meta("Entri jenis ini perlu file di disk untuk dipratinjau, dan tidak diekstrak"),
        _ => {}
    }
    let data = match archive::read_entry_cancel(path, entry, MAKS_ENTRI_ARSIP, TGZ_LIMIT_BAWAAN, cancel) {
        Ok(d) => d,
        Err(e) => return meta(catatan_galat(&e)),
    };
    match jenis_dari_nama(nama_entri) {
        Jenis::Gambar | Jenis::Pdf | Jenis::Media => inline_dari(nama_entri, data),
        Jenis::Teks => teks_dari_bytes(&data, kw),
        Jenis::Docx => docx_dari(Terkendali::bebas(Cursor::new(data), cancel), kw, cancel),
        Jenis::Xlsx => xlsx_dari(Terkendali::bebas(Cursor::new(data), cancel), cancel),
        _ => meta("Entri ini tidak bisa dipratinjau"),
    }
}

fn magic_cocok(ext: &str, d: &[u8]) -> bool {
    let riff = |t: &[u8]| d.len() >= 12 && &d[..4] == b"RIFF" && &d[8..12] == t;
    match ext {
        "png" => d.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => d.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a"),
        "bmp" => d.starts_with(b"BM") && dimensi_gambar(d).is_some(),
        "webp" => riff(b"WEBP"),
        "pdf" => d[..d.len().min(1024)].windows(5).any(|w| w == b"%PDF-"),
        "mp4" | "m4a" => d.len() >= 12 && &d[4..8] == b"ftyp",
        "webm" => d.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        "mp3" => d.starts_with(b"ID3") || (d.len() >= 2 && d[0] == 0xFF && d[1] & 0xE0 == 0xE0),
        "wav" => riff(b"WAVE"),
        _ => false,
    }
}

fn inline_dari(nama: &str, data: Vec<u8>) -> Preview {
    let ext = ekstensi(nama);
    let (jenis, mime) = match ext.as_str() {
        "jpg" | "jpeg" => (JenisInline::Gambar, "image/jpeg"),
        "png" => (JenisInline::Gambar, "image/png"),
        "webp" => (JenisInline::Gambar, "image/webp"),
        "gif" => (JenisInline::Gambar, "image/gif"),
        "bmp" => (JenisInline::Gambar, "image/bmp"),
        "pdf" => (JenisInline::Pdf, "application/pdf"),
        "mp4" => (JenisInline::Video, "video/mp4"),
        "webm" => (JenisInline::Video, "video/webm"),
        "mp3" => (JenisInline::Audio, "audio/mpeg"),
        "wav" => (JenisInline::Audio, "audio/wav"),
        "m4a" => (JenisInline::Audio, "audio/mp4"),
        _ => return meta("Entri ini tidak bisa dipratinjau"),
    };
    if !magic_cocok(&ext, &data) {
        return meta("Tidak dipratinjau: isi entri tidak cocok dengan jenisnya");
    }
    let exif = if jenis == JenisInline::Gambar { info_gambar(dimensi_dari(&mut Cursor::new(&data)), exif_dari(&mut Cursor::new(&data), &ext)) } else { None };
    Preview::Inline { jenis, mime: mime.to_string(), data, exif }
}

// ---------------------------------------------------------------------------------------------
// Teks
// ---------------------------------------------------------------------------------------------

fn teks_dari_pembaca<R: Read>(r: R, kw: Option<&str>) -> Preview {
    let mut buf = Vec::new();
    // +1 byte untuk mengetahui apakah masih ada sisa.
    if r.take(MAKS_TEKS as u64 + 1).read_to_end(&mut buf).is_err() {
        return meta("File tidak bisa dibaca");
    }
    teks_dari_bytes(&buf, kw)
}

/// Buang byte awal karakter UTF-8 yang terpotong di ujung.
fn buang_ekor_utf8(b: &[u8]) -> &[u8] {
    for i in 1..=b.len().min(3) {
        let x = b[b.len() - i];
        if x & 0xC0 == 0x80 {
            continue; // byte lanjutan: cari awalnya
        }
        let perlu = match x {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => 1,
        };
        return if perlu > i { &b[..b.len() - i] } else { b };
    }
    b
}

fn potong_di_batas_karakter(s: &mut String, maks: usize) -> bool {
    if s.len() <= maks {
        return false;
    }
    let mut n = maks;
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    s.truncate(n);
    true
}

/// Teks dari 64 KiB pertama `bytes`. UTF-8 (dengan atau tanpa BOM) dan UTF-16 ber-BOM didekode; yang
/// lain didekode lossy. Isi ber-NUL yang bukan UTF-16 dianggap biner.
pub fn teks_dari_bytes(bytes: &[u8], kw: Option<&str>) -> Preview {
    let mut terpotong = bytes.len() > MAKS_TEKS;
    let b = &bytes[..bytes.len().min(MAKS_TEKS)];
    let mut isi = if b.starts_with(&[0xFF, 0xFE, 0, 0]) || b.starts_with(&[0, 0, 0xFE, 0xFF]) {
        // UTF-32 (BOM `FF FE 00 00` jangan dibaca sebagai UTF-16 LE).
        let le = b[0] == 0xFF;
        b[4..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| char::from_u32(if le { u32::from_le_bytes(*c) } else { u32::from_be_bytes(*c) }).unwrap_or('\u{FFFD}'))
            .collect::<String>()
    } else if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let mut unit: Vec<u16> =
            b[2..].as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        if terpotong && unit.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) {
            unit.pop(); // separuh pasangan surrogat
        }
        char::decode_utf16(unit).map(|r| r.unwrap_or('\u{FFFD}')).collect::<String>()
    } else {
        if b.contains(&0) {
            return meta("Tidak dipratinjau: file biner");
        }
        let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
        let b = if terpotong { buang_ekor_utf8(b) } else { b };
        String::from_utf8_lossy(b).into_owned()
    };
    // Dekode lossy dan UTF-16 bisa menggembung melewati 64 KiB.
    terpotong |= potong_di_batas_karakter(&mut isi, MAKS_TEKS);
    let ranges = rentang_kata_kunci(&isi, kw);
    Preview::Teks { content: isi, truncated: terpotong, hits: ranges.len() as u32, ranges }
}

/// Karakter yang menempel pada karakter dasar sebelumnya saat dinormalkan: tanda gabung dan jamo Hangul
/// vokal/akhir (NFC menyusunnya kembali menjadi satu suku kata).
fn menempel(c: char) -> bool {
    unicode_normalization::char::is_combining_mark(c) || matches!(c, '\u{1160}'..='\u{11FF}' | '\u{D7B0}'..='\u{D7FF}')
}

/// Posisi kemunculan kata kunci di `teks` sebagai rentang `[mulai, akhir)` dalam unit kode UTF-16.
///
/// Pencocokan memakai lipatan yang sama dengan [`normalize`] (huruf kecil, aksen Latin/Yunani/Sirilik
/// dibuang, NFC), tetapi tiap karakter terlipat dipetakan kembali ke posisi aslinya: teks dibagi jadi
/// segmen (karakter dasar + tanda gabungnya), tiap segmen dilipat sendiri, dan kecocokan melebar ke segmen
/// utuh. Dengan begitu `Zéta` tersusun maupun terurai, `İ`, dan Hangul cocok, dan emoji (2 unit) sebelum
/// kecocokan menggeser indeks dengan benar. Kecocokan tidak saling menimpa. Kata kunci kosong = tanpa
/// rentang. Bila gabungan lipatan segmen ternyata berbeda dari `normalize(teks)` (susunan Unicode yang
/// tidak terduga), hasilnya kosong daripada menandai posisi yang salah.
pub fn rentang_kata_kunci(teks: &str, kw: Option<&str>) -> Vec<Rentang> {
    let Some(kw) = kw else { return Vec::new() };
    let k = normalize(kw);
    if k.is_empty() {
        return Vec::new();
    }
    // Segmen: (awal byte asli, awal UTF-16, awal byte terlipat).
    let mut awal: Vec<(usize, u32, usize)> = Vec::new();
    let mut terlipat = String::with_capacity(teks.len());
    let mut u16_pos = 0u32;
    let mut seg_awal = 0usize;
    let mut seg_u16 = 0u32;
    let mut ada = false;
    let tutup = |terlipat: &mut String, awal: &mut Vec<(usize, u32, usize)>, dari: usize, ke: usize, u16_dari: u32| {
        awal.push((dari, u16_dari, terlipat.len()));
        terlipat.push_str(&normalize(&teks[dari..ke]));
    };
    for (i, c) in teks.char_indices() {
        if ada && !menempel(c) {
            tutup(&mut terlipat, &mut awal, seg_awal, i, seg_u16);
            seg_awal = i;
            seg_u16 = u16_pos;
        }
        ada = true;
        u16_pos += c.len_utf16() as u32;
    }
    if ada {
        tutup(&mut terlipat, &mut awal, seg_awal, teks.len(), seg_u16);
    }
    if terlipat != normalize(teks) {
        return Vec::new();
    }
    let batas_u16 = |i: usize| awal.get(i + 1).map_or(u16_pos, |a| a.1);
    let segmen_di = |byte: usize| awal.partition_point(|a| a.2 <= byte).saturating_sub(1);
    let mut hasil = Vec::new();
    let mut bebas = 0usize;
    for (bs, m) in terlipat.match_indices(&k) {
        let (i0, i1) = (segmen_di(bs), segmen_di(bs + m.len() - 1));
        if i0 < bebas {
            continue;
        }
        hasil.push([awal[i0].1, batas_u16(i1)]);
        bebas = i1 + 1;
    }
    hasil
}

// ---------------------------------------------------------------------------------------------
// XML (docx, xlsx)
// ---------------------------------------------------------------------------------------------

/// Kumpulan karakter dengan batas.
struct Tumpukan {
    s: String,
    n: usize,
    maks: usize,
    penuh: bool,
}

impl Tumpukan {
    fn baru(maks: usize) -> Tumpukan {
        Tumpukan { s: String::new(), n: 0, maks, penuh: false }
    }

    fn dorong(&mut self, t: &str) {
        for c in t.chars() {
            self.dorong_char(c);
        }
    }

    fn dorong_char(&mut self, c: char) {
        if self.n >= self.maks {
            self.penuh = true;
            return;
        }
        self.s.push(c);
        self.n += 1;
    }

    fn kosongkan(&mut self) {
        self.s.clear();
        self.n = 0;
    }
}

/// Teks dari satu kejadian XML. Entitas kustom/eksternal tidak pernah diperluas; hanya lima entitas
/// bawaan dan rujukan karakter.
fn teks_event(ev: &Event, out: &mut Tumpukan) {
    match ev {
        Event::Text(t) => out.dorong(&t.xml10_content()),
        Event::CData(t) => out.dorong(&t.xml10_content()),
        Event::GeneralRef(r) => {
            if let Ok(Some(c)) = r.resolve_char_ref() {
                out.dorong_char(c);
            } else {
                let nama: &str = r;
                match nama {
                    "amp" => out.dorong_char('&'),
                    "lt" => out.dorong_char('<'),
                    "gt" => out.dorong_char('>'),
                    "quot" => out.dorong_char('"'),
                    "apos" => out.dorong_char('\''),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn atribut_xml(e: &quick_xml::events::BytesStart, nama_lokal: &str) -> Option<String> {
    let a = e.attributes().flatten().find(|a| a.key.local_name().as_ref() == nama_lokal)?;
    // Entitas bawaan dan rujukan karakter dibuka; entitas kustom (galat) dibiarkan apa adanya.
    Some(match a.normalized_value(quick_xml::XmlVersion::Implicit1_0) {
        Ok(v) => v.into_owned(),
        Err(_) => a.value.into_owned(),
    })
}

type Zip<R> = zip::ZipArchive<R>;

/// Buka bagian zip `nama` sebagai pembaca XML terbatas `maks` byte hasil dekompresi, jalankan `f`.
/// Bagian yang tidak ada = `None`. `f` menerima penanda "batas byte tercapai".
fn dengan_bagian<R: Read + Seek, T>(
    z: &mut Zip<R>,
    nama: &str,
    maks: u64,
    cancel: &AtomicBool,
    f: impl FnOnce(&mut Reader<BufReader<BatasByte<'_, zip::read::ZipFile<'_, R>>>>, &Cell<bool>) -> T,
) -> Option<T> {
    let bagian = z.by_name(nama).ok()?;
    let habis = Cell::new(false);
    let mut rd = Reader::from_reader(BufReader::new(BatasByte { r: bagian, sisa: maks, habis: &habis, cancel }));
    Some(f(&mut rd, &habis))
}

/// Ambil nama lokal sebagai `&[u8]` dari kejadian awal/akhir.
macro_rules! lokal {
    ($e:expr) => {
        $e.local_name().as_ref()
    };
}

/// Kedalaman paragraf bersarang (kotak teks di dalam paragraf) yang dilacak.
const MAKS_BERSARANG: usize = 16;

fn parse_docx<R: BufRead>(rd: &mut Reader<R>, cancel: &AtomicBool) -> (Vec<String>, bool) {
    let mut paragraf: Vec<String> = Vec::new();
    let mut total = 0usize;
    let mut terpotong = false;
    // Tumpukan paragraf yang sedang terbuka: kotak teks (`w:txbxContent`) berisi `w:p` di dalam `w:p`,
    // jadi teks paragraf luar tidak boleh hilang saat paragraf dalam selesai.
    let mut tumpuk: Vec<Tumpukan> = Vec::new();
    let mut lebih = 0usize; // paragraf yang lebih dalam dari MAKS_BERSARANG (isinya dianggap milik induk)
    let mut fallback = 0usize; // di dalam mc:Fallback: duplikat isi mc:Choice, dilewati
    let mut di_t = false;
    let mut buf = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        buf.clear();
        let ev = match rd.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Err(_) => {
                terpotong = true; // XML rusak di tengah: yang terbaca sebelumnya tetap ditampilkan
                break;
            }
            Ok(ev) => ev,
        };
        if fallback > 0 {
            match &ev {
                Event::Start(e) if lokal!(e) == "Fallback" => fallback += 1,
                Event::End(e) if lokal!(e) == "Fallback" => fallback -= 1,
                _ => {}
            }
            continue;
        }
        match &ev {
            Event::Start(e) => match lokal!(e) {
                "Fallback" => fallback = 1,
                "p" if tumpuk.len() < MAKS_BERSARANG => tumpuk.push(Tumpukan::baru(MAKS_KARAKTER_PARAGRAF)),
                "p" => lebih += 1,
                "t" => di_t = true,
                "tab" => {
                    if let Some(c) = tumpuk.last_mut() {
                        c.dorong_char('\t');
                    }
                }
                "br" | "cr" => {
                    if let Some(c) = tumpuk.last_mut() {
                        c.dorong_char(' ');
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match lokal!(e) {
                "tab" => {
                    if let Some(c) = tumpuk.last_mut() {
                        c.dorong_char('\t');
                    }
                }
                "br" | "cr" => {
                    if let Some(c) = tumpuk.last_mut() {
                        c.dorong_char(' ');
                    }
                }
                _ => {}
            },
            Event::End(e) => match lokal!(e) {
                "t" => di_t = false,
                "p" if lebih > 0 => lebih -= 1,
                "p" => {
                    let Some(cur) = tumpuk.pop() else { continue };
                    let teks = cur.s.trim();
                    if !teks.is_empty() {
                        if paragraf.len() >= MAKS_PARAGRAF || total >= MAKS_KARAKTER_DOCX {
                            terpotong = true;
                            break;
                        }
                        total += teks.chars().count();
                        paragraf.push(teks.to_string());
                    }
                    terpotong |= cur.penuh;
                }
                _ => {}
            },
            ev if di_t => {
                if let Some(c) = tumpuk.last_mut() {
                    teks_event(ev, c);
                }
            }
            _ => {}
        }
    }
    // Paragraf yang belum ditutup (XML terpotong oleh batas byte atau rusak): sisa teksnya tetap diambil.
    if !tumpuk.is_empty() {
        for cur in tumpuk.into_iter().rev() {
            let teks = cur.s.trim();
            if !teks.is_empty() && paragraf.len() < MAKS_PARAGRAF {
                paragraf.push(teks.to_string());
            }
        }
        terpotong = true;
    }
    (paragraf, terpotong)
}

fn docx_dari<R: Read + Seek>(r: R, kw: Option<&str>, cancel: &AtomicBool) -> Preview {
    let Ok(mut z) = Zip::new(r) else {
        return meta("Dokumen docx rusak atau terkunci, isinya tidak bisa dibaca");
    };
    let hasil = dengan_bagian(&mut z, "word/document.xml", MAKS_BAGIAN_XML, cancel, |rd, habis| {
        let (p, t) = parse_docx(rd, cancel);
        (p, t || habis.get())
    });
    let Some((paragraphs, truncated)) = hasil else {
        return meta("Dokumen docx tidak berisi teks yang bisa dibaca");
    };
    let ranges: Vec<Vec<Rentang>> = paragraphs.iter().map(|p| rentang_kata_kunci(p, kw)).collect();
    let hits = ranges.iter().fold(0u32, |a, r| a.saturating_add(r.len() as u32));
    Preview::Docx { paragraphs, hits, ranges, truncated }
}

// --- xlsx -------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum JenisSel {
    Angka,
    StringBersama,
    Bool,
    Galat,
    Teks,
    Inline,
}

struct Sel {
    kol: usize,
    jenis: JenisSel,
    gaya: usize,
    nilai: String,
}

/// Indeks kolom (basis 0) dari rujukan sel seperti `AB12`.
fn kolom_dari_ref(r: &str) -> Option<usize> {
    let mut n = 0usize;
    let mut ada = false;
    for c in r.chars().take_while(char::is_ascii_alphabetic) {
        n = n.checked_mul(26)?.checked_add(usize::from(c.to_ascii_uppercase() as u8 - b'A') + 1)?;
        ada = true;
    }
    if ada { Some(n - 1) } else { None }
}

fn parse_sheet<R: BufRead>(rd: &mut Reader<R>, cancel: &AtomicBool) -> (Vec<Vec<Sel>>, bool) {
    let mut baris: Vec<Vec<Sel>> = Vec::new();
    let mut terpotong = false;
    let mut cur: Option<Sel> = None;
    let mut prev_kol: Option<usize> = None;
    let (mut di_v, mut di_is, mut di_t, mut di_rph) = (false, false, false, 0u32);
    let mut teks = Tumpukan::baru(MAKS_SEL);
    let mut buf = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        buf.clear();
        let ev = match rd.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Err(_) => {
                terpotong = true;
                break;
            }
            Ok(ev) => ev,
        };
        match &ev {
            Event::Start(e) => match lokal!(e) {
                "row" => {
                    if baris.len() >= MAKS_BARIS {
                        terpotong = true;
                        break;
                    }
                    baris.push(Vec::new());
                    prev_kol = None;
                }
                "c" => {
                    let kol = atribut_xml(e, "r")
                        .and_then(|r| kolom_dari_ref(&r))
                        .unwrap_or_else(|| prev_kol.map_or(0, |p| p + 1));
                    prev_kol = Some(kol);
                    let jenis = match atribut_xml(e, "t").as_deref() {
                        Some("s") => JenisSel::StringBersama,
                        Some("b") => JenisSel::Bool,
                        Some("e") => JenisSel::Galat,
                        Some("str") => JenisSel::Teks,
                        Some("inlineStr") => JenisSel::Inline,
                        _ => JenisSel::Angka,
                    };
                    let gaya = atribut_xml(e, "s").and_then(|s| s.parse().ok()).unwrap_or(0);
                    cur = Some(Sel { kol, jenis, gaya, nilai: String::new() });
                    teks.kosongkan();
                }
                "v" => di_v = true,
                "is" => di_is = true,
                "t" if di_is => di_t = true,
                "rPh" if di_is => di_rph += 1,
                _ => {}
            },
            Event::Empty(e) => {
                if lokal!(e) == "c" {
                    prev_kol = Some(atribut_xml(e, "r").and_then(|r| kolom_dari_ref(&r)).unwrap_or_else(|| prev_kol.map_or(0, |p| p + 1)));
                }
            }
            Event::End(e) => match lokal!(e) {
                "v" => {
                    di_v = false;
                    if let Some(c) = cur.as_mut() {
                        c.nilai = std::mem::take(&mut teks.s);
                        teks.kosongkan();
                    }
                }
                "t" => di_t = false,
                "rPh" if di_rph > 0 => di_rph -= 1,
                "is" => {
                    di_is = false;
                    if let Some(c) = cur.as_mut() {
                        c.nilai = std::mem::take(&mut teks.s);
                        teks.kosongkan();
                    }
                }
                "c" => {
                    if let (Some(c), Some(b)) = (cur.take(), baris.last_mut()) {
                        if c.kol < MAKS_KOLOM {
                            b.push(c);
                        } else {
                            terpotong = true;
                        }
                    }
                }
                _ => {}
            },
            ev if cur.is_some() && (di_v || (di_is && di_t && di_rph == 0)) => teks_event(ev, &mut teks),
            _ => {}
        }
    }
    (baris, terpotong)
}

/// Jenis format angka sel xlsx.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FormatSel {
    Biasa,
    Tanggal,
    Jam,
    TanggalJam,
    /// Waktu berlalu (`[h]:mm`): total jam, bisa lebih dari 24.
    Durasi,
}

fn dari_penanda(tanggal: bool, jam: bool) -> FormatSel {
    match (tanggal, jam) {
        (false, false) => FormatSel::Biasa,
        (true, false) => FormatSel::Tanggal,
        (false, true) => FormatSel::Jam,
        (true, true) => FormatSel::TanggalJam,
    }
}

/// Format angka (id bawaan atau kode kustom): tanggal, jam, keduanya, atau angka biasa.
fn format_sel(id: u32, kode: Option<&str>) -> FormatSel {
    match id {
        14..=17 | 27..=31 | 36 | 50..=58 => return FormatSel::Tanggal,
        18..=21 | 32..=35 | 45 | 47 => return FormatSel::Jam,
        46 => return FormatSel::Durasi,
        22 => return FormatSel::TanggalJam,
        _ => {}
    }
    let Some(kode) = kode else { return FormatSel::Biasa };
    let (mut tgl, mut jam, mut bulan, mut durasi) = (false, false, false, false);
    let mut dalam_kutip = false;
    let mut lompat = false;
    let c: Vec<char> = kode.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        i += 1;
        if lompat {
            lompat = false;
            continue;
        }
        match ch {
            '\\' | '_' | '*' if !dalam_kutip => lompat = true,
            '"' => dalam_kutip = !dalam_kutip,
            // Kurung: kode waktu berlalu (`[h]`, `[mm]`, `[ss]`) menandai durasi; mata uang (`[$CHF]`),
            // lokal (`[$-421]`), warna (`[Red]`), dan syarat (`[>=100]`) bukan waktu.
            '[' if !dalam_kutip => {
                let tutup = c[i..].iter().position(|&x| x == ']').map_or(c.len(), |p| i + p);
                let isi: String = c[i..tutup].iter().collect::<String>().to_lowercase();
                if matches!(isi.as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    durasi = true;
                }
                i = (tutup + 1).min(c.len());
            }
            'd' | 'y' | 'D' | 'Y' if !dalam_kutip => tgl = true,
            'h' | 's' | 'H' | 'S' if !dalam_kutip => jam = true,
            'm' | 'M' if !dalam_kutip => bulan = true,
            _ => {}
        }
    }
    if durasi {
        return FormatSel::Durasi;
    }
    // `m` tanpa `d`/`y`/`h`/`s` berarti bulan.
    dari_penanda(tgl || (bulan && !jam), jam)
}

/// Format sel per indeks gaya (`cellXfs`).
fn parse_gaya<R: BufRead>(rd: &mut Reader<R>, cancel: &AtomicBool) -> Vec<FormatSel> {
    let mut kustom: Vec<(u32, String)> = Vec::new();
    let mut xfs: Vec<u32> = Vec::new();
    let mut di_xfs = false;
    let mut buf = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) || xfs.len() > 10_000 || kustom.len() > 10_000 {
            break;
        }
        buf.clear();
        match rd.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match lokal!(e) {
                "numFmt" => {
                    if let (Some(id), Some(kode)) = (atribut_xml(&e, "numFmtId").and_then(|s| s.parse().ok()), atribut_xml(&e, "formatCode")) {
                        kustom.push((id, kode));
                    }
                }
                "cellXfs" => di_xfs = true,
                "xf" if di_xfs => xfs.push(atribut_xml(&e, "numFmtId").and_then(|s| s.parse().ok()).unwrap_or(0)),
                _ => {}
            },
            Ok(Event::End(e)) if lokal!(e) == "cellXfs" => break,
            _ => {}
        }
    }
    xfs.iter().map(|id| format_sel(*id, kustom.iter().find(|(i, _)| i == id).map(|(_, k)| k.as_str()))).collect()
}

/// Nomor seri Excel (sistem 1900) sesuai format sel. Tanggal: serial di bawah 61 (sebelum 1 Maret 1900,
/// ada kekeliruan bawaan Excel) dan sistem 1904 tidak diterjemahkan (`None`). Jam: pecahan hari, `HH:MM:SS`.
fn serial_ke_teks(v: f64, f: FormatSel) -> Option<String> {
    if !v.is_finite() || v < 0.0 || v >= 2_958_466.0 {
        return None;
    }
    let detik = (v * 86400.0).round() as i64;
    let (hari, sisa) = (detik.div_euclid(86400), detik.rem_euclid(86400));
    if f == FormatSel::Durasi {
        return Some(format!("{}:{:02}:{:02}", detik / 3600, detik % 3600 / 60, detik % 60));
    }
    let jam = format!("{:02}:{:02}:{:02}", sisa / 3600, sisa % 3600 / 60, sisa % 60);
    if f == FormatSel::Jam {
        return Some(jam);
    }
    if v < 61.0 {
        return None;
    }
    // Hari sejak 1970-01-01 (serial 25569 = 1970-01-01), lalu sipil dari hari (Hinnant).
    let z = hari - 25569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    Some(if f == FormatSel::TanggalJam && sisa != 0 { format!("{y:04}-{m:02}-{d:02} {jam}") } else { format!("{y:04}-{m:02}-{d:02}") })
}

/// Angka paling banyak 15 digit signifikan (batas ketelitian Excel): `0.30000000000000004` jadi `0.3`.
fn angka_15_digit(mentah: &str) -> String {
    match mentah.trim().parse::<f64>() {
        Ok(v) if v.is_finite() => format!("{v:.14e}").parse::<f64>().map_or_else(|_| mentah.to_string(), |r| r.to_string()),
        _ => mentah.to_string(),
    }
}

/// Cari target relasi `rid` di `workbook.xml.rels`.
fn parse_relasi<R: BufRead>(rd: &mut Reader<R>, rid: &str, cancel: &AtomicBool) -> Option<String> {
    let mut buf = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        buf.clear();
        match rd.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => return None,
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if lokal!(e) == "Relationship" && atribut_xml(&e, "Id").as_deref() == Some(rid) => {
                return atribut_xml(&e, "Target");
            }
            _ => {}
        }
    }
}

/// `r:id` dari sheet pertama di `workbook.xml`.
fn parse_buku<R: BufRead>(rd: &mut Reader<R>, cancel: &AtomicBool) -> Option<String> {
    let mut buf = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        buf.clear();
        match rd.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => return None,
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if lokal!(e) == "sheet" => {
                return atribut_xml(&e, "id");
            }
            _ => {}
        }
    }
}

/// String bersama pada indeks yang dibutuhkan; berhenti setelah indeks terbesar.
fn parse_string_bersama<R: BufRead>(rd: &mut Reader<R>, perlu: &std::collections::BTreeSet<usize>, cancel: &AtomicBool) -> std::collections::BTreeMap<usize, String> {
    let mut hasil = std::collections::BTreeMap::new();
    let Some(&maks) = perlu.last() else { return hasil };
    let (mut idx, mut di_t, mut di_rph) = (0usize, false, 0u32);
    let mut teks = Tumpukan::baru(MAKS_SEL);
    let mut buf = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        buf.clear();
        let ev = match rd.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        match &ev {
            Event::Start(e) => match lokal!(e) {
                "si" => teks.kosongkan(),
                "t" => di_t = true,
                "rPh" => di_rph += 1,
                _ => {}
            },
            Event::End(e) => match lokal!(e) {
                "t" => di_t = false,
                "rPh" if di_rph > 0 => di_rph -= 1,
                "si" => {
                    if perlu.contains(&idx) {
                        hasil.insert(idx, std::mem::take(&mut teks.s));
                    }
                    teks.kosongkan();
                    idx += 1;
                    if idx > maks {
                        break;
                    }
                }
                _ => {}
            },
            ev if di_t && di_rph == 0 && perlu.contains(&idx) => teks_event(ev, &mut teks),
            _ => {}
        }
    }
    hasil
}

fn xlsx_dari<R: Read + Seek>(r: R, cancel: &AtomicBool) -> Preview {
    let Ok(mut z) = Zip::new(r) else {
        return meta("Dokumen xlsx rusak atau terkunci, isinya tidak bisa dibaca");
    };
    // Sheet pertama menurut workbook.xml dan relasinya; bila gagal, xl/worksheets/sheet1.xml.
    let jalur = dengan_bagian(&mut z, "xl/workbook.xml", MAKS_BAGIAN_KECIL, cancel, |rd, _| parse_buku(rd, cancel))
        .flatten()
        .and_then(|rid| dengan_bagian(&mut z, "xl/_rels/workbook.xml.rels", MAKS_BAGIAN_KECIL, cancel, |rd, _| parse_relasi(rd, &rid, cancel)).flatten())
        .map(|t| match t.strip_prefix('/') {
            Some(abs) => abs.to_string(),
            None => format!("xl/{t}"),
        })
        .unwrap_or_else(|| "xl/worksheets/sheet1.xml".to_string());
    let gaya = dengan_bagian(&mut z, "xl/styles.xml", MAKS_BAGIAN_KECIL, cancel, |rd, _| parse_gaya(rd, cancel)).unwrap_or_default();
    let Some((baris, terpotong)) = dengan_bagian(&mut z, &jalur, MAKS_BAGIAN_XML, cancel, |rd, habis| {
        let (b, t) = parse_sheet(rd, cancel);
        (b, t || habis.get())
    }) else {
        return meta("Dokumen xlsx tidak berisi sheet yang bisa dibaca");
    };
    let perlu: std::collections::BTreeSet<usize> = baris
        .iter()
        .flatten()
        .filter(|s| s.jenis == JenisSel::StringBersama)
        .filter_map(|s| s.nilai.trim().parse().ok())
        .collect();
    let bersama = if perlu.is_empty() {
        Default::default()
    } else {
        dengan_bagian(&mut z, "xl/sharedStrings.xml", MAKS_BAGIAN_STRING, cancel, |rd, _| parse_string_bersama(rd, &perlu, cancel)).unwrap_or_default()
    };
    let lebar = baris.iter().flatten().map(|s| s.kol + 1).max().unwrap_or(0);
    let mut rows = Vec::with_capacity(baris.len());
    for b in &baris {
        let mut row = vec![String::new(); lebar];
        for s in b {
            row[s.kol] = nilai_sel(s, &bersama, &gaya);
        }
        rows.push(row);
    }
    Preview::Sheet { rows, truncated: terpotong }
}

fn nilai_sel(s: &Sel, bersama: &std::collections::BTreeMap<usize, String>, gaya: &[FormatSel]) -> String {
    let mut t = match s.jenis {
        JenisSel::StringBersama => s.nilai.trim().parse::<usize>().ok().and_then(|i| bersama.get(&i).cloned()).unwrap_or_default(),
        JenisSel::Bool => match s.nilai.trim() {
            "1" => "BENAR".to_string(),
            "0" => "SALAH".to_string(),
            _ => s.nilai.clone(),
        },
        JenisSel::Angka => match gaya.get(s.gaya).copied().unwrap_or(FormatSel::Biasa) {
            FormatSel::Biasa => angka_15_digit(&s.nilai),
            f => s.nilai.trim().parse::<f64>().ok().and_then(|v| serial_ke_teks(v, f)).unwrap_or_else(|| angka_15_digit(&s.nilai)),
        },
        JenisSel::Galat | JenisSel::Teks | JenisSel::Inline => s.nilai.clone(),
    };
    potong_di_batas_karakter(&mut t, MAKS_SEL * 4);
    t
}

// ---------------------------------------------------------------------------------------------
// Gambar
// ---------------------------------------------------------------------------------------------

fn gambar(path: &Path, ext: &str, cancel: &AtomicBool) -> Preview {
    let Ok(f) = buka_file(path) else { return meta("File tidak bisa dibuka") };
    let dims = dimensi_dari(&mut BufReader::new(Terkendali::dibatasi(f, cancel, MAKS_BACA_EXIF)));
    let ex = if matches!(ext, "jpg" | "jpeg" | "png" | "webp") {
        buka_file(path).ok().and_then(|f| exif_dari(&mut BufReader::new(Terkendali::dibatasi(f, cancel, MAKS_BACA_EXIF)), ext))
    } else {
        None
    };
    Preview::Gambar { path: path.to_path_buf(), exif: info_gambar(dims, ex) }
}

/// Gabungkan ukuran header (diutamakan) dengan EXIF, lalu terapkan orientasi EXIF: orientasi 5-8 memutar
/// 90 derajat, jadi lebar dan tinggi yang dilaporkan ditukar (sesuai tampilan foto).
fn info_gambar(dims: Option<(u32, u32)>, ex: Option<(Exif, u32)>) -> Option<Exif> {
    let (mut e, orientasi) = ex.unwrap_or((Exif { width: None, height: None, taken: None, camera: None }, 1));
    if let Some((w, h)) = dims {
        e.width = Some(w);
        e.height = Some(h);
    }
    if (5..=8).contains(&orientasi) {
        std::mem::swap(&mut e.width, &mut e.height);
    }
    (e.width.is_some() || e.height.is_some() || e.taken.is_some() || e.camera.is_some()).then_some(e)
}

/// EXIF dari pembaca (paling banyak yang diberikan pembacanya) beserta nilai orientasi (1 bila tidak ada).
fn exif_dari<R: BufRead + Seek>(r: &mut R, ext: &str) -> Option<(Exif, u32)> {
    use exif::{In, Tag, Value};
    if !matches!(ext, "jpg" | "jpeg" | "png" | "webp") {
        return None;
    }
    let ex = exif::Reader::new().read_from_container(r).ok()?;
    let teks = |tag: Tag| -> Option<String> {
        let f = ex.get_field(tag, In::PRIMARY)?;
        if let Value::Ascii(v) = &f.value {
            let s = String::from_utf8_lossy(v.first()?).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string();
            (!s.is_empty()).then_some(s)
        } else {
            None
        }
    };
    let angka = |tag: Tag| ex.get_field(tag, In::PRIMARY).and_then(|f| f.value.get_uint(0));
    let positif = |tag: Tag| angka(tag).filter(|&n| n > 0);
    let tanggal = teks(Tag::DateTimeOriginal).or_else(|| teks(Tag::DateTimeDigitized)).and_then(|s| format_tanggal_exif(&s));
    let kamera = match (teks(Tag::Make), teks(Tag::Model)) {
        (Some(a), Some(b)) if b.to_lowercase().starts_with(&a.to_lowercase()) => Some(b),
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b),
    };
    let e = Exif {
        width: positif(Tag::PixelXDimension).or_else(|| positif(Tag::ImageWidth)),
        height: positif(Tag::PixelYDimension).or_else(|| positif(Tag::ImageLength)),
        taken: tanggal,
        camera: kamera,
    };
    Some((e, angka(Tag::Orientation).unwrap_or(1)))
}

/// `2023:05:01 10:20:30` jadi `2023-05-01 10:20:30`; bentuk lain (termasuk isian kosong) = `None`.
fn format_tanggal_exif(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let ok = b.len() == 19
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 | 13 | 16 => *c == b':',
            10 => *c == b' ',
            _ => c.is_ascii_digit(),
        });
    if !ok || s.starts_with("0000") {
        return None;
    }
    Some(format!("{}-{}-{} {}", &s[..4], &s[5..7], &s[8..10], &s[11..]))
}

/// Lebar dan tinggi dari byte awal gambar (png, gif, bmp, webp, jpeg); `None` bila tidak dikenali.
pub fn dimensi_gambar(bytes: &[u8]) -> Option<(u32, u32)> {
    dimensi_dari(&mut Cursor::new(bytes))
}

fn baca_n<R: Read, const N: usize>(r: &mut R) -> Option<[u8; N]> {
    let mut b = [0u8; N];
    r.read_exact(&mut b).ok()?;
    Some(b)
}

fn dimensi_dari<R: Read + Seek>(r: &mut R) -> Option<(u32, u32)> {
    let kepala: [u8; 12] = baca_n(r)?;
    let le32 = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let sah = |w: u32, h: u32| (w > 0 && h > 0).then_some((w, h));
    if kepala.starts_with(b"\x89PNG\r\n\x1a\n") {
        // Chunk pertama harus IHDR: panjang(4) "IHDR"(4) lebar(4) tinggi(4)
        let rest: [u8; 12] = baca_n(r)?;
        if &rest[..4] != b"IHDR" {
            return None;
        }
        return sah(u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]), u32::from_be_bytes([rest[8], rest[9], rest[10], rest[11]]));
    }
    if kepala.starts_with(b"GIF87a") || kepala.starts_with(b"GIF89a") {
        return sah(u32::from(u16::from_le_bytes([kepala[6], kepala[7]])), u32::from(u16::from_le_bytes([kepala[8], kepala[9]])));
    }
    if kepala.starts_with(b"BM") {
        // BITMAPFILEHEADER (14 byte) lalu DIB: ukuran header(4), lebar(4), tinggi(4, bertanda).
        let s: [u8; 14] = baca_n(r)?; // byte 12..26
        if le32(&s[2..6]) == 12 {
            // BITMAPCOREHEADER: lebar dan tinggi 16 bit
            return sah(u32::from(u16::from_le_bytes([s[6], s[7]])), u32::from(u16::from_le_bytes([s[8], s[9]])));
        }
        let w = i32::from_le_bytes([s[6], s[7], s[8], s[9]]);
        let h = i32::from_le_bytes([s[10], s[11], s[12], s[13]]);
        return sah(w.unsigned_abs(), h.unsigned_abs());
    }
    if kepala.starts_with(b"RIFF") && &kepala[8..12] == b"WEBP" {
        // byte 12..30 (webp lossless kecil bisa lebih pendek: kekurangan byte diisi nol)
        let mut c = [0u8; 18];
        let mut ada = Vec::with_capacity(18);
        r.take(18).read_to_end(&mut ada).ok()?;
        c[..ada.len()].copy_from_slice(&ada);
        let jenis = &c[..4];
        let perlu = match jenis {
            b"VP8L" => 13,
            _ => 18,
        };
        if ada.len() < perlu {
            return None; // terpotong: jangan menebak dari byte pengisi
        }
        return match jenis {
            b"VP8X" => {
                // 4 ukuran + 4 flag, lalu lebar-1 (24 bit) dan tinggi-1 (24 bit)
                let w = u32::from(c[12]) | u32::from(c[13]) << 8 | u32::from(c[14]) << 16;
                let h = u32::from(c[15]) | u32::from(c[16]) << 8 | u32::from(c[17]) << 16;
                sah(w + 1, h + 1)
            }
            b"VP8L" => {
                // sinyal 0x2F lalu 14 bit lebar-1 dan 14 bit tinggi-1
                if c[8] != 0x2F {
                    return None;
                }
                let bits = u32::from_le_bytes([c[9], c[10], c[11], c[12]]);
                sah((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1)
            }
            b"VP8 " => {
                // 3 byte tag bingkai, kode awal 9D 01 2A, lalu lebar/tinggi 14 bit
                if c[11..14] != [0x9D, 0x01, 0x2A] {
                    return None;
                }
                sah(u32::from(u16::from_le_bytes([c[14], c[15]]) & 0x3FFF), u32::from(u16::from_le_bytes([c[16], c[17]]) & 0x3FFF))
            }
            _ => None,
        };
    }
    if kepala.starts_with(&[0xFF, 0xD8]) {
        r.seek(SeekFrom::Start(2)).ok()?;
        for _ in 0..MAKS_SEGMEN_JPEG {
            // Cari penanda 0xFF xx (lewati isi pengisi 0xFF).
            let mut b = baca_n::<_, 1>(r)?[0];
            if b != 0xFF {
                return None;
            }
            while b == 0xFF {
                b = baca_n::<_, 1>(r)?[0];
            }
            match b {
                0x01 | 0xD0..=0xD8 => continue, // penanda tanpa isi
                0xD9 | 0xDA => return None,     // akhir gambar / awal data: SOF tidak ditemukan
                _ => {}
            }
            let panjang = u16::from_be_bytes(baca_n(r)?);
            if panjang < 2 {
                return None;
            }
            if matches!(b, 0xC0..=0xCF) && !matches!(b, 0xC4 | 0xC8 | 0xCC) {
                let d: [u8; 5] = baca_n(r)?; // presisi(1), tinggi(2), lebar(2)
                return sah(u32::from(u16::from_be_bytes([d[3], d[4]])), u32::from(u16::from_be_bytes([d[1], d[2]])));
            }
            r.seek(SeekFrom::Current(i64::from(panjang) - 2)).ok()?;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_dasar() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn ekor_utf8_terpotong_dibuang() {
        let s = "aé".as_bytes(); // 61 C3 A9
        assert_eq!(buang_ekor_utf8(&s[..2]), b"a");
        assert_eq!(buang_ekor_utf8(s), s);
        let e = "😀".as_bytes();
        for n in 1..4 {
            assert_eq!(buang_ekor_utf8(&e[..n]), b"");
        }
        assert_eq!(buang_ekor_utf8(e), e);
    }

    #[cfg(windows)]
    #[test]
    fn buka_file_menolak_perangkat_lewat_gettype() {
        // `NUL` bisa dibuka `File::open` tetapi bukan file disk: hanya cek `GetFileType` yang menolaknya.
        assert!(std::fs::File::open("NUL").is_ok());
        assert!(buka_file(Path::new("NUL")).is_err());
    }

    #[test]
    fn serial_tanggal() {
        assert_eq!(serial_ke_teks(25569.0, FormatSel::Tanggal).as_deref(), Some("1970-01-01"));
        assert_eq!(serial_ke_teks(45000.5, FormatSel::TanggalJam).as_deref(), Some("2023-03-15 12:00:00"));
        assert_eq!(serial_ke_teks(45000.5, FormatSel::Tanggal).as_deref(), Some("2023-03-15"));
        assert_eq!(serial_ke_teks(10.0, FormatSel::Tanggal), None);
        assert_eq!(serial_ke_teks(0.5, FormatSel::Jam).as_deref(), Some("12:00:00"));
    }
}
