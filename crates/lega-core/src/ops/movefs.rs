//! Pindah item ke folder tujuan (R-23 sampai R-27, R-33, R-34).
//!
//! Urutan `move_items`: normalisasi seleksi, tujuan diperiksa (terlindungi, di dalam item,
//! nama folder baru sah; R-12/R-23), sumber diperiksa (terlindungi, `restat`), gerbang
//! ruang (R-26), `Journal::begin` (gagal = tidak menyentuh apa pun), baru mengerjakan per
//! item, lalu `Journal::finish` (gagal = hasil tetap dikembalikan, `journal_error`).
//!
//! Cara memindah per item (R-24):
//! - **Satu volume** (nomor seri volume sama): `MoveFileExW` tanpa menimpa. Bila Windows
//!   menjawab "bukan perangkat yang sama" (17), jatuh ke jalur salin.
//! - **Beda volume:** salin ke nama sementara `.<nama>.lega-sementara` di folder tujuan,
//!   hash blake3 kedua sisi (folder: per file, rekursif; ukuran ikut dibandingkan), ganti
//!   nama sementara ke nama akhir tanpa menimpa, dan **hanya setelah hash cocok** hapus
//!   sumbernya. Hash beda atau salinan gagal: hanya salinan sementara yang dibersihkan,
//!   sumber tidak disentuh. Ini satu-satunya hapus permanen di luar R-31 yang diizinkan
//!   (R-24); penghapusannya tidak pernah masuk ke tautan.
//! - **Tautan** (symlink, junction: reparse point name-surrogate, aturan yang sama dengan
//!   pemindai) tidak pernah diikuti. File cloud yang sudah terunduh disalin biasa;
//!   placeholder yang hanya ada online tidak dibaca (akan mengunduh) dan tetap di sumber. Di dalam folder
//!   yang disalin antar drive, tautan *tidak disalin dan tidak dihapus*: tetap di lokasi
//!   asal (sehingga folder asal baru terhapus kalau tidak ada tautan) dan dilaporkan
//!   sebagai item dilewati. Item terpilih yang berupa tautan tidak disalin antar drive.
//!
//! Sumber dihapus hanya untuk file yang tercatat saat verifikasi dan belum berubah
//! (ukuran + waktu ubah); yang baru atau berubah dibiarkan dan dilaporkan.
//! Aliran data alternatif (ADS), atribut selain read-only, dan waktu pembuatan tidak
//! dibawa saat menyalin antar volume.
//!
//! Tidak ada yang pernah ditimpa: bentrok nama diberi akhiran ` (2)`, ` (3)`, ... (R-25).

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;

use super::delete::{Hitung, catat_pulih, hapus_file, hapus_pohon, idx_relevan, item_rencana, platform, saring, selesaikan};
use super::{OpError, OpReport, SkipReason, Target, ada, alasan_io, dengan_akhiran, drive_root, is_dir_attr, kanonik_induk, kunci, normalize_selection, rel_under, restat};
use crate::scan::{atribut, hanya_online};
use crate::journal::{Journal, OpEntry, OpKind, OpStatus};
use crate::protect::{ProtectCtx, is_protected};

/// Kecepatan salin untuk perkiraan waktu (R-26): 60 MB/s.
const BYTE_PER_DETIK: u64 = 60 * 1024 * 1024;
const BUF: usize = 1 << 20;
const BATAL: &str = "Dibatalkan";
const INTERVAL_PROGRES: Duration = Duration::from_millis(100);

/// Tujuan pindah (R-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dest {
    /// Folder yang sudah ada.
    Existing(PathBuf),
    /// Folder baru `name` di dalam `parent`. Dibuat di `move_items`, sesudah `begin`.
    New { parent: PathBuf, name: String },
}

impl Dest {
    /// Path folder tujuan akhir.
    pub fn dir(&self) -> PathBuf {
        match self {
            Dest::Existing(p) => p.clone(),
            Dest::New { parent, name } => parent.join(name),
        }
    }

    /// Folder terdekat yang sudah ada (untuk ukuran ruang dan volume).
    fn akar(&self) -> &Path {
        match self {
            Dest::Existing(p) => p,
            Dest::New { parent, .. } => parent,
        }
    }
}

/// Rencana pindah untuk dialog (R-26).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MovePlan {
    pub dest_dir: PathBuf,
    /// Item yang cukup di-rename (satu volume).
    pub instant: u32,
    /// Item yang harus disalin (beda volume).
    pub copy: u32,
    pub copy_bytes: u64,
    /// Perkiraan detik menyalin, dengan 60 MB/s.
    pub est_secs: u64,
    /// Ruang kosong di tujuan cukup untuk `copy_bytes` ditambah margin. `None` = tidak bisa
    /// dibaca (UI: "Tidak tersedia"); `move_items` menolak pindah antar drive bila `None`.
    /// Tanpa salinan (semua rename) selalu `Some(true)`.
    pub space_ok: Option<bool>,
    /// Alasan (Indonesia) tombol Pindahkan harus nonaktif; `None` = boleh.
    pub blocked: Option<String>,
    /// Folder tujuan sudah ada: untuk "folder baru", item akan ditambahkan ke folder itu.
    pub dest_exists: bool,
}

/// Opsi pindah.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveOpts {
    /// Uji: selalu salin-verifikasi-hapus, walau satu volume (drive berbeda tidak ada di mesin uji).
    pub force_copy: bool,
    /// Uji (`test-hooks`): rusakkan satu byte salinan sebelum verifikasi.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub rusak_salinan: bool,
    /// Uji (`test-hooks`): dipanggil dengan path sumber setelah verifikasi dan sebelum sumber dihapus.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub sesudah_verifikasi: Option<fn(&Path)>,
    /// Uji (`test-hooks`): ganti hasil pembacaan ruang kosong tujuan (`Some(None)` = tak terbaca).
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub paksa_ruang: Option<Option<u64>>,
}

