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
//! - **Tautan** (symlink, junction, reparse point) tidak pernah diikuti. Di dalam folder
//!   yang disalin antar drive, tautan *tidak disalin dan tidak dihapus*: tetap di lokasi
//!   asal (sehingga folder asal baru terhapus kalau tidak ada tautan) dan dilaporkan
//!   sebagai item dilewati. Item terpilih yang berupa tautan tidak disalin antar drive.
//!
//! Tidak ada yang pernah ditimpa: bentrok nama diberi akhiran ` (2)`, ` (3)`, ... (R-25).

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::delete::{Hitung, catat_pulih, hapus_file, hapus_pohon, idx_relevan, item_rencana, platform, saring, selesaikan};
use super::{OpError, OpReport, SkipReason, Target, ada, alasan_io, dengan_akhiran, is_reparse, kunci, normalize_selection, rel_under};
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
    /// Ruang kosong di tujuan cukup untuk `copy_bytes` ditambah margin. Tidak diketahui = `true`
    /// (salinan yang kehabisan ruang tetap gagal aman: sumber utuh, salinan dibersihkan).
    pub space_ok: bool,
    /// Alasan (Indonesia) tombol Pindahkan harus nonaktif; `None` = boleh.
    pub blocked: Option<String>,
}

/// Opsi pindah.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveOpts {
    /// Uji: selalu salin-verifikasi-hapus, walau satu volume (drive berbeda tidak ada di mesin uji).
    pub force_copy: bool,
    /// Uji: rusakkan satu byte salinan sebelum verifikasi. Verifikasi harus menolaknya.
    #[doc(hidden)]
    pub rusak_salinan: bool,
}

/// Cukupkah `free` untuk menyalin `need` byte? Salinan butuh `need` ditambah margin
/// max(1 MiB, 1%). `need == 0` (semua rename) selalu cukup.
pub fn space_ok(free: u64, need: u64) -> bool {
    need == 0 || free >= need.saturating_add(super::delete::margin_kapasitas(need))
}

