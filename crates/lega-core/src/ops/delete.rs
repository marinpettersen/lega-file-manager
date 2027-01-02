//! Hapus aman (R-28 sampai R-34): ke Recycle Bin, karantina, kosongkan, urungkan.
//!
//! Jaminan keselamatan:
//! - **Tidak ada hapus permanen** di jalur hapus. Recycle Bin memakai crate `trash` 5.4,
//!   yang memanggil `ITransferSource::RecycleItem`: API ini HANYA mendaur; item yang tidak
//!   bisa didaur (terlalu besar, drive tanpa bin, path terlalu dalam) dibiarkan di tempatnya
//!   dan dilaporkan dengan kode `COPYENGINE_E_RECYCLE_*`. Berbeda dengan
//!   `IFileOperation::DeleteItem`, yang menghapus permanen diam-diam bila
//!   `FOF_NOCONFIRMATION` dipasang tanpa `FOF_WANTNUKEWARNING`. Sukses hanya diklaim bila
//!   path asal sudah tidak ada dan item baru muncul di bin (atau `RecycleItem` sukses).
//! - Setiap item yang didaur dicatat id-nya di Recycle Bin (`OpItem.to`), dari selisih isi
//!   bin sebelum dan sesudah. Urungkan memulihkan menurut id itu saja, jadi tidak pernah
//!   memulihkan penghapusan lain atas path yang sama.
//! - Hapus permanen hanya di `empty_quarantine` (path tercatat di entri itu saja, ketat di
//!   bawah `.lega-karantina\<waktu>\`, tanpa reparse point di leluhurnya, dan tidak pernah
//!   menelusuri reparse point) dan `empty_recycle_bin` (`SHEmptyRecycleBinW`), R-31/R-31a.
//! - Karantina hanya `MoveFileExW` tanpa `MOVEFILE_REPLACE_EXISTING` dan tanpa
//!   `MOVEFILE_COPY_ALLOWED`: tidak pernah menimpa, tidak pernah salin-lalu-hapus.
//! - COM dijalankan di thread khusus (apartment-threaded), jadi apartemen COM thread
//!   pemanggil tidak berpengaruh.

use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use super::movefs::MoveOpts;
use super::{
    OpError, OpReport, SkipReason, Target, ada, alasan_io, dengan_akhiran, drive_key, drive_root, is_dir_attr, is_reparse, kode_io, kunci,
    normalize_selection, rel_under, restat,
};
use crate::drives::{DriveInfo, recycle_batch_ok};
use crate::journal::{CatatanIsi, Journal, OpEntry, OpItem, OpKind, OpStatus};
use crate::protect::{ProtectCtx, is_protected};

/// Nama folder karantina di root drive.
pub const NAMA_KARANTINA: &str = ".lega-karantina";
const ALASAN_BIN_KOSONG: &str = "Recycle Bin sudah dikosongkan";
const ALASAN_KARANTINA_KOSONG: &str = "Karantina sudah dikosongkan";
const ALASAN_PINDAH_HILANG: &str = "Item sudah tidak ada di tujuan";
const ALASAN_PANIK: &str = "Proses Recycle Bin berhenti tak terduga";
/// Toleransi jam (detik) saat mencocokkan waktu hapus di Recycle Bin dengan waktu `begin`.
const TOLERANSI_WAKTU: i64 = 2;

/// Margin gerbang kapasitas: max(1 MiB, 1% total), untuk pembulatan alokasi dan proses
/// lain yang menulis ke bin pada saat yang sama.
pub fn margin_kapasitas(total: u64) -> u64 {
    (1u64 << 20).max(total / 100)
}

/// Apakah salah satu komponen path bernama `.lega-karantina`?
pub(crate) fn di_karantina(p: &Path) -> bool {
    p.components().any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().to_lowercase() == NAMA_KARANTINA))
}

/// Langkah 1 sampai 3: normalisasi, area terlindungi (backend, R-12/AC-7), cek ulang.
pub(super) fn saring(t: Vec<Target>, ctx: &ProtectCtx, skipped: &mut Vec<(PathBuf, SkipReason)>) -> Vec<Target> {
    let mut out = Vec::new();
    for x in normalize_selection(t) {
        if super::terlindungi_nyata(&x.path, ctx) {
            skipped.push((x.path, SkipReason::Terlindungi));
        } else if let Err(r) = restat(&x) {
            skipped.push((x.path, r));
        } else {
            out.push(x);
        }
    }
    out
}

pub(super) fn item_rencana(t: &Target, to: Option<PathBuf>) -> OpItem {
    OpItem { from: t.path.clone(), to, size: t.size, ok: false, error: None, dipulihkan: None }
}

/// Langkah 7: hasil per item ke laporan dan riwayat. Kegagalan `finish` tidak menghapus
/// hasil: dicatat di `journal_error`.
pub(super) fn selesaikan(j: &Journal, rep: &mut OpReport, items: Vec<OpItem>, hasil: Vec<Result<(), SkipReason>>, status: OpStatus) {
    let mut akhir = Vec::with_capacity(items.len());
    for (mut it, r) in items.into_iter().zip(hasil) {
        match r {
            Ok(()) => {
                it.ok = true;
                rep.bytes += it.size;
                rep.done.push(it.clone());
            }
            Err(s) => {
                it.error = Some(s.to_string());
                rep.skipped.push((it.from.clone(), s));
            }
        }
        akhir.push(it);
    }
    if let Err(e) = j.finish(rep.op_id, akhir, status) {
        rep.journal_error = Some(format!("Riwayat gagal diperbarui setelah operasi ({})", kode_io(&e)));
    }
}

// ---------------------------------------------------------------------------------------
// Recycle Bin: pencocokan id (fungsi murni, diuji dengan daftar bin sintetis)
// ---------------------------------------------------------------------------------------

/// Satu item Recycle Bin, lepas dari tipe `trash` supaya logika pencocokan bisa diuji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BinEntry {
    pub id: OsString,
    /// Path asli (induk asli + nama).
    pub original: PathBuf,
    pub time_deleted: i64,
}

/// Id item baru di bin untuk path dengan kunci `key`: item di `sesudah` yang tidak ada di
/// `sebelum` dan path aslinya cocok. Lebih dari satu (tidak mungkin dalam satu operasi
/// kecuali proses lain menghapus path yang sama bersamaan): `None`, jangan menebak.
pub(crate) fn id_baru(sebelum: &HashSet<OsString>, sesudah: &[BinEntry], key: &[String]) -> Option<OsString> {
    let mut cocok = sesudah.iter().filter(|b| !sebelum.contains(&b.id) && kunci(&b.original) == key);
    let pertama = cocok.next()?;
    cocok.next().is_none().then(|| pertama.id.clone())
}

/// Hasil mencari item riwayat di Recycle Bin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cocok {
    /// Indeks di daftar bin.
    Ada(usize),
    /// Tidak ada lagi di bin (dikosongkan atau dipulihkan di luar Lega).
    TidakAda,
    /// Tanpa id tercatat dan lebih dari satu kandidat: tidak bisa dipastikan.
    Ambigu,
}

/// Cari item riwayat di bin. Dengan id tercatat: hanya id itu (penghapusan lain atas path
/// yang sama tidak pernah dipilih). Tanpa id (entri `TidakSelesai` setelah crash, atau
/// daftar bin gagal dibaca saat hapus): satu-satunya kandidat dengan path asli `key` yang
/// dihapus tidak lebih awal dari `mulai`; lebih dari satu = `Ambigu`.
pub(crate) fn cocokkan_bin(id: Option<&OsStr>, key: &[String], mulai: i64, bin: &[BinEntry], dipakai: &HashSet<OsString>) -> Cocok {
    if let Some(id) = id {
        return bin.iter().position(|b| b.id == id && !dipakai.contains(&b.id)).map_or(Cocok::TidakAda, Cocok::Ada);
    }
    let mut cand = bin
        .iter()
        .enumerate()
        .filter(|(_, b)| !dipakai.contains(&b.id) && b.time_deleted >= mulai - TOLERANSI_WAKTU && kunci(&b.original) == key);
    match (cand.next(), cand.next()) {
        (None, _) => Cocok::TidakAda,
        (Some((i, _)), None) => Cocok::Ada(i),
        _ => Cocok::Ambigu,
    }
}

/// Hasil akhir satu item daur. `os` = hasil `RecycleItem` (atau error panik thread COM),
/// `hilang` = path asal sudah tidak ada, `ada_id` = item baru ditemukan di bin.
/// Thread COM yang panik direkonsiliasi: asal hilang dan item ada di bin = berhasil.
pub(crate) fn rekonsiliasi(os: Result<(), SkipReason>, hilang: bool, ada_id: bool) -> Result<(), SkipReason> {
    match os {
        Ok(()) if hilang => Ok(()),
        Ok(()) => Err(SkipReason::Gagal("Masih ada setelah dipindahkan ke Recycle Bin".into())),
        Err(_) if hilang && ada_id => Ok(()),
        Err(e) => Err(e),
    }
}

fn ke_entry(t: &platform::TrashItem) -> BinEntry {
    BinEntry { id: t.id.clone(), original: t.original_parent.join(&t.name), time_deleted: t.time_deleted }
}

/// Kunci pencocokan path asli di Recycle Bin: induk dikanonikkan bila masih ada (nama
/// pendek 8.3 dan `\\?\` disamakan dengan yang dicatat Windows).
fn kunci_asli(p: &Path) -> Vec<String> {
    match (p.parent().and_then(|d| fs::canonicalize(d).ok()), p.file_name()) {
        (Some(d), Some(n)) => kunci(&d.join(n)),
        _ => kunci(p),
    }
}