/// Cukupkah `free` untuk menyalin `need` byte? Salinan butuh `need` ditambah margin
/// max(1 MiB, 1%). `need == 0` (semua rename) selalu cukup.
pub fn space_ok(free: u64, need: u64) -> bool {
    need == 0 || free >= need.saturating_add(super::delete::margin_kapasitas(need))
}

/// `dir\name`, atau `dir\name (2)`, `(3)`, ... bila terisi; akhiran sebelum ekstensi
/// (`a (2).txt`). `None` bila semua 10.000 nama pertama terpakai. Tidak menyentuh apa pun.
pub fn unique_name(dir: &Path, name: &str) -> Option<PathBuf> {
    nama_bebas(dir, name, false, &HashSet::new())
}

/// Seperti `unique_name`, untuk folder: akhiran di ujung (`v1.2 release (2)`).
pub fn unique_name_folder(dir: &Path, name: &str) -> Option<PathBuf> {
    nama_bebas(dir, name, true, &HashSet::new())
}

fn nama_bebas(dir: &Path, name: &str, folder: bool, diambil: &HashSet<Vec<String>>) -> Option<PathBuf> {
    let dasar = dir.join(name);
    (1..=10_000).map(|n| dengan_akhiran(&dasar, n, folder)).find(|p| !ada(p) && !diambil.contains(&kunci(p)))
}

// ---------------------------------------------------------------------------------------
// Validasi nama dan rencana
// ---------------------------------------------------------------------------------------

/// Nama folder baru yang sah di Windows, atau alasan penolakan (Indonesia).
fn cek_nama_folder(name: &str) -> Result<(), String> {
    const RESERVED: &[&str] = &["con", "prn", "aux", "nul"];
    if name.trim().is_empty() {
        return Err("Nama folder baru belum diisi".into());
    }
    if name.encode_utf16().count() > 255 {
        return Err("Nama folder baru terlalu panjang".into());
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (*c as u32) < 32) {
        return Err(format!("Nama folder tidak boleh memuat \"{c}\""));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("Nama folder tidak boleh diakhiri titik atau spasi".into());
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_lowercase();
    let com_lpt = |p: &str| stem.strip_prefix(p).is_some_and(|d| d.len() == 1 && matches!(d.as_bytes()[0], b'1'..=b'9'));
    if RESERVED.contains(&stem.as_str()) || com_lpt("com") || com_lpt("lpt") {
        return Err(format!("\"{name}\" adalah nama yang dicadangkan Windows"));
    }
    Ok(())
}

/// Alasan tujuan tidak boleh dipakai, atau `None`. Murni terhadap `norm` (tanpa restat).
fn blokir(norm: &[Target], dest: &Dest, ctx: &ProtectCtx) -> Option<String> {
    if let Dest::New { name, .. } = dest
        && let Err(a) = cek_nama_folder(name)
    {
        return Some(a);
    }
    let dir = dest.dir();
    if !dir.is_absolute() || dir.components().any(|c| matches!(c, Component::CurDir | Component::ParentDir)) {
        return Some("Path folder tujuan tidak valid".into());
    }
    match fs::metadata(dest.akar()) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Some("Tujuan bukan folder".into()),
        Err(_) => {
            return Some(match dest {
                Dest::Existing(_) => "Folder tujuan tidak ditemukan".into(),
                Dest::New { .. } => "Folder induk untuk folder baru tidak ditemukan".into(),
            });
        }
    }
    if matches!(dest, Dest::New { .. }) && fs::metadata(&dir).is_ok_and(|m| !m.is_dir()) {
        return Some("Sudah ada berkas dengan nama itu di tujuan".into());
    }
    // Bentuk leksikal DAN bentuk nyata (menembus junction/symlink, termasuk tujuan itu sendiri);
    // canonicalize gagal = hanya leksikal, tidak pernah membuka perlindungan.
    let mut kandidat: Vec<PathBuf> = vec![dir.clone()];
    kandidat.extend(match dest {
        Dest::Existing(p) => fs::canonicalize(p).ok(),
        Dest::New { parent, name } => fs::canonicalize(parent).ok().map(|c| c.join(name)),
    });
    kandidat.extend(fs::canonicalize(&dir).ok());
    if kandidat.iter().any(|d| is_protected(d, ctx)) {
        return Some("Folder tujuan termasuk area terlindungi".into());
    }
    for t in norm {
        let item_k = kanonik_induk(&t.path);
        let item_paths: Vec<&Path> = std::iter::once(t.path.as_path()).chain(item_k.as_deref()).collect();
        for d in &kandidat {
            for it in &item_paths {
                if kunci(d) == kunci(it) || rel_under(d, it).is_some() {
                    return Some(format!("Folder tujuan berada di dalam item yang dipindahkan ({})", t.path.display()));
                }
            }
        }
    }
    None
}

/// Item yang induknya sudah folder tujuan tidak perlu dipindah.
fn sudah_di_tujuan(t: &Target, dir: &Path) -> bool {
    t.path.parent().is_some_and(|p| kunci(p) == kunci(dir))
}

fn sama_volume(a: Option<u32>, b: Option<u32>) -> bool {
    matches!((a, b), (Some(x), Some(y)) if x == y)
}

fn ruang_bebas(akar: &Path, _opts: &MoveOpts) -> Option<u64> {
    #[cfg(feature = "test-hooks")]
    if let Some(o) = _opts.paksa_ruang {
        return o;
    }
    // Path > 260 karakter tidak diterima API ruang kosong: cadangan = root drive.
    platform::free_space(akar).or_else(|| drive_root(akar).and_then(|r| platform::free_space(&r)))
}