/// `dir\name`, atau `dir\name (2)`, `(3)`, ... bila terisi; akhiran sebelum ekstensi
/// (`a (2).txt`). Tidak menyentuh apa pun.
pub fn unique_name(dir: &Path, name: &str) -> PathBuf {
    let dasar = dir.join(name);
    (1..=10_000).map(|n| dengan_akhiran(&dasar, n)).find(|p| !ada(p)).unwrap_or(dasar)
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
    if name.chars().count() > 255 {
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

/// Path `p` dengan induk yang sudah ada dikanonikkan (menembus tautan di leluhur); nama
/// terakhir ditempel apa adanya (tautan item sendiri tidak diikuti).
fn kanonik_induk(p: &Path) -> Option<PathBuf> {
    let nama = p.file_name()?;
    let induk = p.parent()?;
    fs::canonicalize(induk).ok().map(|c| c.join(nama))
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
    let kanon = kanonik_induk(&dir).or_else(|| fs::canonicalize(&dir).ok());
    let kandidat: Vec<&Path> = std::iter::once(dir.as_path()).chain(kanon.as_deref()).collect();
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

/// Hitung instan/salin dan ruang untuk `t` (sudah disaring).
fn hitung(t: &[Target], dest: &Dest, force_copy: bool) -> (u32, u32, u64, bool) {
    let dest_vol = volume_serial(dest.akar(), true);
    let (mut instant, mut copy, mut bytes) = (0u32, 0u32, 0u64);
    for x in t {
        if !force_copy && sama_volume(volume_serial(&x.path, false), dest_vol) {
            instant += 1;
        } else {
            copy += 1;
            bytes = bytes.saturating_add(x.size);
        }
    }
    let ok = platform::free_space(dest.akar()).is_none_or(|free| space_ok(free, bytes));
    (instant, copy, bytes, ok)
}

/// Rencana untuk dialog (R-26): jumlah instan/salin, perkiraan waktu, ruang, dan alasan
/// pemblokiran (R-23, R-12). Tidak menyentuh disk selain membaca.
pub fn plan_move(t: &[Target], dest: &Dest, ctx: &ProtectCtx) -> MovePlan {
    let norm = normalize_selection(t.to_vec());
    let dir = dest.dir();
    let blocked = blokir(&norm, dest, ctx);
    let ada_item: Vec<Target> = norm.into_iter().filter(|x| !sudah_di_tujuan(x, &dir)).collect();
    let (instant, copy, copy_bytes, space) = if blocked.is_some() { (0, 0, 0, true) } else { hitung(&ada_item, dest, false) };
    MovePlan { dest_dir: dir, instant, copy, copy_bytes, est_secs: copy_bytes.div_ceil(BYTE_PER_DETIK), space_ok: space, blocked }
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

// ---------------------------------------------------------------------------------------
// Salin, hash, hapus sumber
// ---------------------------------------------------------------------------------------

/// Atur waktu ubah salinan sama dengan sumber (`set_modified`), lalu atribut read-only.
fn salin_file(src: &Path, dst: &Path, k: &mut Kerja<'_>) -> Result<(), SkipReason> {
    let io = |e: io::Error| alasan_io(&e);
    let md = fs::symlink_metadata(src).map_err(io)?;
    let mut r = File::open(src).map_err(io)?;
    let mut w = fs::OpenOptions::new().write(true).create_new(true).open(dst).map_err(io)?;
    loop {
        if k.batal() {
            return Err(gagal_batal());
        }
        let n = r.read(&mut k.buf).map_err(io)?;
        if n == 0 {
            break;
        }
        w.write_all(&k.buf[..n]).map_err(io)?;
        k.prog.tambah(n as u64);
    }
    if let Ok(m) = md.modified() {
        w.set_modified(m).map_err(io)?;
    }
    w.sync_all().map_err(io)?;
    drop(w);
    if md.permissions().readonly() {
        fs::set_permissions(dst, md.permissions()).map_err(io)?;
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

/// Salin pohon `src` ke `dst` (belum ada). Tautan di dalam tidak diikuti, tidak disalin,
/// dan dicatat di `tautan`.
fn salin_pohon(src: &Path, dst: &Path, k: &mut Kerja<'_>, tautan: &mut Vec<PathBuf>) -> Result<(), SkipReason> {
    if k.batal() {
        return Err(gagal_batal());
    }
    let md = fs::symlink_metadata(src).map_err(|e| alasan_io(&e))?;
    if is_reparse(&md) {
        tautan.push(src.to_path_buf());
        return Ok(());
    }
    if md.is_dir() {
        fs::create_dir(dst).map_err(|e| alasan_io(&e))?;
        let mut anak: Vec<_> = fs::read_dir(src).map_err(|e| alasan_io(&e))?.collect::<Result<_, _>>().map_err(|e| alasan_io(&e))?;
        anak.sort_by_key(|e| e.file_name());
        for e in anak {
            salin_pohon(&e.path(), &dst.join(e.file_name()), k, tautan)?;
        }
        samakan_waktu_folder(src, dst);
        Ok(())
    } else {
        salin_file(src, dst, k)
    }
}

/// (folder?, ukuran, hash blake3). Folder: ukuran 0, hash nol.
type Sidik = (bool, u64, [u8; 32]);

fn hash_file(p: &Path, k: &mut Kerja<'_>) -> Result<Sidik, SkipReason> {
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
    Ok((false, len, *h.finalize().as_bytes()))
}

/// Sidik seluruh pohon menurut path relatif; tautan dilewati (tidak pernah disalin).
fn sidik_pohon(root: &Path, rel: &str, out: &mut BTreeMap<String, Sidik>, k: &mut Kerja<'_>) -> Result<(), SkipReason> {
    let md = fs::symlink_metadata(root).map_err(|e| alasan_io(&e))?;
    if is_reparse(&md) {
        return Ok(());
    }
    if md.is_dir() {
        out.insert(rel.to_string(), (true, 0, [0; 32]));
        for e in fs::read_dir(root).map_err(|e| alasan_io(&e))? {
            let e = e.map_err(|e| alasan_io(&e))?;
            let r = format!("{rel}/{}", e.file_name().to_string_lossy());
            sidik_pohon(&e.path(), &r, out, k)?;
        }
    } else {
        out.insert(rel.to_string(), hash_file(root, k)?);
    }
    Ok(())
}

/// Sumber dan salinan harus identik (struktur, ukuran, hash blake3).
fn sama_isi(src: &Path, salinan: &Path, k: &mut Kerja<'_>) -> Result<bool, SkipReason> {
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    sidik_pohon(src, "", &mut a, k)?;
    sidik_pohon(salinan, "", &mut b, k)?;
    Ok(a == b)
}

/// Hapus pohon sumber setelah verifikasi, tanpa masuk ke tautan. Tautan tidak dihapus
/// (tidak ikut tersalin); folder yang masih memuatnya tetap ada. `true` = ada yang tersisa.
fn hapus_sumber(p: &Path) -> io::Result<bool> {
    let md = fs::symlink_metadata(p)?;
    if is_reparse(&md) {
        return Ok(true);
    }
    if md.is_dir() {
        let mut sisa = false;
        for e in fs::read_dir(p)? {
            sisa |= hapus_sumber(&e?.path())?;
        }
        if !sisa {
            fs::remove_dir(p)?;
        }
        return Ok(sisa);
    }
    hapus_file(p)?;
    Ok(false)
}

/// Rusakkan satu byte file pertama di `p` (khusus uji verifikasi).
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
    {
        b[0] ^= 0xFF;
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
    /// Hal yang tidak ikut pindah atau tersisa di sumber (tautan, file sumber tak terhapus).
    catatan: Vec<(PathBuf, SkipReason)>,
}

fn nama_sementara(dir: &Path, name: &OsStr) -> PathBuf {
    let dasar = format!(".{}.lega-sementara", name.to_string_lossy());
    (1..=10_000u32)
        .map(|n| if n == 1 { dir.join(&dasar) } else { dir.join(format!("{dasar} ({n})")) })
        .find(|p| !ada(p))
        .unwrap_or_else(|| dir.join(dasar))
}

fn bersihkan(tmp: &Path) {
    let _ = hapus_pohon(tmp, &mut 0);
}

/// Pindahkan `src` ke `dir\name` (atau nama berakhiran bila terisi). Dipakai pindah dan urungkan.
fn pindahkan_item(src: &Path, dir: &Path, name: &OsStr, opts: &MoveOpts, k: &mut Kerja<'_>) -> Result<Selesai, SkipReason> {
    let dasar = dir.join(name);
    if !opts.force_copy && sama_volume(volume_serial(src, false), volume_serial(dir, true)) {
        for n in 1..=10_000u32 {
            let dest = dengan_akhiran(&dasar, n);
            if ada(&dest) {
                continue;
            }
            match platform::move_no_replace(src, &dest) {
                Ok(()) => return Ok(Selesai { to: dest, catatan: vec![] }),
                Err(e) if e.raw_os_error() == Some(17) => break, // beda perangkat: salin
                Err(e) if matches!(e.raw_os_error(), Some(80) | Some(183)) => continue,
                Err(e) => return Err(alasan_io(&e)),
            }
        }
    }
    salin_verifikasi_hapus(src, dir, name, opts, k)
}

fn salin_verifikasi_hapus(src: &Path, dir: &Path, name: &OsStr, opts: &MoveOpts, k: &mut Kerja<'_>) -> Result<Selesai, SkipReason> {
    let md = fs::symlink_metadata(src).map_err(|e| alasan_io(&e))?;
    if is_reparse(&md) {
        return Err(SkipReason::Gagal("Tautan (symlink atau junction) tidak disalin antar drive".into()));
    }
    let tmp = nama_sementara(dir, name);
    let mut tautan = Vec::new();
    if let Err(e) = salin_pohon(src, &tmp, k, &mut tautan) {
        bersihkan(&tmp);
        return Err(e);
    }
    if opts.rusak_salinan {
        rusakkan(&tmp);
    }
    match sama_isi(src, &tmp, k) {
        Ok(true) => {}
        Ok(false) => {
            bersihkan(&tmp);
            return Err(SkipReason::Gagal("Verifikasi salinan gagal, sumber tidak disentuh".into()));
        }
        Err(e) => {
            bersihkan(&tmp);
            return Err(e);
        }
    }
    // Nama akhir tanpa menimpa; balapan "sudah ada" dicoba nama berikutnya.
    let dasar = dir.join(name);
    let mut akhir = None;
    for n in 1..=10_000u32 {
        let dest = dengan_akhiran(&dasar, n);
        if ada(&dest) {
            continue;
        }
        match platform::move_no_replace(&tmp, &dest) {
            Ok(()) => {
                akhir = Some(dest);
                break;
            }
            Err(e) if matches!(e.raw_os_error(), Some(80) | Some(183)) => continue,
            Err(e) => {
                bersihkan(&tmp);
                return Err(alasan_io(&e));
            }
        }
    }
    let Some(to) = akhir else {
        bersihkan(&tmp);
        return Err(SkipReason::Gagal("Semua nama pengganti di tujuan sudah terpakai".into()));
    };
    // Terverifikasi dan sudah bernama akhir: sekarang sumber boleh dihapus (R-24).
    let mut catatan: Vec<(PathBuf, SkipReason)> = tautan
        .into_iter()
        .map(|p| (p, SkipReason::Gagal("Tautan tidak ikut dipindahkan, tetap di lokasi asal".into())))
        .collect();
    if let Err(e) = hapus_sumber(src) {
        catatan.push((src.to_path_buf(), SkipReason::Gagal(format!("Salinan selesai, tetapi sumber tidak seluruhnya terhapus (kode {})", e.raw_os_error().unwrap_or(0)))));
    }
    Ok(Selesai { to, catatan })
}

// ---------------------------------------------------------------------------------------
// move_items
// ---------------------------------------------------------------------------------------

/// Nama tujuan rencana (untuk riwayat sebelum mulai): akhiran yang menghindari yang sudah
/// ada dan nama yang sudah dijatah ke item lain operasi ini.
fn nama_rencana(dir: &Path, name: &OsStr, diambil: &mut HashSet<Vec<String>>) -> PathBuf {
    let dasar = dir.join(name);
    let pilih = (1..=10_000u32).map(|n| dengan_akhiran(&dasar, n)).find(|c| !ada(c) && !diambil.contains(&kunci(c))).unwrap_or(dasar);
    diambil.insert(kunci(&pilih));
    pilih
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
    let norm = normalize_selection(t);
    let dir = dest.dir();
    if let Some(b) = blokir(&norm, dest, ctx) {
        return Err(OpError::TidakBerlaku(b));
    }
    let mut rep = OpReport::default();
    let lolos: Vec<Target> = saring(norm, ctx, &mut rep.skipped)
        .into_iter()
        .filter_map(|x| {
            if sudah_di_tujuan(&x, &dir) {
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
    let (_, _, _, space) = hitung(&lolos, dest, opts.force_copy);
    if !space {
        return Err(OpError::TidakBerlaku("Ruang kosong di tujuan tidak cukup untuk menyalin item yang dipilih".into()));
    }

    let mut diambil = HashSet::new();
    let mut items: Vec<_> = lolos
        .iter()
        .map(|x| item_rencana(x, x.path.file_name().map(|n| nama_rencana(&dir, n, &mut diambil))))
        .collect();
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
    for (x, it) in lolos.iter().zip(items.iter_mut()) {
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
        let r = pindahkan_item(&x.path, &dir, name, &opts, &mut k);
        match r {
            Ok(sel) => {
                it.to = Some(sel.to);
                catatan.extend(sel.catatan);
                hasil.push(Ok(()));
            }
            Err(s) => {
                if is_batal(&s) {
                    rep.dibatalkan = true;
                } else if s == SkipReason::Hilang {
                    terputus = true;
                }
                hasil.push(Err(s));
            }
        }
        // Item yang selesai instan atau gagal: majukan progres sebesar ukurannya (yang
        // sudah dihitung per potongan saat menyalin tidak dihitung dua kali).
        let sudah = k.prog.done - sebelum;
        k.prog.tambah(x.size.saturating_sub(sudah));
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
        // Entri terputus: item yang gagal hanya dipulihkan bila asalnya sudah kosong.
        if !it.ok && ada(&asal) {
            rep.skipped.push((asal, SkipReason::Gagal("Tidak pernah dipindahkan".into())));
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
            Err(s) => {
                if s != SkipReason::Hilang {
                    h.bisa_diulang += 1;
                }
                rep.skipped.push((asal, s));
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
        assert_eq!(unique_name(d.path(), "a.txt"), d.path().join("a.txt"));
        fs::write(d.path().join("a.txt"), b"1").unwrap();
        assert_eq!(unique_name(d.path(), "a.txt"), d.path().join("a (2).txt"));
        fs::write(d.path().join("a (2).txt"), b"2").unwrap();
        assert_eq!(unique_name(d.path(), "a.txt"), d.path().join("a (3).txt"));
        fs::create_dir(d.path().join("folder")).unwrap();
        assert_eq!(unique_name(d.path(), "folder"), d.path().join("folder (2)"));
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
}
