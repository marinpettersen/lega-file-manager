//! Pemindai paralel (R-2, R-3, R-4, R-5).
//!
//! Penelusuran memakai `std::fs::read_dir` per folder yang dijadwalkan ke pool
//! rayon. Metadata (ukuran, atribut, waktu) diambil dari data `FindNextFileW`
//! lewat `DirEntry::metadata`, jadi tidak ada handle file yang dibuka per file.
//! Satu-satunya pengecualian adalah file >= 1 MiB: handle-nya dibuka untuk
//! membaca jumlah tautan dan file ID (dedup hardlink, R-3).
//!
//! Hasil per folder dikirim ke thread pemanggil, yang juga memanggil
//! `on_progress` (paling sering tiap 100 ms, plus satu panggilan akhir). Setelah
//! penelusuran selesai, arena dibangun satu thread secara BFS lalu ukuran
//! dijumlahkan dari bawah ke atas.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, Metadata, ReadDir};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::category::{Category, category_of};
use crate::tree::{Node, NodeId, Tree, Unreadable, WAKTU_TIDAK_DIKETAHUI};

/// Jarak minimum antar panggilan progres.
const INTERVAL_PROGRES: Duration = Duration::from_millis(100);
/// Hanya file sebesar ini ke atas yang diperiksa hardlink-nya (keputusan builder,
/// lihat DEV-LOG): hardlink yang lebih kecil dihitung per tautan.
pub const HARDLINK_MIN: u64 = 1024 * 1024;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
/// Pembatalan juga dicek di tengah folder besar setiap sekian entri.
const CEK_BATAL_TIAP: usize = 1024;

const KATEGORI: [Category; 6] = [
    Category::App,
    Category::Doc,
    Category::Media,
    Category::Arsip,
    Category::Kode,
    Category::Lainnya,
];

/// Status pemindaian untuk UI (R-5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanProgress {
    /// File yang sudah terhitung.
    pub files: u64,
    /// Byte yang sudah terhitung (sebelum dedup hardlink).
    pub bytes: u64,
    /// Folder yang sedang diproses.
    pub current: PathBuf,
    pub elapsed_ms: u64,
}

#[derive(Debug)]
pub enum ScanError {
    /// Dibatalkan lewat flag `cancel` (R-5).
    Cancelled,
    /// Folder akar tidak ada atau tidak bisa dibaca.
    RootUnreadable(io::Error),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::Cancelled => write!(f, "Pemindaian dibatalkan"),
            ScanError::RootUnreadable(e) => write!(f, "Folder tidak bisa dibaca: {}", alasan_tak_terbaca(e)),
        }
    }
}

impl std::error::Error for ScanError {}

enum Jenis {
    File,
    /// Folder dengan id daftar isinya.
    Dir(u32),
    Link { is_dir: bool },
}

struct Mentah {
    name: Box<str>,
    jenis: Jenis,
    size: u64,
    mtime: i64,
    created: i64,
    /// (nomor seri volume, file index) bila file punya lebih dari satu tautan.
    file_id: Option<(u32, u64)>,
}

struct Daftar {
    id: u32,
    entries: Vec<Mentah>,
    error: Option<Unreadable>,
}

struct Bersama<'a> {
    cancel: &'a AtomicBool,
    next_id: AtomicU32,
    files: AtomicU64,
    bytes: AtomicU64,
    current: Mutex<PathBuf>,
}