/// Pindahkan target ke Recycle Bin Windows (R-28). Tidak pernah memanggil API permanen.
///
/// Gerbang kapasitas (R-28a, AC-17a): target dikelompokkan per drive; per drive
/// `recycle_batch_ok(total + margin_kapasitas(total), &drive.recycle)` dipanggil SEKALI.
/// Bila ditolak, SEMUA target drive itu dilewati dengan `TerlaluBesarUntukRecycleBin`
/// (tidak sebagian). Drive yang tidak ada di `drives` juga ditolak (gagal tertutup).
/// Item di dalam `.lega-karantina` ditolak (dikosongkan lewat Riwayat, R-31).
/// UI menawarkan karantina untuk item `TerlaluBesarUntukRecycleBin` (Tugas 18).
///
/// `OpItem.to` tiap item yang berhasil = id item di Recycle Bin (dipakai `undo`); `None`
/// bila daftar bin tidak terbaca.
pub fn delete_to_recycle(t: Vec<Target>, drives: &[DriveInfo], ctx: &ProtectCtx, j: &Journal) -> Result<OpReport, OpError> {
    let mut rep = OpReport::default();
    let mut lolos = Vec::new();
    for x in saring(t, ctx, &mut rep.skipped) {
        if di_karantina(&x.path) {
            rep.skipped.push((x.path, SkipReason::Gagal("Item karantina dikosongkan lewat Riwayat".into())));
        } else {
            lolos.push(x);
        }
    }

    let mut total_per_drive: Vec<(Option<String>, u64)> = Vec::new();
    for x in &lolos {
        let k = drive_key(&x.path);
        match total_per_drive.iter_mut().find(|(d, _)| *d == k) {
            Some((_, n)) => *n = n.saturating_add(x.size),
            None => total_per_drive.push((k, x.size)),
        }
    }
    let ditolak: HashSet<Option<String>> = total_per_drive
        .into_iter()
        .filter(|(k, total)| {
            let drive = k.as_ref().and_then(|k| drives.iter().find(|d| drive_key(&d.root).as_ref() == Some(k)));
            !drive.is_some_and(|d| recycle_batch_ok(total.saturating_add(margin_kapasitas(*total)), &d.recycle))
        })
        .map(|(k, _)| k)
        .collect();

    let mut rencana = Vec::new();
    for x in lolos {
        if ditolak.contains(&drive_key(&x.path)) {
            rep.skipped.push((x.path, SkipReason::TerlaluBesarUntukRecycleBin));
        } else {
            rencana.push(x);
        }
    }
    if rencana.is_empty() {
        return Ok(rep);
    }

    let mut items: Vec<OpItem> = rencana.iter().map(|x| item_rencana(x, None)).collect();
    rep.op_id = j.begin(OpKind::Recycle, &items).map_err(OpError::Jurnal)?;

    let paths: Vec<PathBuf> = rencana.into_iter().map(|x| x.path).collect();
    let keys: Vec<Vec<String>> = paths.iter().map(|p| kunci_asli(p)).collect();
    let sebelum: Option<HashSet<OsString>> = platform::list_bin().ok().map(|v| v.iter().map(|t| t.id.clone()).collect());
    let os = platform::recycle_each(&paths);
    let sesudah: Option<Vec<BinEntry>> = platform::list_bin().ok().map(|v| v.iter().map(ke_entry).collect());

    let mut hasil = Vec::with_capacity(paths.len());
    for (((p, key), r), it) in paths.iter().zip(&keys).zip(os).zip(items.iter_mut()) {
        let id = match (&sebelum, &sesudah) {
            (Some(a), Some(b)) => id_baru(a, b, key),
            _ => None,
        };
        let hilang = matches!(fs::symlink_metadata(p), Err(e) if e.kind() == io::ErrorKind::NotFound);
        let r = rekonsiliasi(r, hilang, id.is_some());
        if r.is_ok() {
            it.to = id.map(PathBuf::from);
        }
        hasil.push(r);
    }
    selesaikan(j, &mut rep, items, hasil, OpStatus::Selesai);
    Ok(rep)
}

// ---------------------------------------------------------------------------------------
// Karantina
// ---------------------------------------------------------------------------------------

/// `yyyyMMdd-HHmmss` dari detik Unix, **UTC** (tanpa zona waktu, supaya tidak bergantung
/// pada pengaturan mesin; UI menampilkan waktu lokal dari riwayat).
pub fn format_waktu(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    // Hinnant, civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", sod / 3600, sod % 3600 / 60, sod % 60)
}