/// Hitung instan/salin dan ruang untuk `t` (sudah disaring). Ruang: `Some(true)` bila tak
/// ada salinan, `None` bila perlu salin tetapi ruang kosong tidak terbaca.
fn hitung(t: &[Target], dest: &Dest, opts: &MoveOpts) -> (u32, u32, u64, Option<bool>) {
    let dest_vol = volume_serial(dest.akar(), true);
    let (mut instant, mut copy, mut bytes) = (0u32, 0u32, 0u64);
    for x in t {
        if !opts.force_copy && sama_volume(volume_serial(&x.path, false), dest_vol) {
            instant += 1;
        } else {
            copy += 1;
            bytes = bytes.saturating_add(x.size);
        }
    }
    let ok = if copy == 0 { Some(true) } else { ruang_bebas(dest.akar(), opts).map(|free| space_ok(free, bytes)) };
    (instant, copy, bytes, ok)
}

/// Rencana untuk dialog (R-26): jumlah instan/salin, perkiraan waktu, ruang, dan alasan
/// pemblokiran (R-23, R-12). Tidak menyentuh disk selain membaca.
pub fn plan_move(t: &[Target], dest: &Dest, ctx: &ProtectCtx) -> MovePlan {
    let norm = normalize_selection(t.to_vec());
    let dir = dest.dir();
    let blocked = blokir(&norm, dest, ctx);
    let ada_item: Vec<Target> = norm.into_iter().filter(|x| !sudah_di_tujuan(x, &dir)).collect();
    let (instant, copy, copy_bytes, space) = if blocked.is_some() { (0, 0, 0, None) } else { hitung(&ada_item, dest, &MoveOpts::default()) };
    let dest_exists = fs::metadata(&dir).is_ok_and(|m| m.is_dir());
    MovePlan { dest_exists, dest_dir: dir, instant, copy, copy_bytes, est_secs: copy_bytes.div_ceil(BYTE_PER_DETIK), space_ok: space, blocked }
}

// ---------------------------------------------------------------------------------------
// Volume
// ---------------------------------------------------------------------------------------

/// Nomor seri volume tempat `p` berada. `ikuti_tautan = false`: untuk tautan, volume
/// tautan itu sendiri (bukan targetnya). `None` bila tidak terbaca (dianggap beda volume:
/// jalur salin, yang aman).
#[cfg(windows)]
fn volume_serial(p: &Path, ikuti_tautan: bool) -> Option<u32> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if !ikuti_tautan {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    let f = fs::OpenOptions::new().access_mode(0).share_mode(0x7).custom_flags(flags).open(p).ok()?;
    let mut serial = 0u32;
    // SAFETY: handle valid selama `f` hidup; hanya parameter seri yang diminta.
    unsafe { GetVolumeInformationByHandleW(HANDLE(f.as_raw_handle()), None, Some(&mut serial), None, None, None) }.ok()?;
    Some(serial)
}

#[cfg(not(windows))]
fn volume_serial(_p: &Path, _ikuti_tautan: bool) -> Option<u32> {
    None
}

// ---------------------------------------------------------------------------------------
// Progres, pembatalan
// ---------------------------------------------------------------------------------------

struct Progres<'a> {
    cb: &'a dyn Fn(u64, u64),
    done: u64,
    total: u64,
    last: Option<Instant>,
}

impl Progres<'_> {
    fn tambah(&mut self, n: u64) {
        self.done = self.done.saturating_add(n);
        self.emit(false);
    }

    /// Paling sering tiap 100 ms; panggilan pertama langsung; `paksa` = panggilan akhir.
    fn emit(&mut self, paksa: bool) {
        let now = Instant::now();
        if paksa || self.last.is_none_or(|l| now.duration_since(l) >= INTERVAL_PROGRES) {
            self.last = Some(now);
            (self.cb)(self.done.min(self.total), self.total);
        }
    }
}

struct Kerja<'a> {
    cancel: &'a AtomicBool,
    prog: Progres<'a>,
    buf: Vec<u8>,
}