/// Pindai `root` secara paralel dan kembalikan pohonnya.
///
/// `on_progress` dipanggil dari thread pemanggil: sekali di awal, paling sering
/// tiap 100 ms selama berjalan, dan sekali di akhir. Bila `cancel` bernilai
/// `true` (juga bila diset dari dalam `on_progress`), hasilnya
/// `Err(ScanError::Cancelled)`.
pub fn scan(root: &Path, on_progress: &dyn Fn(&ScanProgress), cancel: &AtomicBool) -> Result<Tree, ScanError> {
    let t0 = Instant::now();
    let root_path = std::path::absolute(root).map_err(ScanError::RootUnreadable)?;
    let vroot = verbatim(&root_path);
    let root_md = fs::metadata(&vroot).map_err(ScanError::RootUnreadable)?;
    let rd = fs::read_dir(&vroot).map_err(ScanError::RootUnreadable)?;

    let bersama = Bersama {
        cancel,
        next_id: AtomicU32::new(1),
        files: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        current: Mutex::new(vroot.clone()),
    };
    let progres = || ScanProgress {
        files: bersama.files.load(Ordering::Relaxed),
        bytes: bersama.bytes.load(Ordering::Relaxed),
        current: biasa(&bersama.current.lock().map(|g| g.clone()).unwrap_or_default()),
        elapsed_ms: t0.elapsed().as_millis() as u64,
    };

    let mut daftar: Vec<Option<Daftar>> = Vec::new();
    let (tx, rx) = mpsc::channel::<Daftar>();
    std::thread::scope(|ts| {
        let b = &bersama;
        let vroot = vroot.clone();
        ts.spawn(move || {
            let tx = tx;
            rayon::scope(|s| telusuri(s, b, &tx, 0, vroot, Some(rd)));
        });

        on_progress(&progres());
        let mut terakhir = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(d) => {
                    let i = d.id as usize;
                    if daftar.len() <= i {
                        daftar.resize_with(i + 1, || None);
                    }
                    daftar[i] = Some(d);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if terakhir.elapsed() >= INTERVAL_PROGRES {
                on_progress(&progres());
                terakhir = Instant::now();
            }
        }
    });
    on_progress(&progres());
    if cancel.load(Ordering::Relaxed) {
        return Err(ScanError::Cancelled);
    }
    // Akar yang hilang di tengah jalan (drive dicabut) membuat hasilnya sebagian. Itu kegagalan, supaya hasil lama
    // tidak digantikan (R-5).
    fs::metadata(&vroot).and_then(|_| fs::read_dir(&vroot)).map_err(ScanError::RootUnreadable)?;

    let root_name: Box<str> = match root_path.file_name() {
        Some(n) => n.to_string_lossy().into(),
        None => root_path.to_string_lossy().into(),
    };
    let (mtime, created) = waktu(&root_md);
    let akar = Node {
        name: root_name,
        parent: None,
        is_dir: true,
        size: 0,
        files: 0,
        mtime,
        created,
        category: Category::Lainnya,
        link: false,
        unreadable: false,
    };
    let (nodes, mut unreadable) = bangun(akar, daftar);
    unreadable.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Tree::from_nodes(root_path, nodes, unreadable))
}

