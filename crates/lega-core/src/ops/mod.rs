//! Tipe bersama operasi berkas (hapus, karantina, pindah): target dari hasil pindai,
//! normalisasi seleksi, cek ulang (re-stat) sebelum bertindak, alasan dilewati, laporan.
//!
//! Urutan wajib setiap operasi yang mengubah berkas (lihat `delete`):
//! 1. `normalize_selection`;
//! 2. `is_protected` per target (R-12, di backend);
//! 3. `restat` per target;
//! 4. gerbang kapasitas (khusus Recycle Bin);
//! 5. `Journal::begin` (gagal = tidak menyentuh apa pun);
//! 6. kerjakan per item;
//! 7. `Journal::finish`.
//!
//! Item yang dilewati tidak pernah menghentikan item lain.

pub mod delete;
pub mod movefs;

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};

use crate::journal::OpItem;

/// Satu item terpilih, dengan ukuran dan waktu ubah dari hasil pindai (untuk `restat`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// Byte; untuk folder = total isi rekursif dari pohon pindai.
    pub size: u64,
    /// Detik Unix (sama dengan `Node::mtime` pemindai; `i64::MIN` = tidak diketahui).
    pub mtime: i64,
}

impl Target {
    /// Baca target langsung dari disk (dipakai test dan bila pohon tidak tersedia).
    /// Folder: ukuran = jumlah ukuran file di dalamnya, tautan/reparse point tidak diikuti.
    pub fn from_path(p: &Path) -> io::Result<Target> {
        let md = fs::symlink_metadata(p)?;
        let size = if md.is_dir() && !is_reparse(&md) { ukuran_folder(p) } else if md.is_file() && !is_reparse(&md) { md.len() } else { 0 };
        Ok(Target { path: p.to_path_buf(), size, mtime: crate::scan::waktu(&md).0 })
    }
}

fn ukuran_folder(p: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match fs::symlink_metadata(e.path()) {
            Ok(m) if is_reparse(&m) => 0,
            Ok(m) if m.is_dir() => ukuran_folder(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Reparse point apa pun (symlink, junction, placeholder cloud, ...). Tidak pernah diikuti.
pub(crate) fn is_reparse(md: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || md.file_type().is_symlink()
    }
    #[cfg(not(windows))]
    {
        md.file_type().is_symlink()
    }
}

/// Atribut DIRECTORY (juga untuk junction/symlink folder, yang `is_dir()`-nya false).
pub(crate) fn is_dir_attr(md: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes() & 0x10 != 0
    }
    #[cfg(not(windows))]
    {
        md.is_dir()
    }
}

/// `a.txt` -> `a (n).txt` (file; akhiran sebelum ekstensi); folder: `v1.2 release (2)`
/// (akhiran di ujung, titik di nama folder bukan ekstensi). n = 1 berarti nama asli (R-25).
/// Satu-satunya implementasi akhiran nama (pindah, karantina, urungkan).
pub(crate) fn dengan_akhiran(p: &Path, n: u32, folder: bool) -> PathBuf {
    if n <= 1 {
        return p.to_path_buf();
    }
    let polos = || format!("{} ({n})", p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let nama = match p.extension() {
        Some(ext) if !folder && !stem.is_empty() => format!("{stem} ({n}).{}", ext.to_string_lossy()),
        _ => polos(),
    };
    p.with_file_name(nama)
}

/// Path dengan induk yang sudah ada dikanonikkan (menembus symlink/junction di leluhur);
/// nama terakhir ditempel apa adanya (tautan item itu sendiri tidak diikuti).
pub(crate) fn kanonik_induk(p: &Path) -> Option<PathBuf> {
    let nama = p.file_name()?;
    fs::canonicalize(p.parent()?).ok().map(|c| c.join(nama))
}

/// `is_protected` pada path apa adanya DAN pada bentuk kanonik induknya (leluhur tautan
/// tidak bisa dipakai menyelundupkan item ke area terlindungi, R-12). Gagal
/// mengkanonikkan = hanya cek leksikal; tidak pernah membuka perlindungan.
pub(crate) fn terlindungi_nyata(p: &Path, ctx: &crate::protect::ProtectCtx) -> bool {
    crate::protect::is_protected(p, ctx) || kanonik_induk(p).is_some_and(|c| crate::protect::is_protected(&c, ctx))
}

/// Ada sesuatu di `p` (tautan tidak diikuti)?
pub(crate) fn ada(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// Alasan satu item dilewati atau gagal. `Display` = teks Indonesia untuk UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// Item sudah tidak ada saat akan dikerjakan.
    Hilang,
    /// Ukuran atau waktu ubah berbeda dari hasil pindai (folder: waktu ubah saja).
    BerubahSejakDipindai,
    /// Area terlindungi (R-12), ditolak di backend.
    Terlindungi,
    /// Dibuka aplikasi lain tanpa izin berbagi hapus. Isinya rincian teknis (bukan untuk UI).
    SedangDipakai(String),
    /// Gerbang kapasitas Recycle Bin menolak, drive tanpa Recycle Bin, atau Windows
    /// menolak mendaurnya. UI menawarkan karantina (R-28a, R-32).
    TerlaluBesarUntukRecycleBin,
    /// Gagal karena hal lain; isinya teks Indonesia siap tampil.
    Gagal(String),
}

impl SkipReason {
    /// Kode stabil untuk frontend.
    pub fn kode(&self) -> &'static str {
        match self {
            SkipReason::Hilang => "hilang",
            SkipReason::BerubahSejakDipindai => "berubah",
            SkipReason::Terlindungi => "terlindungi",
            SkipReason::SedangDipakai(_) => "dipakai",
            SkipReason::TerlaluBesarUntukRecycleBin => "terlalu_besar",
            SkipReason::Gagal(_) => "gagal",
        }
    }
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkipReason::Hilang => f.write_str("File sudah tidak ada"),
            SkipReason::BerubahSejakDipindai => f.write_str("Berubah sejak dipindai"),
            SkipReason::Terlindungi => f.write_str("Area terlindungi"),
            SkipReason::SedangDipakai(_) => f.write_str("Sedang dipakai aplikasi lain"),
            SkipReason::TerlaluBesarUntukRecycleBin => f.write_str("Terlalu besar untuk Recycle Bin"),
            SkipReason::Gagal(s) => f.write_str(s),
        }
    }
}