impl Kerja<'_> {
    fn batal(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

fn gagal_batal() -> SkipReason {
    SkipReason::Gagal(BATAL.into())
}

fn is_batal(r: &SkipReason) -> bool {
    matches!(r, SkipReason::Gagal(s) if s == BATAL)
}

/// Kegagalan satu item, beserta hal yang tersisa (mis. salinan sementara yang tak terhapus).
struct Kegagalan {
    alasan: SkipReason,
    catatan: Vec<(PathBuf, SkipReason)>,
}

impl From<SkipReason> for Kegagalan {
    fn from(alasan: SkipReason) -> Self {
        Kegagalan { alasan, catatan: vec![] }
    }
}

/// Error di sisi tujuan: path yang hilang berarti folder tujuan, bukan sumber.
fn alasan_tujuan(e: &io::Error) -> SkipReason {
    match e.raw_os_error() {
        Some(2) | Some(3) => SkipReason::Gagal("Folder tujuan tidak ditemukan".into()),
        _ => alasan_io(e),
    }
}

/// Tautan sungguhan (name-surrogate: symlink, junction), aturan yang sama dengan pemindai.
/// Reparse point lain (placeholder cloud, dedup) bukan tautan.
fn tautan(md: &Metadata) -> bool {
    md.file_type().is_symlink()
}

/// Item yang tidak ikut disalin: tautan, atau file yang hanya ada online (membacanya akan
/// mengunduh). Alasannya sekaligus teks laporan.
fn dilewati(md: &Metadata) -> Option<SkipReason> {
    if tautan(md) {
        Some(SkipReason::Gagal("Tautan tidak ikut dipindahkan, tetap di lokasi asal".into()))
    } else if !md.is_dir() && hanya_online(atribut(md)) {
        Some(SkipReason::Gagal("Hanya tersimpan online".into()))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------------------
// Salin, hash, hapus sumber
// ---------------------------------------------------------------------------------------

/// Salin satu file (potongan 1 MiB); mtime disamakan (`set_modified`), lalu atribut read-only.
fn salin_file(src: &Path, dst: &Path, k: &mut Kerja<'_>) -> Result<(), SkipReason> {
    let io = |e: io::Error| alasan_io(&e);
    let tuj = |e: io::Error| alasan_tujuan(&e);
    let md = fs::symlink_metadata(src).map_err(io)?;
    let mut r = File::open(src).map_err(io)?;
    let mut w = fs::OpenOptions::new().write(true).create_new(true).open(dst).map_err(tuj)?;
    loop {
        if k.batal() {
            return Err(gagal_batal());
        }
        let n = r.read(&mut k.buf).map_err(io)?;
        if n == 0 {
            break;
        }
        w.write_all(&k.buf[..n]).map_err(tuj)?;
        k.prog.tambah(n as u64);
    }
    if let Ok(m) = md.modified() {
        w.set_modified(m).map_err(tuj)?;
    }
    w.sync_all().map_err(tuj)?;
    drop(w);
    if md.permissions().readonly() {
        fs::set_permissions(dst, md.permissions()).map_err(tuj)?;
    }
    Ok(())
}

/// Waktu ubah folder disamakan (upaya terbaik, tidak menggagalkan).
fn samakan_waktu_folder(src: &Path, dst: &Path) {
    let Ok(m) = fs::symlink_metadata(src).and_then(|m| m.modified()) else { return };
    #[cfg(windows)]
    let f = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES).share_mode(0x7).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dst)
    };
    #[cfg(not(windows))]
    let f = File::open(dst);
    if let Ok(f) = f {
        let _ = f.set_modified(m);
    }
}

/// Salin pohon `src` ke `dst` (belum ada). Tautan dan placeholder hanya-online di dalam
/// tidak diikuti, tidak dibaca, tidak disalin; dicatat di `lewat`.
fn salin_pohon(src: &Path, dst: &Path, k: &mut Kerja<'_>, lewat: &mut Vec<(PathBuf, SkipReason)>) -> Result<(), SkipReason> {
    if k.batal() {
        return Err(gagal_batal());
    }
    let md = fs::symlink_metadata(src).map_err(|e| alasan_io(&e))?;
    if let Some(r) = dilewati(&md) {
        lewat.push((src.to_path_buf(), r));
        return Ok(());
    }
    if md.is_dir() {
        fs::create_dir(dst).map_err(|e| alasan_tujuan(&e))?;
        let mut anak: Vec<_> = fs::read_dir(src).map_err(|e| alasan_io(&e))?.collect::<Result<_, _>>().map_err(|e| alasan_io(&e))?;
        anak.sort_by_key(|e| e.file_name());
        for e in anak {
            salin_pohon(&e.path(), &dst.join(e.file_name()), k, lewat)?;
        }
        samakan_waktu_folder(src, dst);
        Ok(())
    } else {
        salin_file(src, dst, k)
    }
}

/// Satu entri manifest. Folder: ukuran 0, hash nol. `mtime` hanya untuk sumber (dasar
/// keputusan hapus: file yang berubah sesudah diverifikasi tidak dihapus).
#[derive(Clone)]
struct Sidik {
    dir: bool,
    len: u64,
    hash: [u8; 32],
    mtime: Option<SystemTime>,
}

fn hash_file(p: &Path, k: &mut Kerja<'_>) -> Result<(u64, [u8; 32]), SkipReason> {
    let io = |e: io::Error| alasan_io(&e);
    let mut f = File::open(p).map_err(io)?;
    let mut h = blake3::Hasher::new();
    let mut len = 0u64;
    loop {
        if k.batal() {
            return Err(gagal_batal());
        }
        let n = f.read(&mut k.buf).map_err(io)?;
        if n == 0 {
            break;
        }
        h.update(&k.buf[..n]);
        len += n as u64;
    }
    Ok((len, *h.finalize().as_bytes()))
}

/// Manifest seluruh pohon menurut path relatif; tautan dan placeholder online dilewati
/// (tidak pernah disalin).
fn sidik_pohon(root: &Path, rel: &str, out: &mut BTreeMap<String, Sidik>, k: &mut Kerja<'_>) -> Result<(), SkipReason> {
    let md = fs::symlink_metadata(root).map_err(|e| alasan_io(&e))?;
    if dilewati(&md).is_some() {
        return Ok(());
    }
    if md.is_dir() {
        out.insert(rel.to_string(), Sidik { dir: true, len: 0, hash: [0; 32], mtime: None });
        for e in fs::read_dir(root).map_err(|e| alasan_io(&e))? {
            let e = e.map_err(|e| alasan_io(&e))?;
            let r = format!("{rel}/{}", e.file_name().to_string_lossy());
            sidik_pohon(&e.path(), &r, out, k)?;
        }
    } else {
        let (len, hash) = hash_file(root, k)?;
        out.insert(rel.to_string(), Sidik { dir: false, len, hash, mtime: md.modified().ok() });
    }
    Ok(())
}

/// Sumber dan salinan harus identik (struktur, ukuran, hash blake3). Identik: manifest sumber.
fn sama_isi(src: &Path, salinan: &Path, k: &mut Kerja<'_>) -> Result<Option<BTreeMap<String, Sidik>>, SkipReason> {
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    sidik_pohon(src, "", &mut a, k)?;
    sidik_pohon(salinan, "", &mut b, k)?;
    let kunci_sidik = |m: &BTreeMap<String, Sidik>| m.iter().map(|(p, s)| (p.clone(), (s.dir, s.len, s.hash))).collect::<Vec<_>>();
    Ok((kunci_sidik(&a) == kunci_sidik(&b)).then_some(a))
}