/// Apakah ada reparse point (symlink, junction, ...) di antara root drive dan `p`
/// (tidak termasuk `p` sendiri)? Dicek per komponen dengan `symlink_metadata`.
/// Komponen yang tidak ada: error `NotFound`.
fn reparse_di_leluhur(p: &Path) -> io::Result<bool> {
    let mut cur = PathBuf::new();
    let comps: Vec<_> = p.components().collect();
    for (i, c) in comps.iter().enumerate() {
        cur.push(c.as_os_str());
        if i + 1 == comps.len() {
            break;
        }
        if !matches!(c, Component::Normal(_)) {
            continue;
        }
        if is_reparse(&fs::symlink_metadata(&cur)?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Hapus folder kosong dari `dir` naik sampai (tidak termasuk) `stop`. Berhenti pada folder
/// pertama yang tidak kosong. Tidak pernah keluar dari `stop`.
fn rapikan_ke_atas(dir: Option<&Path>, stop: &Path) {
    let mut cur = dir.map(Path::to_path_buf);
    while let Some(d) = cur {
        if rel_under(&d, stop).is_none() || fs::remove_dir(&d).is_err() {
            break;
        }
        cur = d.parent().map(Path::to_path_buf);
    }
}

/// Hapus folder waktu dan `.lega-karantina` bila keduanya kosong. `remove_dir` pada
/// junction hanya menghapus tautannya.
fn rapikan_karantina(ts_dir: &Path) {
    if fs::remove_dir(ts_dir).is_ok()
        && let Some(k) = ts_dir.parent()
    {
        let _ = fs::remove_dir(k);
    }
}

/// Validasi bentuk path karantina: `to` harus tepat
/// `R\.lega-karantina\<nama>\<path from relatif terhadap R>` untuk suatu R yang menjadi
/// leluhur `from`. Mengembalikan folder waktu (`R\.lega-karantina\<nama>`). Murni.
pub(crate) fn karantina_sah(from: &Path, to: &Path, nama: &str) -> Option<PathBuf> {
    let komponen: Vec<_> = to.components().collect();
    let nama = nama.to_lowercase();
    for i in 0..komponen.len().saturating_sub(2) {
        let cocok = |k: &Component<'_>, s: &str| k.as_os_str().to_string_lossy().to_lowercase() == s;
        if !cocok(&komponen[i], NAMA_KARANTINA) || !cocok(&komponen[i + 1], &nama) {
            continue;
        }
        let root: PathBuf = komponen[..i].iter().collect();
        let ts_dir = root.join(NAMA_KARANTINA).join(komponen[i + 1].as_os_str());
        if let (Some(a), Some(b)) = (rel_under(from, &root), rel_under(to, &ts_dir))
            && kunci(&a) == kunci(&b)
        {
            return Some(ts_dir);
        }
    }
    None
}

/// Rencana tujuan karantina satu path (murni, tanpa menyentuh disk):
/// root (`akar` atau root drive `from`) -> path relatif -> tujuan
/// `root\.lega-karantina\<nama>\<relatif>` -> divalidasi ulang dengan `karantina_sah`.
/// Mengembalikan `(root, tujuan)`.
pub(crate) fn rencana_karantina(from: &Path, akar: Option<&Path>, nama: &str) -> Result<(PathBuf, PathBuf), SkipReason> {
    let tidak_bisa = || SkipReason::Gagal("Lokasi ini tidak bisa dikarantina".into());
    if di_karantina(from) {
        return Err(SkipReason::Gagal("Sudah berada di karantina".into()));
    }
    let root = match akar {
        Some(r) => r.to_path_buf(),
        None => drive_root(from).ok_or_else(tidak_bisa)?,
    };
    let rel = rel_under(from, &root).ok_or_else(tidak_bisa)?;
    let to = root.join(NAMA_KARANTINA).join(nama).join(rel);
    karantina_sah(from, &to, nama).ok_or_else(tidak_bisa)?;
    Ok((root, to))
}

/// Pindahkan target ke karantina (R-32): rename (satu volume, instan) ke
/// `<root drive>\.lega-karantina\<yyyyMMdd-HHmmss>\<path relatif terhadap root drive>`.
/// Waktu dari `now` (detik Unix, UTC). Folder waktu selalu milik satu operasi saja: bila
/// sudah ada (operasi lain di detik yang sama), dipakai `<waktu> (2)`, `(3)`, dst. Tidak
/// pernah menimpa, tidak pernah salin-lalu-hapus; rename gagal = item dilewati, sumber utuh.
pub fn quarantine(t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64) -> Result<OpReport, OpError> {
    karantina_impl(t, ctx, j, now, None)
}

/// Seperti `quarantine`, tetapi `.lega-karantina` dibuat di `root` (bukan root drive) dan
/// path relatif dihitung terhadap `root`. HANYA untuk test (supaya tidak menulis ke root
/// drive); kode produksi memakai `quarantine`.
#[doc(hidden)]
pub fn quarantine_in(t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64, root: &Path) -> Result<OpReport, OpError> {
    karantina_impl(t, ctx, j, now, Some(root))
}

fn karantina_impl(t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64, akar: Option<&Path>) -> Result<OpReport, OpError> {
    let mut rep = OpReport::default();
    let lolos = saring(t, ctx, &mut rep.skipped);
    let ts = format_waktu(now);

    // (target, root); nama folder waktu dipilih setelah semua root diketahui.
    let mut rencana: Vec<(Target, PathBuf)> = Vec::new();
    for x in lolos {
        match rencana_karantina(&x.path, akar, &ts) {
            Ok((root, _)) if is_protected(&root.join(NAMA_KARANTINA), ctx) => rep.skipped.push((x.path, SkipReason::Terlindungi)),
            Ok((root, _)) => rencana.push((x, root)),
            Err(s) => rep.skipped.push((x.path, s)),
        }
    }
    if rencana.is_empty() {
        return Ok(rep);
    }

    let mut akar_unik: Vec<PathBuf> = Vec::new();
    for (_, r) in &rencana {
        if !akar_unik.iter().any(|a| kunci(a) == kunci(r)) {
            akar_unik.push(r.clone());
        }
    }
    let nama = (1..=10_000u32)
        .map(|n| if n == 1 { ts.clone() } else { format!("{ts} ({n})") })
        .find(|nm| akar_unik.iter().all(|r| !ada(&r.join(NAMA_KARANTINA).join(nm))))
        .ok_or_else(|| OpError::Os("Folder karantina untuk waktu ini sudah penuh".into()))?;
    let ts_dir = |r: &Path| r.join(NAMA_KARANTINA).join(&nama);

    let mut items = Vec::with_capacity(rencana.len());
    let mut hasil_rencana = Vec::with_capacity(rencana.len());
    for (x, _) in &rencana {
        let r = rencana_karantina(&x.path, akar, &nama).map(|(_, to)| to);
        items.push(item_rencana(x, r.as_ref().ok().cloned()));
        hasil_rencana.push(r.map(|_| ()));
    }
    rep.op_id = j.begin(OpKind::Karantina { root: ts_dir(&akar_unik[0]) }, &items).map_err(OpError::Jurnal)?;

    // Buat folder waktu per root. `create_dir` (bukan `_all`) untuk folder waktu: bila sudah
    // ada (balapan), operasi ini tidak ikut memakainya. Folder karantina yang ternyata
    // tautan (junction/symlink) ditolak.
    let mut gagal_root: Vec<(Vec<String>, String)> = Vec::new();
    for r in &akar_unik {
        let k = r.join(NAMA_KARANTINA);
        let mut hasil = fs::create_dir_all(&k).and_then(|_| fs::create_dir(ts_dir(r)));
        if matches!(&hasil, Err(e) if e.kind() == io::ErrorKind::NotFound) {
            // `.lega-karantina` baru saja dirapikan proses lain: coba sekali lagi.
            hasil = fs::create_dir_all(&k).and_then(|_| fs::create_dir(ts_dir(r)));
        }
        let alasan = match hasil {
            Err(e) => Some(format!("Folder karantina tidak bisa dibuat ({})", alasan_io(&e))),
            Ok(()) => match reparse_di_leluhur(&ts_dir(r).join("x")) {
                Ok(false) => None,
                _ => Some("Folder karantina berupa tautan, tidak dipakai".into()),
            },
        };
        if let Some(a) = alasan {
            gagal_root.push((kunci(r), a));
        }
    }

    let mut hasil = Vec::with_capacity(items.len());
    for (((x, r), it), rh) in rencana.iter().zip(&items).zip(hasil_rencana) {
        if let Some((_, alasan)) = gagal_root.iter().find(|(k, _)| *k == kunci(r)) {
            hasil.push(Err(SkipReason::Gagal(alasan.clone())));
            continue;
        }
        let res = match (rh, &it.to) {
            (Ok(()), Some(to)) => {
                let res = to
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|_| platform::move_no_replace(&x.path, to))
                    .map_err(|e| alasan_io(&e));
                if res.is_err() {
                    rapikan_ke_atas(to.parent(), &ts_dir(r));
                }
                res
            }
            (Err(s), _) => Err(s),
            (Ok(()), None) => Err(SkipReason::Gagal("Lokasi ini tidak bisa dikarantina".into())),
        };
        hasil.push(res);
    }
    for r in &akar_unik {
        if gagal_root.iter().all(|(k, _)| *k != kunci(r)) {
            rapikan_karantina(&ts_dir(r)); // hanya terhapus bila tidak ada item yang masuk
        }
    }
    catat_isi(j, rep.op_id, &items, &hasil);
    selesaikan(j, &mut rep, items, hasil, OpStatus::Selesai);
    Ok(rep)
}

/// Catat isi yang baru masuk karantina, pembanding saat akan dikosongkan. Gagal menulis tidak menggagalkan operasi:
/// dialognya lalu hanya bisa membandingkan ukuran.
fn catat_isi<T, E>(j: &Journal, op_id: u64, items: &[OpItem], hasil: &[Result<T, E>]) {
    let mut catatan = Vec::new();
    let mut tak = Vec::new();
    for (i, (it, res)) in items.iter().zip(hasil).enumerate() {
        if let (Ok(_), Some(to)) = (res, &it.to)
            && let Ok(Some(s)) = telusur(to, &AtomicBool::new(false), &mut tak)
        {
            daftar_isi(i, Path::new(""), &s, &mut catatan);
        }
    }
    let _ = j.simpan_catatan_isi(op_id, &catatan);
}

fn nama_folder_waktu(e: &OpEntry) -> Option<String> {
    match &e.kind {
        OpKind::Karantina { root } => root.file_name().map(|n| n.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// Status yang boleh dikosongkan/diurungkan.
pub(super) fn cek_status(e: &OpEntry, tindakan: &str) -> Result<(), OpError> {
    match &e.status {
        OpStatus::Selesai | OpStatus::TidakSelesai => Ok(()),
        OpStatus::Berjalan => Err(OpError::TidakBerlaku("Operasi ini masih berjalan".into())),
        OpStatus::Diurungkan => Err(OpError::TidakBisaDiurungkan(format!("Operasi ini sudah diurungkan, tidak ada yang perlu {tindakan}"))),
        OpStatus::TidakBisaDiurungkan { alasan } => Err(OpError::TidakBisaDiurungkan(alasan.clone())),
    }
}

/// Indeks item yang mungkin masih perlu ditangani: yang `ok`, atau semua item bila
/// operasinya terputus (`TidakSelesai`: tidak ada progres per item, jangan menebak); yang
/// sudah dipulihkan urungkan sebelumnya, atau yang Recycle Bin drive-nya sudah dikosongkan
/// ([`mark_recycle_emptied`]), tidak termasuk.
pub(super) fn idx_relevan(e: &OpEntry) -> Vec<usize> {
    let semua = e.status == OpStatus::TidakSelesai;
    (0..e.items.len()).filter(|&i| {
        let it = &e.items[i];
        (semua || it.ok) && it.dipulihkan.is_none() && it.error.as_deref() != Some(ALASAN_BIN_KOSONG)
    }).collect()
}

/// Yang disebut dialog konfirmasi "Kosongkan Recycle Bin" (R-31a). `None` pada `bytes`/`items` = dialog menyebutnya
/// "Tidak tersedia".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinDiharapkan {
    pub volume: Option<String>,
    pub bytes: Option<u64>,
    pub items: Option<u64>,
}

/// Menolak bila media, ukuran, atau jumlah isi bin yang baru dibaca (`info`) tidak persis sama dengan yang disebut
/// dialog. Media yang identitasnya tidak diketahui selalu ditolak: tidak ada cara memastikan bin mana yang dikosongkan.
///
/// Yang **tidak** terlihat oleh pemeriksaan ini, karena Windows hanya memberi ukuran total dan jumlah item: isi yang
/// berganti dengan ukuran dan jumlah yang sama, perubahan selagi angkanya tidak terbaca (`None` di kedua sisi; dialognya
/// mengatakan hal ini), dan perubahan antara pembacaan ini dan `SHEmptyRecycleBinW`.
pub fn cek_isi_bin(info: Option<&DriveInfo>, harap: &BinDiharapkan) -> Result<(), OpError> {
    let tolak = |sebab: &str| Err(OpError::Berubah(format!("{sebab} Tidak ada yang dikosongkan.")));
    let Some(d) = info else { return tolak("Drive itu tidak terbaca.") };
    if d.volume.is_none() {
        return tolak("Media di drive itu tidak bisa dikenali.");
    }
    if d.volume != harap.volume {
        return tolak("Drive itu sekarang berisi media lain.");
    }
    let r = &d.recycle;
    if !r.supported || r.nuke_on_delete {
        return tolak("Recycle Bin drive itu sekarang tidak dipakai.");
    }
    let terbaca = !r.query_failed;
    if terbaca.then_some(r.size) != harap.bytes || terbaca.then_some(r.items) != harap.items {
        return tolak("Isi Recycle Bin sudah berubah.");
    }
    Ok(())
}

/// Item yang akan terkena bila entri ini dikosongkan atau diurungkan sekarang.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IsiOperasi {
    pub jumlah: usize,
    /// Karantina: ukuran file yang benar-benar ada di disk sekarang (yang terbaca); selain itu: menurut riwayat.
    pub bytes: u64,
    /// Karantina: jumlah file dan tautan yang terbaca.
    pub berkas: usize,
    /// Beberapa item pertama.
    pub sampel: Vec<OpItem>,
    /// Sidik kumpulan itu: berubah bila item atau isinya berubah. Hanya dibandingkan dalam satu proses.
    pub sidik: String,
    /// Bagian karantina yang tidak bisa dibaca (atau tidak boleh ditelusuri). Tidak ikut terhitung dan tidak dihapus.
    pub tak_terbaca: Vec<PathBuf>,
    /// File atau tautan yang tidak ada, atau lain, di catatan saat dipindahkan.
    pub ditambah: usize,
    /// File atau tautan yang tercatat tetapi sudah tidak ada di item yang masih ada.
    pub hilang: usize,
    /// Item pertama yang mendapat tambahan atau penggantian.
    pub ubah_di: Option<PathBuf>,
    /// Tanpa catatan isi: ukuran sebuah item berbeda dari ukuran di riwayat.
    pub ukuran_beda: bool,
}

const SAMPEL_ISI: usize = 5;

/// Isi item karantina sebagaimana diperiksa. Tautan (reparse point apa pun) tidak pernah ditelusuri.
enum Simpul {
    Berkas { bytes: u64, diubah: u64 },
    Tautan { diubah: u64 },
    Folder(BTreeMap<OsString, Simpul>),
    TakTerbaca,
}

/// Hasil [`periksa_karantina`]: hanya yang ada di sini yang boleh dihapus [`kosongkan_terperiksa`].
pub struct PeriksaKarantina {
    op_id: u64,
    pohon: Vec<(usize, Simpul)>,
    isi: IsiOperasi,
}

impl PeriksaKarantina {
    pub fn op_id(&self) -> u64 {
        self.op_id
    }

    pub fn isi(&self) -> &IsiOperasi {
        &self.isi
    }
}

fn waktu_ubah(md: &fs::Metadata) -> u64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64)
}

/// Folder yang lebih dalam dari ini disebut tak terbaca (jadi tidak dihapus): penelusurannya rekursif, dan tumpukan
/// thread latar hanya 2 MiB.
const KEDALAMAN_MAKS: usize = 200;

/// `Ok(None)` = tidak ada. `Err(())` = dibatalkan.
fn telusur(p: &Path, batal: &AtomicBool, tak: &mut Vec<PathBuf>) -> Result<Option<Simpul>, ()> {
    telusur_dalam(p, 0, batal, tak)
}

fn telusur_dalam(p: &Path, dalam: usize, batal: &AtomicBool, tak: &mut Vec<PathBuf>) -> Result<Option<Simpul>, ()> {
    if batal.load(Ordering::Relaxed) {
        return Err(());
    }
    let md = match fs::symlink_metadata(p) {
        Ok(md) => md,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => {
            tak.push(p.to_path_buf());
            return Ok(Some(Simpul::TakTerbaca));
        }
    };
    if is_reparse(&md) {
        return Ok(Some(Simpul::Tautan { diubah: waktu_ubah(&md) }));
    }
    if !md.is_dir() {
        return Ok(Some(Simpul::Berkas { bytes: md.len(), diubah: waktu_ubah(&md) }));
    }
    if dalam >= KEDALAMAN_MAKS {
        tak.push(p.to_path_buf());
        return Ok(Some(Simpul::TakTerbaca));
    }
    let mut anak = BTreeMap::new();
    let mut utuh = true;
    match fs::read_dir(p) {
        Ok(rd) => {
            for e in rd {
                let Ok(e) = e else {
                    utuh = false;
                    continue;
                };
                if let Some(s) = telusur_dalam(&e.path(), dalam + 1, batal, tak)? {
                    anak.insert(e.file_name(), s);
                }
            }
        }
        Err(_) => utuh = false,
    }
    if !utuh {
        tak.push(p.to_path_buf());
    }
    Ok(Some(Simpul::Folder(anak)))
}

/// File dan tautan di bawah `s`, dalam urutan yang tetap.
fn daftar_isi(item: usize, rel: &Path, s: &Simpul, out: &mut Vec<CatatanIsi>) {
    let catat = |tautan, bytes, diubah| CatatanIsi { item, path: rel.to_string_lossy().into_owned(), tautan, bytes, diubah };
    match s {
        Simpul::Berkas { bytes, diubah } => out.push(catat(false, *bytes, *diubah)),
        Simpul::Tautan { diubah } => out.push(catat(true, 0, *diubah)),
        Simpul::Folder(anak) => anak.iter().for_each(|(nama, s)| daftar_isi(item, &rel.join(nama), s, out)),
        Simpul::TakTerbaca => {}
    }
}

/// Bentuk pohon (termasuk folder kosong) untuk sidik.
fn sidik_pohon(s: &Simpul, h: &mut DefaultHasher) {
    match s {
        Simpul::Berkas { bytes, diubah } => (0u8, bytes, diubah).hash(h),
        Simpul::Tautan { diubah } => (1u8, diubah).hash(h),
        Simpul::Folder(anak) => {
            (2u8, anak.len()).hash(h);
            for (nama, s) in anak {
                nama.hash(h);
                sidik_pohon(s, h);
            }
        }
        Simpul::TakTerbaca => 3u8.hash(h),
    }
}

fn tambah_item(isi: &mut IsiOperasi, it: &OpItem) {
    isi.jumlah += 1;
    if isi.sampel.len() < SAMPEL_ISI {
        isi.sampel.push(it.clone());
    }
}

/// Isi entri pindah atau Recycle Bin menurut riwayat: kumpulan yang sama dengan yang dipakai urungkan (`idx_relevan`).
fn isi_menurut_riwayat(e: &OpEntry) -> IsiOperasi {
    let mut h = DefaultHasher::new();
    let mut isi = IsiOperasi::default();
    for i in idx_relevan(e) {
        let it = &e.items[i];
        (i, &it.from, &it.to, it.size).hash(&mut h);
        isi.bytes = isi.bytes.saturating_add(it.size);
        tambah_item(&mut isi, it);
    }
    isi.sidik = format!("{}-{:016x}", isi.jumlah, h.finish());
    isi
}

/// Baca isi nyata karantina entri `e` di disk. `None` = dibatalkan. Item yang file karantinanya tidak ada (belum sempat
/// dipindah, atau sudah dihapus) tidak dihitung.
fn periksa_entri(e: &OpEntry, j: &Journal, batal: &AtomicBool) -> Option<PeriksaKarantina> {
    let nama = nama_folder_waktu(e)?;
    let catatan = j.catatan_isi(e.id);
    let mut h = DefaultHasher::new();
    let mut isi = IsiOperasi::default();
    let mut pohon = Vec::new();
    for i in idx_relevan(e) {
        let it = &e.items[i];
        let Some(to) = &it.to else { continue };
        // Path yang tidak berbentuk karantina, atau lewat tautan, tidak ditelusuri.
        let sah = karantina_sah(&it.from, to, &nama).is_some();
        let simpul = match (sah, reparse_di_leluhur(to)) {
            (_, Err(err)) if err.kind() == io::ErrorKind::NotFound => continue,
            (true, Ok(false)) => match telusur(to, batal, &mut isi.tak_terbaca) {
                Ok(Some(s)) => s,
                Ok(None) => continue,
                Err(()) => return None,
            },
            _ => {
                if matches!(fs::symlink_metadata(to), Err(err) if err.kind() == io::ErrorKind::NotFound) {
                    continue;
                }
                isi.tak_terbaca.push(to.clone());
                Simpul::TakTerbaca
            }
        };
        (i, &it.from, to).hash(&mut h);
        sidik_pohon(&simpul, &mut h);
        let mut kini = Vec::new();
        daftar_isi(i, Path::new(""), &simpul, &mut kini);
        let bytes: u64 = kini.iter().map(|x| x.bytes).sum();
        match &catatan {
            Some(c) => {
                let dulu: HashSet<&CatatanIsi> = c.iter().filter(|x| x.item == i).collect();
                let baru = kini.iter().filter(|x| !dulu.contains(x)).count();
                let ada_kini: HashSet<&str> = kini.iter().map(|x| x.path.as_str()).collect();
                isi.ditambah += baru;
                isi.hilang += dulu.iter().filter(|x| !ada_kini.contains(x.path.as_str())).count();
                if baru > 0 && isi.ubah_di.is_none() {
                    isi.ubah_di = Some(to.clone());
                }
            }
            // Operasi terputus: ukuran riwayatnya ukuran rencana, tetap patut dibandingkan.
            None => isi.ukuran_beda |= bytes != it.size,
        }
        isi.bytes = isi.bytes.saturating_add(bytes);
        isi.berkas += kini.len();
        tambah_item(&mut isi, it);
        pohon.push((i, simpul));
    }
    isi.sidik = format!("{}-{}-{:016x}", isi.jumlah, isi.berkas, h.finish());
    Some(PeriksaKarantina { op_id: e.id, pohon, isi })
}

fn baca_entri(op_id: u64, j: &Journal) -> Result<OpEntry, OpError> {
    j.get(op_id).map_err(|e| OpError::Os(format!("Riwayat tidak terbaca ({})", kode_io(&e))))?.ok_or(OpError::EntriTidakAda(op_id))
}

/// Isi entri `op_id` untuk dialog konfirmasi (kosongkan dan urungkan). Karantina dibaca dari disk; `None` = dibatalkan.
pub fn isi_operasi(op_id: u64, j: &Journal, batal: &AtomicBool) -> Result<Option<IsiOperasi>, OpError> {
    let e = baca_entri(op_id, j)?;
    Ok(match e.kind {
        OpKind::Karantina { .. } => periksa_entri(&e, j, batal).map(|p| p.isi),
        _ => Some(isi_menurut_riwayat(&e)),
    })
}

/// Periksa isi karantina yang akan dikosongkan. `None` = dibatalkan. Entri yang tidak bisa dikosongkan ditolak di sini.
pub fn periksa_karantina(op_id: u64, j: &Journal, batal: &AtomicBool) -> Result<Option<PeriksaKarantina>, OpError> {
    let e = baca_entri(op_id, j)?;
    if nama_folder_waktu(&e).is_none() {
        return Err(OpError::TidakBerlaku("Entri ini bukan karantina".into()));
    }
    cek_status(&e, "dikosongkan")?;
    cek_drive_karantina(&e)?;
    Ok(periksa_entri(&e, j, batal))
}

/// Drive yang dilepas membuat isi karantina tampak hilang; mengosongkannya akan menutup entri padahal isinya masih ada.
fn cek_drive_karantina(e: &OpEntry) -> Result<(), OpError> {
    let lepas = idx_relevan(e).iter().any(|&i| e.items[i].to.as_deref().is_some_and(|to| !super::drive_terpasang(to)));
    if lepas { Err(OpError::TidakBerlaku(super::ALASAN_DRIVE_LEPAS.into())) } else { Ok(()) }
}

/// Menolak mengosongkan karantina bila isinya tidak lagi sama dengan yang disebut dialog (R-31).
pub fn cek_sidik(isi: &IsiOperasi, sidik: &str) -> Result<(), OpError> {
    if isi.sidik != sidik {
        return Err(OpError::Berubah("Isi karantina sudah berubah. Tidak ada yang dikosongkan.".into()));
    }
    Ok(())
}

/// Hapus permanen hanya yang tercantum di `s`. Yang tidak lagi persis sama (diganti, berubah, baru muncul) dibiarkan,
/// beserta folder yang memuatnya. Tidak pernah masuk ke tautan.
fn hapus_terperiksa(p: &Path, s: &Simpul, bytes: &mut u64) -> io::Result<()> {
    let md = fs::symlink_metadata(p)?;
    match s {
        Simpul::Berkas { bytes: n, diubah } => {
            if !is_reparse(&md) && md.is_file() && md.len() == *n && waktu_ubah(&md) == *diubah {
                hapus_file(p)?;
                *bytes += n;
            }
        }
        Simpul::Tautan { .. } => {
            if is_reparse(&md) {
                return if is_dir_attr(&md) { fs::remove_dir(p) } else { hapus_file(p) };
            }
        }
        Simpul::Folder(anak) => {
            if is_reparse(&md) || !md.is_dir() {
                return Ok(());
            }
            let mut galat = None;
            for (nama, s) in anak {
                match hapus_terperiksa(&p.join(nama), s, bytes) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => galat = galat.or(Some(e)),
                    _ => {}
                }
            }
            match hapus_folder(p) {
                Err(e) if e.kind() != io::ErrorKind::DirectoryNotEmpty => galat = galat.or(Some(e)),
                _ => {}
            }
            return galat.map_or(Ok(()), Err);
        }
        Simpul::TakTerbaca => {}
    }
    Ok(())
}