/// Baca satu folder, jadwalkan subfolder ke pool, kirim daftar isinya.
fn telusuri<'s>(
    s: &rayon::Scope<'s>,
    b: &'s Bersama<'s>,
    tx: &'s Sender<Daftar>,
    id: u32,
    path: PathBuf,
    rd: Option<ReadDir>,
) {
    if b.cancel.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut g) = b.current.try_lock() {
        g.clone_from(&path);
    }
    let mut d = Daftar { id, entries: Vec::new(), error: None };
    let rd = match rd {
        Some(rd) => Ok(rd),
        None => fs::read_dir(&path),
    };
    match rd {
        Err(e) => d.error = Some(tak_terbaca(&path, &e)),
        Ok(rd) => {
            let (mut nf, mut nb) = (0u64, 0u64);
            for (i, ent) in rd.enumerate() {
                if i % CEK_BATAL_TIAP == CEK_BATAL_TIAP - 1 && b.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let ent = match ent {
                    Ok(e) => e,
                    Err(e) => {
                        // Isi folder terbaca sebagian: catat dan berhenti di folder ini.
                        d.error = Some(tak_terbaca(&path, &e));
                        break;
                    }
                };
                let md = match ent.metadata() {
                    Ok(m) => m,
                    Err(e) => {
                        d.error.get_or_insert_with(|| tak_terbaca(&ent.path(), &e));
                        continue;
                    }
                };
                let name: Box<str> = ent.file_name().to_string_lossy().into();
                let (mtime, created) = waktu(&md);
                let attrs = atribut(&md);
                let mut m = Mentah { name, jenis: Jenis::File, size: 0, mtime, created, file_id: None };
                // Di Windows `is_symlink()` hanya benar untuk tag reparse name surrogate
                // (symlink, junction, mount point, bit 0x20000000), dibaca dari
                // `dwReserved0` data FindNextFileW tanpa membuka handle. Reparse point
                // lain (placeholder cloud OneDrive, dedup, WCI, AppExecLink) bukan
                // tautan: file dihitung lewat `ukuran_lokal`, folder ditelusuri.
                if md.file_type().is_symlink() {
                    // R-2: tautan tidak diikuti, dicatat berukuran 0.
                    let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0 || md.is_dir();
                    m.jenis = Jenis::Link { is_dir };
                } else if md.is_dir() {
                    let cid = b.next_id.fetch_add(1, Ordering::Relaxed);
                    m.jenis = Jenis::Dir(cid);
                    let cpath = ent.path();
                    s.spawn(move |s| telusuri(s, b, tx, cid, cpath, None));
                } else {
                    m.size = ukuran_lokal(attrs, md.len());
                    if m.size >= HARDLINK_MIN {
                        m.file_id = id_hardlink(&ent.path());
                    }
                    nf += 1;
                    nb += m.size;
                }
                d.entries.push(m);
            }
            b.files.fetch_add(nf, Ordering::Relaxed);
            b.bytes.fetch_add(nb, Ordering::Relaxed);
        }
    }
    let _ = tx.send(d);
}

/// Bangun arena secara BFS (induk selalu ber-id lebih kecil dari anaknya), lalu
/// jumlahkan ukuran, jumlah file, dan byte per kategori dari bawah ke atas.
fn bangun(akar: Node, mut daftar: Vec<Option<Daftar>>) -> (Vec<Node>, Vec<Unreadable>) {
    let mut nodes = vec![akar];
    let mut unreadable = Vec::new();
    let mut antre: Vec<(u32, u32)> = vec![(0, 0)];
    let mut terlihat: HashSet<(u32, u64)> = HashSet::new();
    let mut kepala = 0;
    while kepala < antre.len() {
        let (nid, lid) = antre[kepala];
        kepala += 1;
        let Some(d) = daftar.get_mut(lid as usize).and_then(Option::take) else {
            continue;
        };
        if let Some(u) = d.error {
            nodes[nid as usize].unreadable = true;
            unreadable.push(u);
        }
        nodes.reserve(d.entries.len());
        for m in d.entries {
            let id = nodes.len() as u32;
            let (is_dir, link, size, files, category) = match m.jenis {
                Jenis::File => {
                    let mut size = m.size;
                    if let Some(fid) = m.file_id
                        && !terlihat.insert(fid)
                    {
                        size = 0; // R-3: tautan berikutnya ke file yang sama
                    }
                    (false, false, size, 1, category_of(&m.name))
                }
                Jenis::Dir(lid) => {
                    antre.push((id, lid));
                    (true, false, 0, 0, Category::Lainnya)
                }
                Jenis::Link { is_dir } => {
                    let cat = if is_dir { Category::Lainnya } else { category_of(&m.name) };
                    (is_dir, true, 0, 0, cat)
                }
            };
            nodes.push(Node {
                name: m.name,
                parent: Some(NodeId(nid)),
                is_dir,
                size,
                files,
                mtime: m.mtime,
                created: m.created,
                category,
                link,
                unreadable: false,
            });
        }
    }
    drop(daftar);

    let mut byte_kat = vec![[0u64; 6]; nodes.len()];
    for i in (1..nodes.len()).rev() {
        let p = nodes[i].parent.expect("non-akar punya induk").idx();
        let (size, files) = (nodes[i].size, nodes[i].files);
        if nodes[i].is_dir && !nodes[i].link {
            nodes[i].category = dominan(&byte_kat[i]);
            let k = byte_kat[i];
            for (t, v) in byte_kat[p].iter_mut().zip(k) {
                *t += v;
            }
        } else if !nodes[i].link {
            byte_kat[p][nodes[i].category as usize] += size;
        }
        nodes[p].size += size;
        nodes[p].files += files;
    }
    nodes[0].category = dominan(&byte_kat[0]);
    (nodes, unreadable)
}