/// Diserialisasi sebagai `{ "kode": "...", "pesan": "<teks Indonesia>" }`.
impl Serialize for SkipReason {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("SkipReason", 2)?;
        st.serialize_field("kode", self.kode())?;
        st.serialize_field("pesan", &self.to_string())?;
        st.end()
    }
}

/// Hasil satu operasi (atau urungkan).
#[derive(Debug, Clone, Default, Serialize)]
pub struct OpReport {
    /// Id entri riwayat. 0 = tidak ada item yang lolos gerbang, tidak ada entri ditulis.
    pub op_id: u64,
    /// Item yang berhasil. Urungkan: `from` = lokasi sebelum dipulihkan, `to` = path pulih.
    pub done: Vec<OpItem>,
    /// Item yang dilewati atau gagal, beserta alasannya. Tidak menghentikan item lain.
    pub skipped: Vec<(PathBuf, SkipReason)>,
    /// Total byte item yang berhasil (BUKAN ruang yang dibebaskan; lihat R-30).
    pub bytes: u64,
    /// Urungkan: item yang dipulihkan dengan nama lain karena path asal sudah terisi
    /// (`(path asal, path pulih)`), tidak pernah menimpa.
    pub renamed: Vec<(PathBuf, PathBuf)>,
    /// Riwayat gagal diperbarui SETELAH berkas terlanjur diubah (`finish`/`set_status`).
    /// Hasil di laporan ini tetap benar; entri di riwayat mungkin masih `Berjalan`
    /// (sesi berikutnya: `TidakSelesai`). UI wajib menampilkannya.
    pub journal_error: Option<String>,
    /// Operasi dihentikan pengguna (pindah): item yang belum dikerjakan ada di `skipped`
    /// dengan alasan "Dibatalkan"; entri riwayat menjadi `TidakSelesai`.
    pub dibatalkan: bool,
}

/// Error yang menghentikan seluruh operasi (bukan per item).
#[derive(Debug)]
pub enum OpError {
    /// Riwayat tidak bisa ditulis sebelum mulai (R-33): tidak ada berkas yang disentuh.
    Jurnal(io::Error),
    /// Id riwayat tidak ada.
    EntriTidakAda(u64),
    /// Entri tidak bisa diurungkan/dikosongkan; isinya alasan berbahasa Indonesia.
    TidakBisaDiurungkan(String),
    /// Operasi tidak berlaku untuk entri ini (mis. kosongkan karantina pada entri Recycle).
    TidakBerlaku(String),
    /// Isinya tidak lagi sama dengan yang disebut dialog konfirmasi: tidak ada yang dihapus.
    Berubah(String),
    /// Kegagalan sistem; teks Indonesia.
    Os(String),
    /// Pengosongan permanen SUDAH terjadi, tetapi hasilnya tidak lengkap (ruang kosong tidak terukur, atau riwayat gagal
    /// diperbarui). Bukan kegagalan operasi: UI menampilkan pesannya sebagai peringatan, bukan angka 0.
    SudahKosong(String),
    /// Sebagian item gagal; yang berhasil sudah terjadi (`bytes`).
    SebagianGagal { bytes: u64, gagal: Vec<(PathBuf, String)> },
}