/// Hapus permanen satu pohon tanpa pernah masuk ke reparse point: symlink/junction dihapus
/// sebagai tautan (`remove_dir` untuk tautan folder), targetnya tidak disentuh.
pub(super) fn hapus_pohon(p: &Path, bytes: &mut u64) -> io::Result<()> {
    let md = fs::symlink_metadata(p)?;
    if is_reparse(&md) {
        return if is_dir_attr(&md) { fs::remove_dir(p) } else { hapus_file(p) };
    }
    if md.is_dir() {
        for e in fs::read_dir(p)? {
            hapus_pohon(&e?.path(), bytes)?;
        }
        return hapus_folder(p);
    }
    let n = md.len();
    hapus_file(p)?;
    *bytes += n;
    Ok(())
}

/// `remove_dir` untuk folder nyata; atribut read-only (mis. folder dengan ikon sendiri) dibuka dulu, dan dikembalikan
/// bila foldernya ternyata tidak terhapus.
fn hapus_folder(p: &Path) -> io::Result<()> {
    match fs::remove_dir(p) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            let md = fs::symlink_metadata(p)?;
            let semula = md.permissions();
            if is_reparse(&md) || !semula.readonly() {
                return Err(e);
            }
            let mut buka = semula.clone();
            #[allow(clippy::permissions_set_readonly_false)]
            buka.set_readonly(false);
            fs::set_permissions(p, buka)?;
            fs::remove_dir(p).inspect_err(|_| {
                let _ = fs::set_permissions(p, semula);
            })
        }
        r => r,
    }
}