/// Hapus sumber hanya sebatas manifest terverifikasi: file dihapus bila ukuran dan waktu
/// ubahnya masih sama; folder hanya dengan `remove_dir` (gagal bila masih berisi), dari
/// bawah ke atas. Yang baru, berubah, tautan, atau placeholder online dibiarkan. `true` =
/// ada yang tersisa. Hal yang tersisa karena berubah atau gagal dicatat di `cat`.
fn hapus_sumber(p: &Path, rel: &str, man: &BTreeMap<String, Sidik>, cat: &mut Vec<(PathBuf, SkipReason)>) -> bool {
    let md = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return false,
        Err(e) => {
            cat.push((p.to_path_buf(), alasan_io(&e)));
            return true;
        }
    };
    if dilewati(&md).is_some() {
        return true; // sudah dilaporkan saat menyalin
    }
    match man.get(rel) {
        Some(s) if s.dir && md.is_dir() => {
            let mut sisa = false;
            match fs::read_dir(p) {
                Ok(rd) => {
                    for e in rd.flatten() {
                        let r = format!("{rel}/{}", e.file_name().to_string_lossy());
                        sisa |= hapus_sumber(&e.path(), &r, man, cat);
                    }
                }
                Err(e) => {
                    cat.push((p.to_path_buf(), alasan_io(&e)));
                    return true;
                }
            }
            if !sisa && let Err(e) = fs::remove_dir(p) {
                cat.push((p.to_path_buf(), SkipReason::Gagal(format!("Folder sumber tidak terhapus (kode {})", e.raw_os_error().unwrap_or(0)))));
                return true;
            }
            sisa
        }
        Some(s) if !s.dir && !md.is_dir() && s.mtime.is_some() && s.len == md.len() && s.mtime == md.modified().ok() => match hapus_file(p) {
            Ok(()) => false,
            Err(e) => {
                cat.push((p.to_path_buf(), SkipReason::Gagal(format!("Sumber tidak terhapus (kode {})", e.raw_os_error().unwrap_or(0)))));
                true
            }
        },
        _ => {
            cat.push((p.to_path_buf(), SkipReason::Gagal("Berubah selama disalin".into())));
            true
        }
    }
}

/// Rusakkan satu byte file pertama di `p` (khusus uji verifikasi, `test-hooks`).
#[cfg(feature = "test-hooks")]
fn rusakkan(p: &Path) {
    fn pertama(p: &Path) -> Option<PathBuf> {
        let md = fs::symlink_metadata(p).ok()?;
        if md.is_dir() {
            let mut v: Vec<_> = fs::read_dir(p).ok()?.flatten().map(|e| e.path()).collect();
            v.sort();
            v.iter().find_map(|c| pertama(c))
        } else if md.len() > 0 {
            Some(p.to_path_buf())
        } else {
            None
        }
    }
    if let Some(f) = pertama(p)
        && let Ok(mut b) = fs::read(&f)
        && let Some(x) = b.first_mut()
    {
        *x ^= 0xFF;
        let readonly = fs::metadata(&f).map(|m| m.permissions().readonly()).unwrap_or(false);
        if readonly && let Ok(m) = fs::metadata(&f) {
            let mut perm = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(&f, perm);
        }
        let _ = fs::write(&f, b);
    }
}

// ---------------------------------------------------------------------------------------
// Satu item
// ---------------------------------------------------------------------------------------

struct Selesai {
    to: PathBuf,
    /// Hal yang tidak ikut pindah atau tersisa di sumber (tautan, online, berubah, gagal hapus).
    catatan: Vec<(PathBuf, SkipReason)>,
}

/// `.nama.lega-sementara`, `.nama (2).lega-sementara`, ... (akhiran tetap `.lega-sementara`).
fn nama_sementara(dir: &Path, name: &OsStr) -> PathBuf {
    let nm = name.to_string_lossy();
    (1..=10_000u32)
        .map(|n| if n == 1 { dir.join(format!(".{nm}.lega-sementara")) } else { dir.join(format!(".{nm} ({n}).lega-sementara")) })
        .find(|p| !ada(p))
        .unwrap_or_else(|| dir.join(format!(".{nm}.lega-sementara")))
}

/// Buang salinan sementara; gagal dilaporkan (jangan ditelan diam-diam).
fn bersihkan(tmp: &Path) -> Option<(PathBuf, SkipReason)> {
    match hapus_pohon(tmp, &mut 0) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Some((
            tmp.to_path_buf(),
            SkipReason::Gagal(format!("Salinan sementara tidak bisa dibersihkan, hapus manual (kode {})", e.raw_os_error().unwrap_or(0))),
        )),
        _ => None,
    }
}

fn gagal_bersih(tmp: &Path, alasan: SkipReason) -> Kegagalan {
    Kegagalan { alasan, catatan: bersihkan(tmp).into_iter().collect() }
}

/// Pindahkan `src` ke `dir\name` (atau nama berakhiran bila terisi). Dipakai pindah dan urungkan.
fn pindahkan_item(src: &Path, dir: &Path, name: &OsStr, opts: &MoveOpts, k: &mut Kerja<'_>) -> Result<Selesai, Kegagalan> {
    let dasar = dir.join(name);
    let folder = fs::symlink_metadata(src).is_ok_and(|m| is_dir_attr(&m));
    if !opts.force_copy && sama_volume(volume_serial(src, false), volume_serial(dir, true)) {
        for n in 1..=10_000u32 {
            let dest = dengan_akhiran(&dasar, n, folder);
            if ada(&dest) {
                continue;
            }
            match platform::move_no_replace(src, &dest) {
                Ok(()) => return Ok(Selesai { to: dest, catatan: vec![] }),
                Err(e) if e.raw_os_error() == Some(17) => break, // beda perangkat: salin
                Err(e) if matches!(e.raw_os_error(), Some(80) | Some(183)) => continue,
                Err(e) if matches!(e.raw_os_error(), Some(2) | Some(3)) => {
                    return Err(if ada(src) { alasan_tujuan(&e) } else { SkipReason::Hilang }.into());
                }
                Err(e) => return Err(alasan_io(&e).into()),
            }
        }
    }
    salin_verifikasi_hapus(src, dir, name, folder, opts, k)
}