impl fmt::Display for OpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpError::Jurnal(e) => write!(f, "Riwayat tidak bisa ditulis, operasi tidak dimulai ({})", kode_io(e)),
            OpError::EntriTidakAda(id) => write!(f, "Entri riwayat {id} tidak ditemukan"),
            OpError::TidakBisaDiurungkan(a) => write!(f, "Tidak bisa diurungkan: {a}"),
            OpError::TidakBerlaku(a) | OpError::Berubah(a) => f.write_str(a),
            OpError::Os(a) | OpError::SudahKosong(a) => f.write_str(a),
            OpError::SebagianGagal { gagal, .. } => write!(f, "{} item gagal diproses", gagal.len()),
        }
    }
}

impl std::error::Error for OpError {}

/// "kode N" dari error IO, tanpa teks OS (yang mengikuti bahasa Windows, bukan Indonesia).
pub(crate) fn kode_io(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(c) => format!("kode {c}"),
        None => "kode tidak diketahui".into(),
    }
}

/// Kunci perbandingan path: komponen huruf kecil, `\\?\` dan `C:` disamakan, separator
/// diabaikan. Hanya leksikal (tanpa menyentuh disk), seperti NTFS yang tidak membedakan
/// huruf besar/kecil.
pub(crate) fn kunci(p: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for c in p.components() {
        match c {
            Component::Prefix(pr) => out.push(kunci_prefix(pr.kind())),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => out.push("..".into()),
            Component::Normal(n) => out.push(n.to_string_lossy().to_lowercase()),
        }
    }
    out
}

fn kunci_prefix(p: Prefix<'_>) -> String {
    match p {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", (d as char).to_ascii_lowercase()),
        Prefix::UNC(s, h) | Prefix::VerbatimUNC(s, h) => {
            format!("\\\\{}\\{}", s.to_string_lossy().to_lowercase(), h.to_string_lossy().to_lowercase())
        }
        Prefix::Verbatim(v) => format!("\\\\?\\{}", v.to_string_lossy().to_lowercase()),
        Prefix::DeviceNS(v) => format!("\\\\.\\{}", v.to_string_lossy().to_lowercase()),
    }
}

/// Kunci drive (`c:` atau `\\server\share`), hanya untuk path absolut disk/UNC.
pub(crate) fn drive_key(p: &Path) -> Option<String> {
    let mut it = p.components();
    let Some(Component::Prefix(pr)) = it.next() else { return None };
    if !matches!(it.next(), Some(Component::RootDir)) {
        return None;
    }
    match pr.kind() {
        k @ (Prefix::Disk(_) | Prefix::VerbatimDisk(_) | Prefix::UNC(..) | Prefix::VerbatimUNC(..)) => Some(kunci_prefix(k)),
        _ => None,
    }
}

/// Root drive (`C:\`, `\\?\C:\`, `\\server\share\`) dari path absolut.
pub(crate) fn drive_root(p: &Path) -> Option<PathBuf> {
    drive_key(p)?;
    let mut out = PathBuf::new();
    for c in p.components().take(2) {
        out.push(c.as_os_str());
    }
    Some(out)
}

/// Drive (atau share) tempat `p` berada terpasang dan bisa dibaca. Dipakai untuk membedakan "item sudah tidak ada"
/// dari "drive dilepas": yang kedua tidak boleh menutup entri riwayat (R-34).
pub(crate) fn drive_terpasang(p: &Path) -> bool {
    drive_root(p).is_none_or(|r| fs::metadata(r).is_ok())
}

pub(crate) const ALASAN_DRIVE_LEPAS: &str = "Drive tidak terpasang. Pasang lagi, lalu coba ulang.";