/// `remove_file`; file read-only dibuka dulu atribut read-only-nya.
pub(super) fn hapus_file(p: &Path) -> io::Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            let mut perm = fs::symlink_metadata(p)?.permissions();
            if !perm.readonly() {
                return Err(e);
            }
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(p, perm)?;
            fs::remove_file(p)
        }
        r => r,
    }
}

/// Kosongkan karantina satu operasi (R-31, permanen; dialog konfirmasi ada di UI): periksa lalu
/// [`kosongkan_terperiksa`]. Shell memakai keduanya terpisah supaya sidiknya bisa dibandingkan di antaranya.
pub fn empty_quarantine(op_id: u64, ctx: &ProtectCtx, j: &Journal) -> Result<u64, OpError> {
    let p = periksa_karantina(op_id, j, &AtomicBool::new(false))?.ok_or_else(|| OpError::Os("Pemeriksaan karantina dibatalkan".into()))?;
    kosongkan_terperiksa(&p, ctx, j)
}

/// Hanya item relevan entri (yang `ok`, atau semua bila `TidakSelesai`; yang sudah dipulihkan tidak), dan di dalamnya
/// hanya yang tercantum di hasil periksa. Masing-masing harus berbentuk
/// `R\.lega-karantina\<folder waktu entri ini>\<path relatif asal>`, tidak terlindungi, dan tanpa reparse point di
/// leluhurnya (termasuk `.lega-karantina` dan folder waktu). Reparse point di dalam item tidak pernah ditelusuri.
/// Lalu folder kosong dirapikan dan status menjadi `TidakBisaDiurungkan { "Karantina sudah dikosongkan" }`.
/// Mengembalikan byte file yang dihapus. Bila ada item gagal/ditolak/tersisa: `SebagianGagal`, status tidak diubah
/// (yang tersisa masih bisa diurungkan/dikosongkan lagi).
pub fn kosongkan_terperiksa(p: &PeriksaKarantina, ctx: &ProtectCtx, j: &Journal) -> Result<u64, OpError> {
    let op_id = p.op_id;
    let e = baca_entri(op_id, j)?;
    let nama = nama_folder_waktu(&e).ok_or_else(|| OpError::TidakBerlaku("Entri ini bukan karantina".into()))?;
    cek_status(&e, "dikosongkan")?;

    let relevan = idx_relevan(&e);
    let mut bytes = 0u64;
    let mut gagal: Vec<(PathBuf, String)> = Vec::new();
    let mut ts_dirs: Vec<PathBuf> = Vec::new();
    for (i, simpul) in &p.pohon {
        if !relevan.contains(i) {
            continue;
        }
        let it = &e.items[*i];
        let Some(to) = &it.to else { continue };
        let Some(ts_dir) = karantina_sah(&it.from, to, &nama).filter(|_| !is_protected(to, ctx)) else {
            gagal.push((to.clone(), "Path di luar karantina, tidak dihapus".into()));
            continue;
        };
        match reparse_di_leluhur(to) {
            Ok(false) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Ok(true) | Err(_) => {
                gagal.push((to.clone(), "Ada tautan di jalur karantina, tidak dihapus".into()));
                continue;
            }
        }
        match hapus_terperiksa(to, simpul, &mut bytes) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => gagal.push((to.clone(), alasan_io(&err).to_string())),
            _ if fs::symlink_metadata(to).is_ok() => {
                gagal.push((to.clone(), "Ada isi yang baru, berubah, atau tidak terbaca; dibiarkan".into()));
            }
            _ => {}
        }
        rapikan_ke_atas(to.parent(), &ts_dir);
        if !ts_dirs.iter().any(|d| kunci(d) == kunci(&ts_dir)) {
            ts_dirs.push(ts_dir);
        }
    }
    for d in &ts_dirs {
        rapikan_karantina(d);
    }
    // Item yang muncul sesudah diperiksa (mis. menyusul masuk karantina) tidak boleh dianggap terkosongkan.
    for i in &relevan {
        let it = &e.items[*i];
        if let Some(to) = &it.to
            && !p.pohon.iter().any(|(k, _)| k == i)
            && fs::symlink_metadata(to).is_ok()
        {
            gagal.push((to.clone(), "Muncul sesudah diperiksa; dibiarkan".into()));
        }
    }
    // Drive dilepas di tengah jalan: item yang "tidak ada" belum tentu terhapus.
    if bytes == 0 {
        cek_drive_karantina(&e)?;
    } else if cek_drive_karantina(&e).is_err() {
        gagal.push((p.pohon.first().and_then(|(i, _)| e.items[*i].to.clone()).unwrap_or_default(), super::ALASAN_DRIVE_LEPAS.into()));
    }
    if !gagal.is_empty() {
        return Err(OpError::SebagianGagal { bytes, gagal });
    }
    j.set_status(op_id, OpStatus::TidakBisaDiurungkan { alasan: ALASAN_KARANTINA_KOSONG.into() })
        .map_err(|err| OpError::SudahKosong(format!("Karantina sudah dikosongkan, tetapi riwayat gagal diperbarui ({})", kode_io(&err))))?;
    Ok(bytes)
}