fn salin_verifikasi_hapus(src: &Path, dir: &Path, name: &OsStr, folder: bool, opts: &MoveOpts, k: &mut Kerja<'_>) -> Result<Selesai, Kegagalan> {
    let md = fs::symlink_metadata(src).map_err(|e| alasan_io(&e))?;
    if tautan(&md) {
        return Err(SkipReason::Gagal("Tautan (symlink atau junction) tidak disalin antar drive".into()).into());
    }
    if let Some(r) = dilewati(&md) {
        return Err(r.into()); // placeholder hanya-online: tidak dibaca
    }
    let tmp = nama_sementara(dir, name);
    let mut lewat = Vec::new();
    if let Err(e) = salin_pohon(src, &tmp, k, &mut lewat) {
        return Err(gagal_bersih(&tmp, e));
    }
    #[cfg(feature = "test-hooks")]
    if opts.rusak_salinan {
        rusakkan(&tmp);
    }
    let manifest = match sama_isi(src, &tmp, k) {
        Ok(Some(m)) => m,
        Ok(None) => return Err(gagal_bersih(&tmp, SkipReason::Gagal("Verifikasi salinan gagal, sumber tidak disentuh".into()))),
        Err(e) => return Err(gagal_bersih(&tmp, e)),
    };
    // Nama akhir tanpa menimpa; balapan "sudah ada" dicoba nama berikutnya.
    let dasar = dir.join(name);
    let mut akhir = None;
    for n in 1..=10_000u32 {
        let dest = dengan_akhiran(&dasar, n, folder);
        if ada(&dest) {
            continue;
        }
        match platform::move_no_replace(&tmp, &dest) {
            Ok(()) => {
                akhir = Some(dest);
                break;
            }
            Err(e) if matches!(e.raw_os_error(), Some(80) | Some(183)) => continue,
            Err(e) => return Err(gagal_bersih(&tmp, alasan_tujuan(&e))),
        }
    }
    let Some(to) = akhir else {
        return Err(gagal_bersih(&tmp, SkipReason::Gagal("Semua nama pengganti di tujuan sudah terpakai".into())));
    };
    #[cfg(feature = "test-hooks")]
    if let Some(h) = opts.sesudah_verifikasi {
        h(src);
    }
    let _ = opts;
    // Terverifikasi dan sudah bernama akhir: hapus hanya yang tercatat dan belum berubah (R-24).
    let mut catatan = lewat;
    hapus_sumber(src, "", &manifest, &mut catatan);
    Ok(Selesai { to, catatan })
}

// ---------------------------------------------------------------------------------------
// move_items
// ---------------------------------------------------------------------------------------

/// Nama tujuan rencana (untuk riwayat sebelum mulai): akhiran yang menghindari yang sudah
/// ada dan nama yang sudah dijatah ke item lain operasi ini. `None` = semua nama terpakai.
fn nama_rencana(dir: &Path, name: &OsStr, folder: bool, diambil: &mut HashSet<Vec<String>>) -> Option<PathBuf> {
    let pilih = nama_bebas(dir, &name.to_string_lossy(), folder, diambil)?;
    diambil.insert(kunci(&pilih));
    Some(pilih)
}