/// Komponen `p` di bawah `root` (keduanya dibandingkan lewat `kunci`). `None` bila `p`
/// bukan turunan ketat `root` atau memuat `.`/`..`.
pub(crate) fn rel_under(p: &Path, root: &Path) -> Option<PathBuf> {
    let (kp, kr) = (kunci(p), kunci(root));
    if kr.iter().any(|k| k == "..") || kp.len() <= kr.len() || kp[..kr.len()] != kr[..] {
        return None;
    }
    if p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return None;
    }
    let normal: Vec<_> = p.components().filter(|c| matches!(c, Component::Normal(_))).collect();
    let skip_root = kr.len() - usize::from(root.components().any(|c| matches!(c, Component::Prefix(_))));
    let mut out = PathBuf::new();
    for c in normal.get(skip_root..)? {
        out.push(c.as_os_str());
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Buang duplikat dan turunan folder yang juga terpilih (Review Focus 4), supaya tidak
/// ada item yang diproses dua kali. Urutan asli dipertahankan; yang pertama menang.
pub fn normalize_selection(t: Vec<Target>) -> Vec<Target> {
    let keys: Vec<Vec<String>> = t.iter().map(|x| kunci(&x.path)).collect();
    let mut chosen: HashSet<&[String]> = HashSet::new();
    let mut order: Vec<usize> = (0..t.len()).collect();
    order.sort_by_key(|&i| keys[i].len());
    let mut keep = vec![false; t.len()];
    for i in order {
        let k = &keys[i];
        if (1..=k.len()).any(|n| chosen.contains(&k[..n])) {
            continue;
        }
        chosen.insert(k.as_slice());
        keep[i] = true;
    }
    // Duplikat dengan kedalaman sama: `chosen` sudah memuat salinan pertama menurut urutan
    // stabil `sort_by_key`, jadi salinan berikutnya dibuang.
    t.into_iter().zip(keep).filter_map(|(x, k)| k.then_some(x)).collect()
}

/// Peta error IO ke alasan. 32 = sharing violation, 33 = lock violation.
pub(crate) fn alasan_io(e: &io::Error) -> SkipReason {
    match e.raw_os_error() {
        Some(32) | Some(33) => SkipReason::SedangDipakai(e.to_string()),
        Some(2) | Some(3) => SkipReason::Hilang,
        Some(5) => SkipReason::Gagal("Akses ditolak".into()),
        Some(17) => SkipReason::Gagal("Tujuan tidak berada di drive yang sama".into()),
        Some(183) | Some(80) => SkipReason::Gagal("Tujuan sudah ada".into()),
        Some(206) => SkipReason::Gagal("Path terlalu panjang".into()),
        Some(112) | Some(39) => SkipReason::Gagal("Ruang kosong di tujuan tidak cukup".into()),
        Some(c) => SkipReason::Gagal(format!("Gagal diproses (kode {c})")),
        None if e.kind() == io::ErrorKind::NotFound => SkipReason::Hilang,
        None => SkipReason::Gagal("Gagal diproses".into()),
    }
}

/// Cek ulang satu target tepat sebelum bertindak (Review Focus 2 dan 3):
/// - tidak ada: `Hilang`;
/// - file: ukuran atau waktu ubah beda dari hasil pindai: `BerubahSejakDipindai`;
/// - folder, tautan, reparse point: hanya waktu ubah yang dibandingkan (ukuran folder
///   adalah agregat pohon; menelusuri ulang terlalu mahal, dan placeholder cloud dihitung
///   0 B oleh pemindai). Perubahan isi file di dalam folder tidak terdeteksi di sini;
///   operasi Windows melaporkannya per item bila ada yang terkunci;
/// - file dibuka aplikasi lain tanpa izin berbagi hapus: `SedangDipakai`. Dicek dengan
///   membuka akses DELETE dan berbagi baca/tulis/hapus, tanpa mengikuti reparse point.
pub fn restat(t: &Target) -> Result<(), SkipReason> {
    let md = fs::symlink_metadata(&t.path).map_err(|e| alasan_io(&e))?;
    let mtime = crate::scan::waktu(&md).0;
    if md.is_dir() || is_reparse(&md) {
        return if mtime == t.mtime { Ok(()) } else { Err(SkipReason::BerubahSejakDipindai) };
    }
    if md.len() != t.size || mtime != t.mtime {
        return Err(SkipReason::BerubahSejakDipindai);
    }
    cek_tidak_dipakai(&t.path)
}

#[cfg(windows)]
fn cek_tidak_dipakai(p: &Path) -> Result<(), SkipReason> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    match fs::OpenOptions::new()
        .access_mode(DELETE)
        .share_mode(FILE_SHARE_ALL)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(p)
    {
        Ok(_) => Ok(()),
        Err(e) => Err(alasan_io(&e)),
    }
}

#[cfg(not(windows))]
fn cek_tidak_dipakai(_p: &Path) -> Result<(), SkipReason> {
    Ok(())
}