/// Tandai entri Recycle yang masih bisa diurungkan dan punya item di drive `drive` sebagai
/// `TidakBisaDiurungkan { "Recycle Bin sudah dikosongkan" }` (R-31a). Entri yang juga punya item di drive lain tetap
/// terbuka: hanya item drive ini yang ditandai (`OpItem.error`), sisanya masih bisa diurungkan (R-34). Mengembalikan
/// jumlah entri yang ditandai.
pub fn mark_recycle_emptied(drive: &Path, j: &Journal) -> io::Result<usize> {
    let key = drive_key(drive).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bukan root drive"))?;
    let mut n = 0;
    for e in j.list()? {
        if e.kind != OpKind::Recycle || cek_status(&e, "").is_err() {
            continue;
        }
        let relevan = idx_relevan(&e);
        let kena: Vec<usize> = relevan.iter().copied().filter(|&i| drive_key(&e.items[i].from).as_deref() == Some(key.as_str())).collect();
        if kena.is_empty() {
            continue;
        }
        if kena.len() == relevan.len() {
            j.set_status(e.id, OpStatus::TidakBisaDiurungkan { alasan: ALASAN_BIN_KOSONG.into() })?;
        } else {
            let mut items = e.items.clone();
            for i in kena {
                items[i].error = Some(ALASAN_BIN_KOSONG.into());
            }
            j.finish(e.id, items, e.status.clone())?;
        }
        n += 1;
    }
    Ok(n)
}

/// Kosongkan SELURUH Recycle Bin satu drive (R-31a, permanen, termasuk item di luar Lega;
/// dialog konfirmasi ada di UI). `SHEmptyRecycleBinW` dengan `SHERB_NOCONFIRMATION |
/// SHERB_NOPROGRESSUI | SHERB_NOSOUND`, lalu entri Recycle terkait ditandai tidak bisa
/// diurungkan. Mengembalikan ruang kosong drive sesudah dikurangi sebelum (byte), sumber
/// angka toast "N GB dibebaskan" (AC-17b).
pub fn empty_recycle_bin(drive: &Path, j: &Journal) -> Result<u64, OpError> {
    let root = drive_root(drive)
        .filter(|r| kunci(r) == kunci(drive))
        .ok_or_else(|| OpError::TidakBerlaku("Pilih root drive, misalnya C:\\".into()))?;
    let sebelum = platform::free_space(&root);
    platform::empty_bin(&root).map_err(OpError::Os)?;
    let sesudah = platform::free_space(&root);
    mark_recycle_emptied(&root, j)
        .map_err(|e| OpError::SudahKosong(format!("Recycle Bin sudah dikosongkan, tetapi riwayat gagal diperbarui ({})", kode_io(&e))))?;
    match (sebelum, sesudah) {
        (Some(a), Some(b)) => Ok(b.saturating_sub(a)),
        _ => Err(OpError::SudahKosong("Recycle Bin sudah dikosongkan, tetapi ruang kosong drive tidak bisa diukur".into())),
    }
}

// ---------------------------------------------------------------------------------------
// Urungkan
// ---------------------------------------------------------------------------------------

/// Hasil urungkan per item, untuk menentukan status akhir.
#[derive(Default)]
pub(super) struct Hitung {
    /// Item yang pulih pada urungkan ini: (indeks item, path pulih).
    pub(super) pulih: Vec<(usize, PathBuf)>,
    /// Gagal tapi masih bisa dicoba lagi (mis. path asal tidak bisa dibuat).
    pub(super) bisa_diulang: usize,
}

/// Pindahkan `dari` ke `asal`, atau `asal (2)`, `(3)`, ... bila terisi. Tidak pernah
/// menimpa (rename tanpa REPLACE_EXISTING; balapan "sudah ada" dicoba nama berikutnya).
fn pulihkan_rename(dari: &Path, asal: &Path) -> io::Result<PathBuf> {
    if let Some(p) = asal.parent() {
        fs::create_dir_all(p)?;
    }
    let folder = fs::symlink_metadata(dari).is_ok_and(|m| is_dir_attr(&m));
    for n in 1..=10_000 {
        let dest = dengan_akhiran(asal, n, folder);
        if ada(&dest) {
            continue;
        }
        match platform::move_no_replace(dari, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if matches!(e.raw_os_error(), Some(80) | Some(183)) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "semua nama pengganti sudah terpakai"))
}

pub(super) fn catat_pulih(rep: &mut OpReport, h: &mut Hitung, i: usize, it: &OpItem, dari: PathBuf, dest: PathBuf) {
    rep.bytes += it.size;
    if kunci(&dest) != kunci(&it.from) {
        rep.renamed.push((it.from.clone(), dest.clone()));
    }
    rep.done.push(OpItem { from: dari, to: Some(dest.clone()), size: it.size, ok: true, error: None, dipulihkan: None });
    h.pulih.push((i, dest));
}

fn undo_karantina(e: &OpEntry, nama: &str, rep: &mut OpReport, h: &mut Hitung) {
    let mut ts_dirs: Vec<PathBuf> = Vec::new();
    for i in idx_relevan(e) {
        let it = &e.items[i];
        let asal = it.from.clone();
        let Some(to) = it.to.clone() else {
            rep.skipped.push((asal, SkipReason::Gagal("Lokasi karantina tidak tercatat".into())));
            continue;
        };
        let Some(ts_dir) = karantina_sah(&asal, &to, nama) else {
            rep.skipped.push((asal, SkipReason::Gagal("Lokasi karantina tidak sah".into())));
            continue;
        };
        match fs::symlink_metadata(&to) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                if !super::drive_terpasang(&to) {
                    h.bisa_diulang += 1;
                    rep.skipped.push((asal, SkipReason::Gagal(super::ALASAN_DRIVE_LEPAS.into())));
                    continue;
                }
                // Item rencana entri terputus yang tidak sempat dipindah: masih di tempat asal.
                let alasan = if !it.ok && ada(&asal) { "Tidak pernah dipindahkan ke karantina" } else { ALASAN_KARANTINA_KOSONG };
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
        if !matches!(reparse_di_leluhur(&to), Ok(false)) {
            h.bisa_diulang += 1; // isinya masih ada; entri tidak boleh ditutup sebagai "sudah dikosongkan"
            rep.skipped.push((asal, SkipReason::Gagal("Ada tautan di jalur karantina, tidak dipulihkan".into())));
            continue;
        }
        match pulihkan_rename(&to, &asal) {
            Ok(dest) => {
                catat_pulih(rep, h, i, it, to.clone(), dest);
                rapikan_ke_atas(to.parent(), &ts_dir);
            }
            Err(err) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, alasan_io(&err)));
            }
        }
        if !ts_dirs.iter().any(|d| kunci(d) == kunci(&ts_dir)) {
            ts_dirs.push(ts_dir);
        }
    }
    for d in &ts_dirs {
        rapikan_karantina(d);
    }
}

fn undo_recycle(e: &OpEntry, rep: &mut OpReport, h: &mut Hitung) -> Result<(), OpError> {
    let idx = idx_relevan(e);
    if idx.is_empty() {
        return Ok(());
    }
    let isi_bin = platform::list_bin().map_err(OpError::Os)?;
    let entries: Vec<BinEntry> = isi_bin.iter().map(ke_entry).collect();
    let mut dipakai: HashSet<OsString> = HashSet::new();
    for i in idx {
        let it = &e.items[i];
        let asal = it.from.clone();
        let id = it.to.as_ref().map(|p| p.as_os_str());
        let pos = match cocokkan_bin(id, &kunci_asli(&asal), e.time, &entries, &dipakai) {
            Cocok::Ada(p) => p,
            Cocok::TidakAda if !super::drive_terpasang(&asal) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, SkipReason::Gagal(super::ALASAN_DRIVE_LEPAS.into())));
                continue;
            }
            Cocok::TidakAda => {
                rep.skipped.push((asal, SkipReason::Gagal(ALASAN_BIN_KOSONG.into())));
                continue;
            }
            Cocok::Ambigu => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, SkipReason::Gagal("Tidak bisa dipastikan item mana di Recycle Bin".into())));
                continue;
            }
        };
        dipakai.insert(entries[pos].id.clone());
        let mut bin_item = isi_bin[pos].clone();
        let dest = match asal.parent().map_or(Ok(()), fs::create_dir_all) {
            Ok(()) => (1..=10_000).map(|n| dengan_akhiran(&asal, n, false)).find(|d| !ada(d)),
            Err(err) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, alasan_io(&err)));
                continue;
            }
        };
        let Some(dest) = dest else {
            h.bisa_diulang += 1;
            rep.skipped.push((asal, SkipReason::Gagal("Semua nama pengganti sudah terpakai".into())));
            continue;
        };
        if let Some(n) = dest.file_name() {
            bin_item.name = n.to_os_string();
        }
        match platform::restore(bin_item) {
            Ok(()) if ada(&dest) => catat_pulih(rep, h, i, it, asal, dest),
            Ok(()) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, SkipReason::Gagal("Pemulihan dilaporkan berhasil tetapi file tidak ditemukan".into())));
            }
            Err(s) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, SkipReason::Gagal(s)));
            }
        }
    }
    Ok(())
}

/// Urungkan satu entri (R-34).
/// - Karantina: rename balik; bila path asal terisi, dipulihkan sebagai `nama (2)` dan
///   dilaporkan di `renamed`. Tidak pernah menimpa.
/// - Recycle: pulihkan menurut id Recycle Bin yang tercatat saat hapus (`OpItem.to`); id
///   yang sudah tidak ada = "Recycle Bin sudah dikosongkan". Tanpa id (entri terputus):
///   hanya bila tepat satu kandidat path asli yang dihapus setelah operasi dimulai.
/// - Pindah: Tugas 9.
///
/// Item yang pulih dicatat di riwayat (`OpItem.dipulihkan`), jadi urungkan ulang setelah
/// urungkan sebagian tidak menyentuh atau melaporkannya lagi. Status akhir: `Diurungkan`
/// bila tidak ada item yang masih bisa dicoba ulang dan minimal satu pulih (kapan pun);
/// `TidakBisaDiurungkan` bila tidak ada yang pulih; selain itu tidak berubah.
pub fn undo(op_id: u64, j: &Journal) -> Result<OpReport, OpError> {
    undo_with(op_id, j, &MoveOpts::default())
}