/// Ukuran yang dihitung untuk sebuah file dari atribut listing-nya (R-3).
///
/// Placeholder cloud yang hanya ada online (`RECALL_ON_DATA_ACCESS`,
/// `RECALL_ON_OPEN`, atau `OFFLINE`) tidak memakai ruang lokal, jadi 0. File
/// yang sudah terunduh tidak punya bit itu dan tetap dihitung ukuran logisnya.
/// Folder hanya-online tetap ditelusuri (listing tidak mengunduh isinya).
pub fn ukuran_lokal(attrs: u32, len: u64) -> u64 {
    const HANYA_ONLINE: u32 =
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE;
    if attrs & HANYA_ONLINE != 0 { 0 } else { len }
}

/// Placeholder cloud yang hanya ada online: membacanya akan mengunduh isinya.
pub(crate) fn hanya_online(attrs: u32) -> bool {
    attrs & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE) != 0
}

/// Kategori dengan byte terbanyak; seri dimenangkan urutan enum; kosong = Lainnya.
fn dominan(b: &[u64; 6]) -> Category {
    let mut best = Category::Lainnya;
    let mut max = 0;
    for (i, &v) in b.iter().enumerate() {
        if v > max {
            max = v;
            best = KATEGORI[i];
        }
    }
    best
}

fn tak_terbaca(path: &Path, e: &io::Error) -> Unreadable {
    Unreadable { path: biasa(path), reason: alasan_tak_terbaca(e) }
}

/// Alasan dalam Bahasa Indonesia untuk daftar "Tidak bisa dibaca" (R-4).
/// Teks galat OS tidak pernah dipakai (bisa berbahasa Inggris): kode yang tidak
/// dikenal menjadi "Tidak bisa dibaca (kode N)".
pub fn alasan_tak_terbaca(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(5) => return "Akses ditolak".into(),           // ERROR_ACCESS_DENIED
        Some(32) | Some(33) => return "Sedang dipakai".into(), // sharing / lock violation
        _ => {}
    }
    match (e.kind(), e.raw_os_error()) {
        (io::ErrorKind::PermissionDenied, _) => "Akses ditolak".into(),
        (io::ErrorKind::NotFound, _) => "Tidak ditemukan".into(),
        (_, Some(kode)) => format!("Tidak bisa dibaca (kode {kode})"),
        (_, None) => "Tidak bisa dibaca".into(),
    }
}