/// Pindahkan `t` ke `dest` (R-23 sampai R-27). `on_progress(selesai, total)` paling sering
/// tiap 100 ms ditambah satu panggilan akhir. `cancel` dicek antar item dan antar potongan
/// salinan: item yang sedang disalin dibatalkan (salinan sementara dibuang, sumber utuh),
/// item yang sudah selesai tetap pindah, sisanya dilaporkan "Dibatalkan", entri riwayat
/// menjadi `TidakSelesai` dan `OpReport.dibatalkan = true`. Sumber yang hilang di tengah
/// jalan (mis. drive dicabut) juga membuat entri `TidakSelesai`; item selesai tetap tercatat.
pub fn move_items(
    t: Vec<Target>,
    dest: &Dest,
    ctx: &ProtectCtx,
    j: &Journal,
    opts: MoveOpts,
    on_progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<OpReport, OpError> {
    move_items_berhitung(t, dest, ctx, j, opts, on_progress, &|_, _| {}, cancel)
}

/// [`move_items`] yang juga menghitung item. Satuan `on_progress(selesai, total)` adalah **byte**;
/// `on_item(selesai, total)` menghitung item: sekali dengan 0 sebelum item pertama, lalu tiap item selesai atau gagal.
#[allow(clippy::too_many_arguments)]
pub fn move_items_berhitung(
    t: Vec<Target>,
    dest: &Dest,
    ctx: &ProtectCtx,
    j: &Journal,
    opts: MoveOpts,
    on_progress: &dyn Fn(u64, u64),
    on_item: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<OpReport, OpError> {
    let norm = normalize_selection(t);
    let dir = dest.dir();
    if let Some(b) = blokir(&norm, dest, ctx) {
        return Err(OpError::TidakBerlaku(b));
    }
    let mut rep = OpReport::default();
    let lolos: Vec<Target> = saring(norm, ctx, &mut rep.skipped)
        .into_iter()
        .filter_map(|x| {
            if super::delete::di_karantina(&x.path) {
                rep.skipped.push((x.path, SkipReason::Gagal("Item karantina dikembalikan lewat Riwayat".into())));
                None
            } else if sudah_di_tujuan(&x, &dir) {
                rep.skipped.push((x.path, SkipReason::Gagal("Sudah berada di folder tujuan".into())));
                None
            } else if x.path.file_name().is_none() {
                rep.skipped.push((x.path, SkipReason::Gagal("Item ini tidak bisa dipindahkan".into())));
                None
            } else {
                Some(x)
            }
        })
        .collect();
    if lolos.is_empty() {
        return Ok(rep);
    }
    match hitung(&lolos, dest, &opts).3 {
        Some(true) => {}
        Some(false) => return Err(OpError::TidakBerlaku("Ruang kosong di tujuan tidak cukup untuk menyalin item yang dipilih".into())),
        None => return Err(OpError::TidakBerlaku("Ruang kosong di tujuan tidak bisa diperiksa, pindah antar drive tidak dimulai".into())),
    }

    let mut diambil = HashSet::new();
    let mut lolos2 = Vec::with_capacity(lolos.len());
    let mut items = Vec::with_capacity(lolos.len());
    for x in lolos {
        let folder = fs::symlink_metadata(&x.path).is_ok_and(|m| is_dir_attr(&m));
        let nama = x.path.file_name().and_then(|n| nama_rencana(&dir, n, folder, &mut diambil));
        match nama {
            Some(to) => {
                items.push(item_rencana(&x, Some(to)));
                lolos2.push(x);
            }
            None => rep.skipped.push((x.path, SkipReason::Gagal("Tidak ada nama bebas di folder tujuan".into()))),
        }
    }
    let lolos = lolos2;
    if lolos.is_empty() {
        return Ok(rep);
    }
    rep.op_id = j.begin(OpKind::Move { dest: dir.clone() }, &items).map_err(OpError::Jurnal)?;

    let total: u64 = lolos.iter().map(|x| x.size).sum();
    let mut k = Kerja { cancel, prog: Progres { cb: on_progress, done: 0, total, last: None }, buf: vec![0; BUF] };

    // Folder baru dibuat setelah `begin`.
    let mut kita_buat = false;
    let siapkan: Result<(), SkipReason> = match dest {
        Dest::Existing(_) => Ok(()),
        Dest::New { .. } => match fs::create_dir(&dir) {
            Ok(()) => {
                kita_buat = true;
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && fs::metadata(&dir).is_ok_and(|m| m.is_dir()) => Ok(()),
            Err(e) => Err(SkipReason::Gagal(format!("Folder tujuan tidak bisa dibuat (kode {})", e.raw_os_error().unwrap_or(0)))),
        },
    };

    let mut hasil: Vec<Result<(), SkipReason>> = Vec::with_capacity(lolos.len());
    let mut catatan: Vec<(PathBuf, SkipReason)> = Vec::new();
    let mut terputus = false;
    let jumlah = lolos.len() as u64;
    on_item(0, jumlah);
    for (nomor, (x, it)) in lolos.iter().zip(items.iter_mut()).enumerate() {
        // Item sebelumnya sudah beres (berhasil, gagal, atau dilewati lewat `continue`).
        if nomor > 0 {
            on_item(nomor as u64, jumlah);
        }
        if let Err(s) = &siapkan {
            hasil.push(Err(s.clone()));
            continue;
        }
        if k.batal() {
            rep.dibatalkan = true;
            hasil.push(Err(gagal_batal()));
            continue;
        }
        let Some(name) = x.path.file_name() else {
            hasil.push(Err(SkipReason::Gagal("Item ini tidak bisa dipindahkan".into())));
            continue;
        };
        let sebelum = k.prog.done;
        // Cek ulang tepat sebelum item ini (bisa berubah atau hilang sejak cek awal).
        let r = match restat(x) {
            Err(s) => Err(Kegagalan::from(s)),
            Ok(()) => pindahkan_item(&x.path, &dir, name, &opts, &mut k),
        };
        match r {
            Ok(sel) => {
                it.to = Some(sel.to);
                catatan.extend(sel.catatan);
                hasil.push(Ok(()));
            }
            Err(g) => {
                catatan.extend(g.catatan);
                if is_batal(&g.alasan) {
                    rep.dibatalkan = true;
                } else if g.alasan == SkipReason::Hilang {
                    terputus = true;
                }
                hasil.push(Err(g.alasan));
            }
        }
        // Item yang selesai instan atau gagal: majukan progres sebesar ukurannya (yang
        // sudah dihitung per potongan saat menyalin tidak dihitung dua kali).
        let sudah = k.prog.done - sebelum;
        k.prog.tambah(x.size.saturating_sub(sudah));
    }
    on_item(jumlah, jumlah);
    // Item yang tidak berhasil tidak punya lokasi tujuan: nama rencananya bisa saja dipakai
    // item lain, dan urungkan tidak boleh memindahkan berkas orang lain.
    for (it, r) in items.iter_mut().zip(&hasil) {
        if r.is_err() {
            it.to = None;
        }
    }

    let status = if rep.dibatalkan || terputus { OpStatus::TidakSelesai } else { OpStatus::Selesai };
    selesaikan(j, &mut rep, items, hasil, status);
    rep.skipped.extend(catatan);
    if kita_buat && rep.done.is_empty() {
        let _ = fs::remove_dir(&dir); // hanya terhapus bila kosong
    }
    if !rep.dibatalkan {
        k.prog.done = total;
    }
    k.prog.emit(true);
    Ok(rep)
}

// ---------------------------------------------------------------------------------------
// Urungkan pindah (R-34, AC-19)
// ---------------------------------------------------------------------------------------

/// Kembalikan item entri `Move` ke asalnya dengan mekanisme yang sama (rename, atau
/// salin-verifikasi-hapus), lewat nama bebas di lokasi asal: tidak pernah menimpa.
pub(super) fn undo_move(e: &OpEntry, opts: &MoveOpts, rep: &mut OpReport, h: &mut Hitung) {
    let cancel = AtomicBool::new(false);
    let nop = |_: u64, _: u64| {};
    let mut k = Kerja { cancel: &cancel, prog: Progres { cb: &nop, done: 0, total: 0, last: None }, buf: vec![0; BUF] };
    for i in idx_relevan(e) {
        let it = &e.items[i];
        let asal = it.from.clone();
        let Some(to) = it.to.clone() else {
            rep.skipped.push((asal, SkipReason::Gagal("Lokasi tujuan tidak tercatat".into())));
            continue;
        };
        match fs::symlink_metadata(&to) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                if !super::drive_terpasang(&to) {
                    h.bisa_diulang += 1;
                    rep.skipped.push((asal, SkipReason::Gagal(super::ALASAN_DRIVE_LEPAS.into())));
                    continue;
                }
                let alasan = if !it.ok && ada(&asal) { "Tidak pernah dipindahkan" } else { "Item sudah tidak ada di tujuan" };
                rep.skipped.push((asal, SkipReason::Gagal(alasan.into())));
                continue;
            }
            Err(err) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, alasan_io(&err)));
                continue;
            }
            Ok(_) => {}
        }
        // Entri terputus dengan dua-duanya ada: bisa jadi terhenti saat menghapus sumber (salinan di tujuan lengkap),
        // bisa jadi berkas lain yang kebetulan senama. Tidak ditebak; entri tetap terbuka supaya bisa dicoba lagi.
        if !it.ok && ada(&asal) {
            h.bisa_diulang += 1;
            rep.skipped.push((asal, SkipReason::Gagal("Ada di asal dan di tujuan karena pemindahan terputus. Periksa keduanya, pindahkan yang di asal, lalu coba ulang.".into())));
            continue;
        }
        let (Some(dir), Some(name)) = (asal.parent(), asal.file_name()) else {
            rep.skipped.push((asal, SkipReason::Gagal("Lokasi asal tidak sah".into())));
            continue;
        };
        if let Err(err) = fs::create_dir_all(dir) {
            h.bisa_diulang += 1;
            rep.skipped.push((asal, alasan_io(&err)));
            continue;
        }
        match pindahkan_item(&to, dir, name, opts, &mut k) {
            Ok(sel) => {
                rep.skipped.extend(sel.catatan);
                catat_pulih(rep, h, i, it, to, sel.to);
            }
            Err(g) => {
                rep.skipped.extend(g.catatan);
                if g.alasan != SkipReason::Hilang {
                    h.bisa_diulang += 1;
                }
                rep.skipped.push((asal, g.alasan));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r25_unique_name_sebelum_ekstensi() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(unique_name(d.path(), "a.txt"), Some(d.path().join("a.txt")));
        fs::write(d.path().join("a.txt"), b"1").unwrap();
        assert_eq!(unique_name(d.path(), "a.txt"), Some(d.path().join("a (2).txt")));
        fs::write(d.path().join("a (2).txt"), b"2").unwrap();
        assert_eq!(unique_name(d.path(), "a.txt"), Some(d.path().join("a (3).txt")));
        fs::create_dir(d.path().join("folder")).unwrap();
        assert_eq!(unique_name_folder(d.path(), "folder"), Some(d.path().join("folder (2)")));
        fs::create_dir(d.path().join("v1.2 release")).unwrap();
        assert_eq!(unique_name_folder(d.path(), "v1.2 release"), Some(d.path().join("v1.2 release (2)")));
    }

    #[test]
    fn r23_nama_folder_baru_tidak_sah() {
        for buruk in ["", "  ", "a:b", "a/b", "a\\b", "a*", "a?", "a\"", "a<", "a>", "a|", "a.", "a ", "CON", "nul", "Aux.txt", "COM1", "lpt9", ".."] {
            assert!(cek_nama_folder(buruk).is_err(), "{buruk:?} seharusnya ditolak");
        }
        for baik in ["Arsip 2024", "café", "folder.baru", "COM10", "con2", "日本語", "😀"] {
            assert!(cek_nama_folder(baik).is_ok(), "{baik:?} seharusnya sah");
        }
    }

    #[test]
    fn r24_nama_sementara_tetap_berakhiran_lega_sementara() {
        let d = tempfile::tempdir().unwrap();
        let n1 = nama_sementara(d.path(), OsStr::new("a.txt"));
        assert_eq!(n1, d.path().join(".a.txt.lega-sementara"));
        fs::write(&n1, b"x").unwrap();
        let n2 = nama_sementara(d.path(), OsStr::new("a.txt"));
        assert_eq!(n2, d.path().join(".a.txt (2).lega-sementara"));
    }

    #[cfg(windows)]
    #[test]
    fn r24_gagal_membersihkan_salinan_sementara_dilaporkan() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap();
        let tmp = d.path().join(".x.lega-sementara");
        fs::create_dir(&tmp).unwrap();
        fs::write(tmp.join("terkunci.bin"), b"x").unwrap();
        let kunci = fs::OpenOptions::new().read(true).share_mode(0).open(tmp.join("terkunci.bin")).unwrap();
        let (p, r) = bersihkan(&tmp).expect("gagal bersih harus dilaporkan");
        assert_eq!(p, tmp);
        assert!(r.to_string().starts_with("Salinan sementara tidak bisa dibersihkan"));
        drop(kunci);
        assert!(bersihkan(&tmp).is_none());
        assert!(!tmp.exists());
    }
}