/// `undo` dengan opsi pindah (`force_copy` untuk menguji jalur antar drive).
pub fn undo_with(op_id: u64, j: &Journal, opts: &MoveOpts) -> Result<OpReport, OpError> {
    let e = j.get(op_id).map_err(|e| OpError::Os(format!("Riwayat tidak terbaca ({})", kode_io(&e))))?.ok_or(OpError::EntriTidakAda(op_id))?;
    cek_status(&e, "diurungkan")?;
    let mut rep = OpReport { op_id, ..OpReport::default() };
    let mut h = Hitung::default();
    let habis = match &e.kind {
        OpKind::Karantina { .. } => {
            let nama = nama_folder_waktu(&e).ok_or_else(|| OpError::TidakBerlaku("Entri karantina rusak".into()))?;
            undo_karantina(&e, &nama, &mut rep, &mut h);
            ALASAN_KARANTINA_KOSONG
        }
        OpKind::Recycle => {
            undo_recycle(&e, &mut rep, &mut h)?;
            ALASAN_BIN_KOSONG
        }
        OpKind::Move { .. } => {
            super::movefs::undo_move(&e, opts, &mut rep, &mut h);
            ALASAN_PINDAH_HILANG
        }
    };
    let pulih_dulu = e.items.iter().filter(|i| i.dipulihkan.is_some()).count();
    let status = if h.bisa_diulang > 0 {
        None
    } else if !h.pulih.is_empty() || pulih_dulu > 0 {
        Some(OpStatus::Diurungkan)
    } else if idx_relevan(&e).is_empty() {
        Some(OpStatus::TidakBisaDiurungkan { alasan: "Tidak ada item yang bisa dipulihkan".into() })
    } else {
        Some(OpStatus::TidakBisaDiurungkan { alasan: habis.into() })
    };
    let tulis = if h.pulih.is_empty() {
        status.map(|s| j.set_status(op_id, s))
    } else {
        let mut items = e.items.clone();
        for (i, dest) in &h.pulih {
            items[*i].dipulihkan = Some(dest.clone());
        }
        Some(j.finish(op_id, items, status.unwrap_or(e.status.clone())))
    };
    if let Some(Err(err)) = tulis {
        rep.journal_error = Some(format!("Riwayat gagal diperbarui setelah urungkan ({})", kode_io(&err)));
    }
    Ok(rep)
}

// ---------------------------------------------------------------------------------------
// Platform
// ---------------------------------------------------------------------------------------