/// `C:\a` -> `\\?\C:\a`, `\\srv\share` -> `\\?\UNC\srv\share` (lolos MAX_PATH).
fn verbatim(p: &Path) -> PathBuf {
    if !cfg!(windows) {
        return p.to_path_buf();
    }
    let s = p.as_os_str().to_string_lossy();
    if s.starts_with(r"\\?\") || s.starts_with(r"\\.\") {
        return p.to_path_buf();
    }
    if s.starts_with(r"\\") {
        // UNC: hanya bila path UTF-8 utuh, agar nama tidak rusak oleh konversi lossy.
        return match p.to_str().and_then(|s| s.strip_prefix(r"\\")) {
            Some(rest) => PathBuf::from(format!(r"\\?\UNC\{rest}")),
            None => p.to_path_buf(),
        };
    }
    let mut o = OsString::from(r"\\?\");
    o.push(p.as_os_str());
    PathBuf::from(o)
}

/// Kebalikan [`verbatim`]: path seperti yang dilihat pengguna.
fn biasa(p: &Path) -> PathBuf {
    let Some(s) = p.to_str() else { return p.to_path_buf() };
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

#[cfg(windows)]
pub(crate) fn atribut(md: &Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes()
}

#[cfg(not(windows))]
pub(crate) fn atribut(_md: &Metadata) -> u32 {
    0
}

/// (mtime, created) dalam detik Unix; `i64::MIN` bila tidak diketahui.
#[cfg(windows)]
pub(crate) fn waktu(md: &Metadata) -> (i64, i64) {
    use std::os::windows::fs::MetadataExt;
    fn unix(ft: u64) -> i64 {
        if ft == 0 {
            WAKTU_TIDAK_DIKETAHUI
        } else {
            (ft / 10_000_000) as i64 - 11_644_473_600
        }
    }
    (unix(md.last_write_time()), unix(md.creation_time()))
}

#[cfg(not(windows))]
pub(crate) fn waktu(md: &Metadata) -> (i64, i64) {
    fn unix(t: io::Result<std::time::SystemTime>) -> i64 {
        t.ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(WAKTU_TIDAK_DIKETAHUI, |d| d.as_secs() as i64)
    }
    (unix(md.modified()), unix(md.created()))
}

/// Identitas fisik file: (nomor seri volume, file ID), TANPA mengikuti tautan akhir (`FILE_FLAG_OPEN_REPARSE_POINT`):
/// untuk symlink/junction yang menjadi path itu sendiri, yang diukur adalah tautannya, bukan targetnya. Pilihan teraman untuk
/// R-17: menghapus tautan tidak pernah menghapus target, dan tautan tidak bisa menyamar jadi salinan. Dua path dengan identitas yang sama
/// adalah file yang sama (hardlink, `subst`, drive terpetakan, share admin, junction di leluhur). `None` bila tidak
/// terbaca atau file ID tidak bisa dipercaya (indeks 0: sebagian filesystem jaringan tidak memberi ID nyata); pemanggil
/// yang menghapus harus gagal tertutup pada `None`.
pub fn identitas_file(path: &Path) -> Option<(u32, u64)> {
    rincian_file(path).id
}

/// Identitas fisik dan panjang file di disk, dibaca dari satu pegangan. `panjang` `None` = file tidak bisa dibuka;
/// `id` `None` dengan `panjang` terisi = terbuka, tetapi filesystem-nya tidak memberi file ID yang bisa dipercaya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IdentitasFile {
    pub id: Option<(u32, u64)>,
    pub panjang: Option<u64>,
}

/// Seperti [`identitas_file`], beserta panjang file di disk.
pub fn rincian_file(path: &Path) -> IdentitasFile {
    baca_rincian(path).unwrap_or_default()
}

#[cfg(windows)]
fn baca_rincian(path: &Path) -> Option<IdentitasFile> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let f = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_ALL)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: handle valid selama `f` hidup; `info` adalah buffer keluaran milik kita.
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info) }.ok()?;
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Some(IdentitasFile {
        id: (index != 0 && info.dwVolumeSerialNumber != 0).then_some((info.dwVolumeSerialNumber, index)),
        panjang: Some((u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow)),
    })
}

#[cfg(not(windows))]
fn baca_rincian(path: &Path) -> Option<IdentitasFile> {
    use std::os::unix::fs::MetadataExt;
    let md = fs::symlink_metadata(path).ok()?;
    Some(IdentitasFile { id: Some((md.dev() as u32, md.ino())), panjang: Some(md.len()) })
}

/// File ID bila file punya lebih dari satu tautan (hardlink), selain itu `None`.
#[cfg(windows)]
fn id_hardlink(path: &Path) -> Option<(u32, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
    let f = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_ALL)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: handle valid selama `f` hidup; `info` adalah buffer keluaran milik kita.
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info) }.ok()?;
    (info.nNumberOfLinks > 1).then(|| {
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        (info.dwVolumeSerialNumber, index)
    })
}

#[cfg(not(windows))]
fn id_hardlink(path: &Path) -> Option<(u32, u64)> {
    use std::os::unix::fs::MetadataExt;
    let md = fs::symlink_metadata(path).ok()?;
    (md.nlink() > 1).then(|| (md.dev() as u32, md.ino()))
}