#[cfg(windows)]
pub(super) mod platform {
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Path, PathBuf, Prefix};

    use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, MOVE_FILE_FLAGS, MoveFileExW};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_RECYCLE_BIN_NOT_FOUND, COPYENGINE_E_RECYCLE_FORCE_NUKE,
        COPYENGINE_E_RECYCLE_PATH_TOO_LONG, COPYENGINE_E_RECYCLE_SIZE_TOO_BIG, COPYENGINE_E_SHARING_VIOLATION_SRC,
        SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO, SHQueryRecycleBinW,
    };
    use windows::core::PCWSTR;

    use super::ALASAN_PANIK;
    use crate::ops::SkipReason;

    pub use trash::TrashItem;

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Bentuk `\\?\` supaya path > 260 karakter dan nama berakhiran titik/spasi aman.
    /// Path dengan `.`/`..` dibiarkan (bentuk verbatim tidak menguraikannya).
    fn verbatim(p: &Path) -> Vec<u16> {
        if p.components().any(|c| matches!(c, Component::CurDir | Component::ParentDir)) {
            return wide(p.as_os_str());
        }
        let s = p.as_os_str().to_string_lossy().replace('/', "\\");
        let v = match p.components().next() {
            Some(Component::Prefix(pr)) => match pr.kind() {
                Prefix::Disk(_) => format!("\\\\?\\{s}"),
                Prefix::UNC(..) => format!("\\\\?\\UNC\\{}", s.trim_start_matches('\\')),
                _ => return wide(p.as_os_str()),
            },
            _ => return wide(p.as_os_str()),
        };
        // Lossy hanya aman bila path memang Unicode valid.
        if p.to_str().is_some() { wide(OsStr::new(&v)) } else { wide(p.as_os_str()) }
    }

    fn win32_code(e: &windows::core::Error) -> i32 {
        let h = e.code().0 as u32;
        if h & 0xFFFF_0000 == 0x8007_0000 { (h & 0xFFFF) as i32 } else { h as i32 }
    }

    /// Rename satu volume tanpa menimpa dan tanpa salin (flag 0: tanpa
    /// `MOVEFILE_REPLACE_EXISTING`, tanpa `MOVEFILE_COPY_ALLOWED`). Beda volume: error 17.
    pub fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
        let (a, b) = (verbatim(from), verbatim(to));
        // SAFETY: kedua buffer nul-terminated dan hidup selama pemanggilan.
        unsafe { MoveFileExW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr()), MOVE_FILE_FLAGS(0)) }
            .map_err(|e| io::Error::from_raw_os_error(win32_code(&e)))
    }

    /// Jalankan `f` di thread khusus dengan COM apartment-threaded. `None` bila thread panik.
    fn di_thread_com<T: Send>(f: impl FnOnce() -> T + Send) -> Option<T> {
        std::thread::scope(|s| {
            s.spawn(|| {
                // SAFETY: inisialisasi COM thread ini; diimbangi CoUninitialize di bawah.
                let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let out = f();
                if init.is_ok() {
                    // SAFETY: mengimbangi CoInitializeEx yang sukses di thread yang sama.
                    unsafe { CoUninitialize() };
                }
                out
            })
            .join()
            .ok()
        })
    }

    /// Peta error `trash` ke alasan berbahasa Indonesia (teks OS tidak pernah ditampilkan).
    pub(crate) fn alasan_trash(e: trash::Error) -> SkipReason {
        const SHARING: i32 = 0x8007_0020_u32 as i32;
        const LOCK: i32 = 0x8007_0021_u32 as i32;
        const NOT_FOUND: [i32; 2] = [0x8007_0002_u32 as i32, 0x8007_0003_u32 as i32];
        const ACCESS: i32 = 0x8007_0005_u32 as i32;
        match e {
            trash::Error::Os { code, description } => match code {
                c if c == SHARING || c == LOCK || c == COPYENGINE_E_SHARING_VIOLATION_SRC.0 => SkipReason::SedangDipakai(description),
                c if c == COPYENGINE_E_RECYCLE_SIZE_TOO_BIG.0
                    || c == COPYENGINE_E_RECYCLE_FORCE_NUKE.0
                    || c == COPYENGINE_E_RECYCLE_BIN_NOT_FOUND.0 =>
                {
                    SkipReason::TerlaluBesarUntukRecycleBin
                }
                c if c == COPYENGINE_E_RECYCLE_PATH_TOO_LONG.0 => SkipReason::Gagal("Path terlalu panjang untuk Recycle Bin".into()),
                c if NOT_FOUND.contains(&c) => SkipReason::Hilang,
                c if c == ACCESS || c == COPYENGINE_E_ACCESS_DENIED_SRC.0 => SkipReason::Gagal("Akses ditolak".into()),
                c => SkipReason::Gagal(format!("Gagal dipindahkan ke Recycle Bin (kode {:#010x})", c as u32)),
            },
            trash::Error::CanonicalizePath { .. } | trash::Error::CouldNotAccess { .. } => SkipReason::Hilang,
            _ => SkipReason::Gagal("Gagal dipindahkan ke Recycle Bin".into()),
        }
    }

    /// "kode 0x...." dari error `trash`, tanpa teks OS.
    pub(crate) fn kode_trash(e: &trash::Error) -> String {
        match e {
            trash::Error::Os { code, .. } => format!("kode {:#010x}", *code as u32),
            trash::Error::RestoreCollision { .. } => "path asal sudah terisi".into(),
            _ => "kode tidak diketahui".into(),
        }
    }

    /// Daur tiap path satu per satu (hasil per item). Lewat `trash::delete` =
    /// `ITransferSource::RecycleItem`: tidak pernah menghapus permanen. Thread COM panik:
    /// semua item `Gagal`, lalu pemanggil merekonsiliasi dari isi bin.
    pub fn recycle_each(paths: &[PathBuf]) -> Vec<Result<(), SkipReason>> {
        di_thread_com(|| paths.iter().map(|p| trash::delete(p).map_err(alasan_trash)).collect::<Vec<_>>())
            .unwrap_or_else(|| paths.iter().map(|_| Err(SkipReason::Gagal(ALASAN_PANIK.into()))).collect())
    }

    pub fn list_bin() -> Result<Vec<TrashItem>, String> {
        di_thread_com(trash::os_limited::list)
            .ok_or_else(|| ALASAN_PANIK.to_string())?
            .map_err(|e| format!("Isi Recycle Bin tidak terbaca ({})", kode_trash(&e)))
    }

    /// Pulihkan satu item. `trash` menolak bila tujuan sudah ada (pengecekan awal); nama
    /// tujuan sudah dipilih bebas oleh pemanggil.
    pub fn restore(item: TrashItem) -> Result<(), String> {
        di_thread_com(|| trash::os_limited::restore_all([item]))
            .ok_or_else(|| ALASAN_PANIK.to_string())?
            .map_err(|e| format!("Gagal dipulihkan dari Recycle Bin ({})", kode_trash(&e)))
    }

    fn bin_items(root_w: &[u16]) -> Option<i64> {
        let mut q = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        // SAFETY: root_w nul-terminated; hanya membaca.
        unsafe { SHQueryRecycleBinW(PCWSTR(root_w.as_ptr()), &mut q) }.ok().map(|_| q.i64NumItems)
    }

    pub fn empty_bin(root: &Path) -> Result<(), String> {
        let w = wide(root.as_os_str());
        di_thread_com(|| {
            // SAFETY: w nul-terminated, hidup selama pemanggilan; tanpa jendela induk.
            match unsafe { SHEmptyRecycleBinW(None, PCWSTR(w.as_ptr()), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) } {
                Ok(()) => Ok(()),
                // Bin yang sudah kosong bisa melapor error; anggap sukses bila memang kosong.
                Err(_) if bin_items(&w) == Some(0) => Ok(()),
                Err(e) => Err(format!("Recycle Bin gagal dikosongkan (kode {:#010x})", e.code().0 as u32)),
            }
        })
        .unwrap_or_else(|| Err(ALASAN_PANIK.into()))
    }

    pub fn free_space(root: &Path) -> Option<u64> {
        let w = wide(root.as_os_str());
        let mut free = 0u64;
        // SAFETY: w nul-terminated; parameter opsional lain tidak dipakai.
        unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None) }.ok().map(|_| free)
    }
}

#[cfg(not(windows))]
pub(super) mod platform {
    use std::io;
    use std::path::{Path, PathBuf};

    use crate::ops::SkipReason;

    const TIDAK: &str = "Hanya tersedia di Windows";

    #[derive(Clone)]
    pub struct TrashItem {
        pub id: std::ffi::OsString,
        pub name: std::ffi::OsString,
        pub original_parent: PathBuf,
        pub time_deleted: i64,
    }

    pub fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
        if std::fs::symlink_metadata(to).is_ok() {
            return Err(io::Error::from_raw_os_error(17));
        }
        std::fs::rename(from, to)
    }
    pub fn recycle_each(paths: &[PathBuf]) -> Vec<Result<(), SkipReason>> {
        paths.iter().map(|_| Err(SkipReason::Gagal(TIDAK.into()))).collect()
    }
    pub fn list_bin() -> Result<Vec<TrashItem>, String> {
        Err(TIDAK.into())
    }
    pub fn restore(_item: TrashItem) -> Result<(), String> {
        Err(TIDAK.into())
    }
    pub fn empty_bin(_root: &Path) -> Result<(), String> {
        Err(TIDAK.into())
    }
    pub fn free_space(_root: &Path) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, orig: &str, t: i64) -> BinEntry {
        BinEntry { id: id.into(), original: PathBuf::from(orig), time_deleted: t }
    }
    fn set(ids: &[&str]) -> HashSet<OsString> {
        ids.iter().map(OsString::from).collect()
    }
    fn k(p: &str) -> Vec<String> {
        kunci(Path::new(p))
    }

    #[test]
    fn r34_id_baru_dari_selisih_isi_bin() {
        // Path yang sama sudah pernah dihapus (id lama ada sebelum): hanya id baru dipilih.
        let sebelum = set(&["lama"]);
        let sesudah = [e("lama", "C:\\data\\a.txt", 100), e("baru", "C:\\Data\\A.TXT", 200), e("lain", "C:\\data\\b.txt", 200)];
        assert_eq!(id_baru(&sebelum, &sesudah, &k("C:\\data\\a.txt")), Some("baru".into()));
        assert_eq!(id_baru(&sebelum, &sesudah, &k("C:\\data\\x.txt")), None);
        // Dua item baru untuk path sama (proses lain bersamaan): jangan menebak.
        let dua = [e("b1", "C:\\data\\a.txt", 200), e("b2", "C:\\data\\a.txt", 201)];
        assert_eq!(id_baru(&set(&[]), &dua, &k("C:\\data\\a.txt")), None);
    }

    #[test]
    fn r34_cocokkan_bin_menurut_id_bukan_hapus_terakhir() {
        // Operasi ini menghapus a.txt (id1); kemudian a.txt dibuat ulang dan dihapus lagi
        // (id2, lebih baru). Urungkan operasi ini harus memilih id1.
        let bin = [e("id1", "C:\\data\\a.txt", 100), e("id2", "C:\\data\\a.txt", 300)];
        let key = k("C:\\data\\a.txt");
        let kosong = HashSet::new();
        assert_eq!(cocokkan_bin(Some(OsStr::new("id1")), &key, 99, &bin, &kosong), Cocok::Ada(0));
        // Id tercatat sudah tidak ada: TidakAda, walau path sama masih ada di bin.
        assert_eq!(cocokkan_bin(Some(OsStr::new("id0")), &key, 99, &bin, &kosong), Cocok::TidakAda);
        assert_eq!(cocokkan_bin(Some(OsStr::new("id1")), &key, 99, &bin, &set(&["id1"])), Cocok::TidakAda);
        // Tanpa id: dua kandidat = ambigu; satu kandidat setelah mulai = ada; sebelum mulai diabaikan.
        assert_eq!(cocokkan_bin(None, &key, 99, &bin, &kosong), Cocok::Ambigu);
        assert_eq!(cocokkan_bin(None, &key, 200, &bin, &kosong), Cocok::Ada(1));
        assert_eq!(cocokkan_bin(None, &key, 400, &bin, &kosong), Cocok::TidakAda);
    }

    #[test]
    fn r28_rekonsiliasi_setelah_thread_com_panik() {
        let panik = || Err(SkipReason::Gagal(ALASAN_PANIK.into()));
        assert_eq!(rekonsiliasi(panik(), true, true), Ok(()), "asal hilang dan ada di bin = berhasil");
        assert!(rekonsiliasi(panik(), true, false).is_err(), "asal hilang tapi tidak di bin: jangan klaim");
        assert!(rekonsiliasi(panik(), false, true).is_err());
        assert_eq!(rekonsiliasi(Ok(()), true, false), Ok(()));
        assert!(rekonsiliasi(Ok(()), false, false).is_err(), "masih ada = gagal");
    }

    #[test]
    fn r32_rencana_karantina_root_drive_tanpa_disk() {
        let cases = [
            ("C:\\data\\sub\\a.txt", "C:\\", "C:\\.lega-karantina\\T\\data\\sub\\a.txt"),
            ("\\\\?\\C:\\data\\a.txt", "\\\\?\\C:\\", "\\\\?\\C:\\.lega-karantina\\T\\data\\a.txt"),
            ("\\\\server\\share\\x\\a.txt", "\\\\server\\share\\", "\\\\server\\share\\.lega-karantina\\T\\x\\a.txt"),
        ];
        for (from, root, to) in cases {
            let (r, t) = rencana_karantina(Path::new(from), None, "T").unwrap();
            assert_eq!(r, PathBuf::from(root), "{from}");
            assert_eq!(t, PathBuf::from(to), "{from}");
            let ts = karantina_sah(Path::new(from), &t, "T").expect("tujuan lolos validasi");
            assert_eq!(ts, PathBuf::from(root).join(NAMA_KARANTINA).join("T"));
        }
        // Root drive sendiri, path relatif, dan isi karantina ditolak.
        for bad in ["C:\\", "data\\a.txt", "C:\\.lega-karantina\\x\\a.txt", "C:\\data\\.LEGA-KARANTINA\\a"] {
            assert!(rencana_karantina(Path::new(bad), None, "T").is_err(), "{bad}");
        }
        // Validasi menolak tujuan yang tidak sesuai path asal atau nama folder waktu.
        assert!(karantina_sah(Path::new("C:\\data\\a.txt"), Path::new("C:\\.lega-karantina\\T\\data\\b.txt"), "T").is_none());
        assert!(karantina_sah(Path::new("C:\\data\\a.txt"), Path::new("C:\\.lega-karantina\\U\\data\\a.txt"), "T").is_none());
        assert!(karantina_sah(Path::new("C:\\data\\a.txt"), Path::new("D:\\.lega-karantina\\T\\data\\a.txt"), "T").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn r28a_alasan_trash_berbahasa_indonesia() {
        use windows::Win32::UI::Shell::{COPYENGINE_E_RECYCLE_FORCE_NUKE, COPYENGINE_E_RECYCLE_SIZE_TOO_BIG, COPYENGINE_E_SHARING_VIOLATION_SRC};
        let os = |c: i32| trash::Error::Os { code: c, description: "english text".into() };
        assert_eq!(platform::alasan_trash(os(COPYENGINE_E_RECYCLE_SIZE_TOO_BIG.0)), SkipReason::TerlaluBesarUntukRecycleBin);
        assert_eq!(platform::alasan_trash(os(COPYENGINE_E_RECYCLE_FORCE_NUKE.0)), SkipReason::TerlaluBesarUntukRecycleBin);
        assert!(matches!(platform::alasan_trash(os(COPYENGINE_E_SHARING_VIOLATION_SRC.0)), SkipReason::SedangDipakai(_)));
        assert!(matches!(platform::alasan_trash(os(0x8007_0020_u32 as i32)), SkipReason::SedangDipakai(_)));
        assert_eq!(platform::alasan_trash(os(0x8007_0002_u32 as i32)), SkipReason::Hilang);
        assert_eq!(platform::alasan_trash(os(0x8007_0005_u32 as i32)), SkipReason::Gagal("Akses ditolak".into()));
        let lain = platform::alasan_trash(os(0x8000_4005_u32 as i32)).to_string();
        assert_eq!(lain, "Gagal dipindahkan ke Recycle Bin (kode 0x80004005)");
        assert!(!lain.contains("english"));
        assert_eq!(platform::kode_trash(&os(0x8000_4005_u32 as i32)), "kode 0x80004005");
    }
}
