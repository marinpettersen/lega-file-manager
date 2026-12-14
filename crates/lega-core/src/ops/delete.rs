//! Hapus aman (R-28 sampai R-34): ke Recycle Bin, karantina, kosongkan, urungkan.
//!
//! Jaminan keselamatan:
//! - **Tidak ada hapus permanen** di jalur hapus. Recycle Bin memakai crate `trash` 5.4,
//!   yang memanggil `ITransferSource::RecycleItem`: API ini HANYA mendaur; item yang tidak
//!   bisa didaur (terlalu besar, drive tanpa bin, path terlalu dalam) dibiarkan di tempatnya
//!   dan dilaporkan dengan kode `COPYENGINE_E_RECYCLE_*`. Berbeda dengan
//!   `IFileOperation::DeleteItem`, yang menghapus permanen diam-diam bila
//!   `FOF_NOCONFIRMATION` dipasang tanpa `FOF_WANTNUKEWARNING`. Sukses hanya diklaim bila
//!   `RecycleItem` mengembalikan item baru di bin (windows-rs menolak pointer null) dan
//!   path asal memang sudah tidak ada.
//! - Hapus permanen hanya di `empty_quarantine` (path tercatat di entri itu saja, ketat di
//!   bawah `.lega-karantina\<waktu>\`, tidak pernah menelusuri reparse point) dan
//!   `empty_recycle_bin` (`SHEmptyRecycleBinW`), R-31/R-31a.
//! - Karantina hanya `MoveFileExW` tanpa `MOVEFILE_REPLACE_EXISTING` dan tanpa
//!   `MOVEFILE_COPY_ALLOWED`: tidak pernah menimpa, tidak pernah salin-lalu-hapus.
//! - COM dijalankan di thread khusus (apartment-threaded), jadi apartemen COM thread
//!   pemanggil tidak berpengaruh.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{
    OpError, OpReport, SkipReason, Target, alasan_io, drive_key, drive_root, is_dir_attr, is_reparse, kunci,
    normalize_selection, rel_under, restat,
};
use crate::drives::{DriveInfo, recycle_batch_ok};
use crate::journal::{Journal, OpEntry, OpItem, OpKind, OpStatus};
use crate::protect::{ProtectCtx, is_protected};

/// Nama folder karantina di root drive.
pub const NAMA_KARANTINA: &str = ".lega-karantina";
const ALASAN_BIN_KOSONG: &str = "Recycle Bin sudah dikosongkan";
const ALASAN_KARANTINA_KOSONG: &str = "Karantina sudah dikosongkan";
/// Toleransi jam (detik) saat mencocokkan waktu hapus di Recycle Bin dengan waktu `begin`.
const TOLERANSI_WAKTU: i64 = 2;

/// Margin gerbang kapasitas: max(1 MiB, 1% total), untuk pembulatan alokasi dan proses
/// lain yang menulis ke bin pada saat yang sama.
pub fn margin_kapasitas(total: u64) -> u64 {
    (1u64 << 20).max(total / 100)
}

/// Langkah 1 sampai 3: normalisasi, area terlindungi (backend, R-12/AC-7), cek ulang.
fn saring(t: Vec<Target>, ctx: &ProtectCtx, skipped: &mut Vec<(PathBuf, SkipReason)>) -> Vec<Target> {
    let mut out = Vec::new();
    for x in normalize_selection(t) {
        if is_protected(&x.path, ctx) {
            skipped.push((x.path, SkipReason::Terlindungi));
        } else if let Err(r) = restat(&x) {
            skipped.push((x.path, r));
        } else {
            out.push(x);
        }
    }
    out
}

fn item_rencana(t: &Target, to: Option<PathBuf>) -> OpItem {
    OpItem { from: t.path.clone(), to, size: t.size, ok: false, error: None }
}

/// Langkah 7: hasil per item ke laporan dan riwayat. Kegagalan `finish` tidak menghapus
/// hasil: dicatat di `journal_error`.
fn selesaikan(j: &Journal, rep: &mut OpReport, items: Vec<OpItem>, hasil: Vec<Result<(), SkipReason>>) {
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
    if let Err(e) = j.finish(rep.op_id, akhir, OpStatus::Selesai) {
        rep.journal_error = Some(format!("Riwayat gagal diperbarui setelah operasi: {e}"));
    }
}

/// Pindahkan target ke Recycle Bin Windows (R-28). Tidak pernah memanggil API permanen.
///
/// Gerbang kapasitas (R-28a, AC-17a): target dikelompokkan per drive; per drive
/// `recycle_batch_ok(total + margin_kapasitas(total), &drive.recycle)` dipanggil SEKALI.
/// Bila ditolak, SEMUA target drive itu dilewati dengan `TerlaluBesarUntukRecycleBin`
/// (tidak sebagian). Drive yang tidak ada di `drives` juga ditolak (gagal tertutup).
/// UI menawarkan karantina untuk item ini (Tugas 18).
pub fn delete_to_recycle(t: Vec<Target>, drives: &[DriveInfo], ctx: &ProtectCtx, j: &Journal) -> Result<OpReport, OpError> {
    let mut rep = OpReport::default();
    let lolos = saring(t, ctx, &mut rep.skipped);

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

    let items: Vec<OpItem> = rencana.iter().map(|x| item_rencana(x, None)).collect();
    rep.op_id = j.begin(OpKind::Recycle, &items).map_err(OpError::Jurnal)?;

    let paths: Vec<PathBuf> = rencana.into_iter().map(|x| x.path).collect();
    let hasil = platform::recycle_each(&paths)
        .into_iter()
        .zip(&paths)
        .map(|(r, p)| {
            r?;
            // Sukses hanya bila path asal benar-benar sudah tidak ada.
            match fs::symlink_metadata(p) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                _ => Err(SkipReason::Gagal("Masih ada setelah dipindahkan ke Recycle Bin".into())),
            }
        })
        .collect();
    selesaikan(j, &mut rep, items, hasil);
    Ok(rep)
}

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

/// `a.txt` -> `a (n).txt`; n = 1 berarti nama asli (aturan R-25).
fn dengan_akhiran(p: &Path, n: u32) -> PathBuf {
    if n <= 1 {
        return p.to_path_buf();
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let nama = match p.extension() {
        Some(ext) if !stem.is_empty() => format!("{stem} ({n}).{}", ext.to_string_lossy()),
        _ => format!("{} ({n})", p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()),
    };
    p.with_file_name(nama)
}

fn ada(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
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

/// Hapus folder waktu dan `.lega-karantina` bila keduanya kosong.
fn rapikan_karantina(ts_dir: &Path) {
    if fs::remove_dir(ts_dir).is_ok()
        && let Some(k) = ts_dir.parent()
    {
        let _ = fs::remove_dir(k);
    }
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
/// path relatif dihitung terhadap `root`. Target di luar `root` dilewati. Untuk test (tidak
/// menulis ke root drive) dan pemanggil yang perlu lokasi khusus di volume yang sama.
pub fn quarantine_in(t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64, root: &Path) -> Result<OpReport, OpError> {
    karantina_impl(t, ctx, j, now, Some(root))
}

fn karantina_impl(t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64, akar: Option<&Path>) -> Result<OpReport, OpError> {
    let mut rep = OpReport::default();
    let lolos = saring(t, ctx, &mut rep.skipped);

    // (target, root, path relatif)
    let mut rencana: Vec<(Target, PathBuf, PathBuf)> = Vec::new();
    for x in lolos {
        let root = match akar {
            Some(r) => Some(r.to_path_buf()),
            None => drive_root(&x.path),
        };
        let rel = root.as_ref().and_then(|r| rel_under(&x.path, r));
        match (root, rel) {
            (Some(root), Some(rel)) => {
                let pertama = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
                if pertama.as_deref() == Some(NAMA_KARANTINA) {
                    rep.skipped.push((x.path, SkipReason::Gagal("Sudah berada di karantina".into())));
                } else {
                    rencana.push((x, root, rel));
                }
            }
            _ => rep.skipped.push((x.path, SkipReason::Gagal("Lokasi ini tidak bisa dikarantina".into()))),
        }
    }
    if rencana.is_empty() {
        return Ok(rep);
    }

    let mut akar_unik: Vec<PathBuf> = Vec::new();
    for (_, r, _) in &rencana {
        if !akar_unik.iter().any(|a| kunci(a) == kunci(r)) {
            akar_unik.push(r.clone());
        }
    }
    let ts = format_waktu(now);
    let nama = (1..=10_000u32)
        .map(|n| if n == 1 { ts.clone() } else { format!("{ts} ({n})") })
        .find(|nm| akar_unik.iter().all(|r| !ada(&r.join(NAMA_KARANTINA).join(nm))))
        .ok_or_else(|| OpError::Os("Folder karantina untuk waktu ini sudah penuh".into()))?;
    let ts_dir = |r: &Path| r.join(NAMA_KARANTINA).join(&nama);

    let items: Vec<OpItem> = rencana.iter().map(|(x, r, rel)| item_rencana(x, Some(ts_dir(r).join(rel)))).collect();
    rep.op_id = j.begin(OpKind::Karantina { root: ts_dir(&akar_unik[0]) }, &items).map_err(OpError::Jurnal)?;

    // Buat folder waktu per root. `create_dir` (bukan `_all`) untuk folder waktu: bila sudah
    // ada (balapan), operasi ini tidak ikut memakainya.
    let mut gagal_root: Vec<(Vec<String>, String)> = Vec::new();
    for r in &akar_unik {
        let k = r.join(NAMA_KARANTINA);
        let mut hasil = fs::create_dir_all(&k).and_then(|_| fs::create_dir(ts_dir(r)));
        if matches!(&hasil, Err(e) if e.kind() == io::ErrorKind::NotFound) {
            // `.lega-karantina` baru saja dirapikan proses lain: coba sekali lagi.
            hasil = fs::create_dir_all(&k).and_then(|_| fs::create_dir(ts_dir(r)));
        }
        if let Err(e) = hasil {
            gagal_root.push((kunci(r), format!("Folder karantina tidak bisa dibuat ({})", alasan_io(&e))));
        }
    }

    let mut hasil = Vec::with_capacity(items.len());
    for ((x, r, _), it) in rencana.iter().zip(&items) {
        let to = it.to.as_deref().expect("rencana karantina selalu punya tujuan");
        if let Some((_, alasan)) = gagal_root.iter().find(|(k, _)| *k == kunci(r)) {
            hasil.push(Err(SkipReason::Gagal(alasan.clone())));
            continue;
        }
        let res = to
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| platform::move_no_replace(&x.path, to))
            .map_err(|e| alasan_io(&e));
        if res.is_err() {
            rapikan_ke_atas(to.parent(), &ts_dir(r));
        }
        hasil.push(res);
    }
    for r in &akar_unik {
        if gagal_root.iter().all(|(k, _)| *k != kunci(r)) {
            rapikan_karantina(&ts_dir(r)); // hanya terhapus bila tidak ada item yang masuk
        }
    }
    selesaikan(j, &mut rep, items, hasil);
    Ok(rep)
}

/// Validasi bentuk path karantina tercatat: `to` harus tepat
/// `R\.lega-karantina\<nama>\<path from relatif terhadap R>` untuk suatu R yang menjadi
/// leluhur `from`. Mengembalikan folder waktu (`R\.lega-karantina\<nama>`).
fn karantina_sah(from: &Path, to: &Path, nama: &str) -> Option<PathBuf> {
    let komponen: Vec<_> = to.components().collect();
    let nama = nama.to_lowercase();
    for i in 0..komponen.len().saturating_sub(2) {
        let cocok = |k: &std::path::Component<'_>, s: &str| k.as_os_str().to_string_lossy().to_lowercase() == s;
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

fn nama_folder_waktu(e: &OpEntry) -> Option<String> {
    match &e.kind {
        OpKind::Karantina { root } => root.file_name().map(|n| n.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// Status yang boleh dikosongkan/diurungkan.
fn cek_status(e: &OpEntry, tindakan: &str) -> Result<(), OpError> {
    match &e.status {
        OpStatus::Selesai | OpStatus::TidakSelesai => Ok(()),
        OpStatus::Berjalan => Err(OpError::TidakBerlaku("Operasi ini masih berjalan".into())),
        OpStatus::Diurungkan => Err(OpError::TidakBisaDiurungkan(format!("Operasi ini sudah diurungkan, tidak ada yang perlu {tindakan}"))),
        OpStatus::TidakBisaDiurungkan { alasan } => Err(OpError::TidakBisaDiurungkan(alasan.clone())),
    }
}

/// Item yang mungkin masih perlu ditangani: yang `ok`, atau semua item bila operasinya
/// terputus (`TidakSelesai`: tidak ada progres per item, jangan menebak).
fn item_relevan(e: &OpEntry) -> Vec<OpItem> {
    let semua = e.status == OpStatus::TidakSelesai;
    e.items.iter().filter(|i| semua || i.ok).cloned().collect()
}

/// Hapus permanen satu pohon tanpa pernah masuk ke reparse point: symlink/junction dihapus
/// sebagai tautan (`remove_dir` untuk tautan folder), targetnya tidak disentuh.
fn hapus_pohon(p: &Path, bytes: &mut u64) -> io::Result<()> {
    let md = fs::symlink_metadata(p)?;
    if is_reparse(&md) {
        return if is_dir_attr(&md) { fs::remove_dir(p) } else { hapus_file(p) };
    }
    if md.is_dir() {
        for e in fs::read_dir(p)? {
            hapus_pohon(&e?.path(), bytes)?;
        }
        return fs::remove_dir(p);
    }
    let n = md.len();
    hapus_file(p)?;
    *bytes += n;
    Ok(())
}

/// `remove_file`; file read-only dibuka dulu atribut read-only-nya.
fn hapus_file(p: &Path) -> io::Result<()> {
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

/// Kosongkan karantina satu operasi (R-31, permanen; dialog konfirmasi ada di UI).
///
/// Hanya path yang tercatat di item entri `op_id` yang dihapus, dan masing-masing harus
/// berbentuk `R\.lega-karantina\<folder waktu entri ini>\<path relatif asal>` serta tidak
/// terlindungi. Reparse point tidak pernah ditelusuri. Lalu folder kosong dirapikan dan
/// status menjadi `TidakBisaDiurungkan { "Karantina sudah dikosongkan" }`. Mengembalikan
/// byte file yang dihapus. Bila ada item gagal: `SebagianGagal`, status tidak diubah
/// (item yang tersisa masih bisa diurungkan/dikosongkan lagi).
pub fn empty_quarantine(op_id: u64, ctx: &ProtectCtx, j: &Journal) -> Result<u64, OpError> {
    let e = j.get(op_id).map_err(|e| OpError::Os(format!("Riwayat tidak terbaca ({e})")))?.ok_or(OpError::EntriTidakAda(op_id))?;
    let nama = nama_folder_waktu(&e).ok_or_else(|| OpError::TidakBerlaku("Entri ini bukan karantina".into()))?;
    cek_status(&e, "dikosongkan")?;

    let mut bytes = 0u64;
    let mut gagal: Vec<(PathBuf, String)> = Vec::new();
    let mut ts_dirs: Vec<PathBuf> = Vec::new();
    for it in &e.items {
        let Some(to) = &it.to else { continue };
        let Some(ts_dir) = karantina_sah(&it.from, to, &nama).filter(|_| !is_protected(to, ctx)) else {
            gagal.push((to.clone(), "Path di luar karantina, tidak dihapus".into()));
            continue;
        };
        match hapus_pohon(to, &mut bytes) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => gagal.push((to.clone(), alasan_io(&err).to_string())),
        }
        rapikan_ke_atas(to.parent(), &ts_dir);
        if !ts_dirs.iter().any(|d| kunci(d) == kunci(&ts_dir)) {
            ts_dirs.push(ts_dir);
        }
    }
    for d in &ts_dirs {
        rapikan_karantina(d);
    }
    if !gagal.is_empty() {
        return Err(OpError::SebagianGagal { bytes, gagal });
    }
    j.set_status(op_id, OpStatus::TidakBisaDiurungkan { alasan: ALASAN_KARANTINA_KOSONG.into() })
        .map_err(|err| OpError::Os(format!("Karantina sudah dikosongkan, tetapi riwayat gagal diperbarui ({err})")))?;
    Ok(bytes)
}

/// Tandai entri Recycle yang masih bisa diurungkan dan punya item di drive `drive` sebagai
/// `TidakBisaDiurungkan { "Recycle Bin sudah dikosongkan" }` (R-31a). Mengembalikan jumlah
/// entri yang ditandai.
pub fn mark_recycle_emptied(drive: &Path, j: &Journal) -> io::Result<usize> {
    let key = drive_key(drive).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bukan root drive"))?;
    let mut n = 0;
    for e in j.list()? {
        if e.kind != OpKind::Recycle || cek_status(&e, "").is_err() {
            continue;
        }
        if item_relevan(&e).iter().any(|i| drive_key(&i.from).as_deref() == Some(key.as_str())) {
            j.set_status(e.id, OpStatus::TidakBisaDiurungkan { alasan: ALASAN_BIN_KOSONG.into() })?;
            n += 1;
        }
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
        .map_err(|e| OpError::Os(format!("Recycle Bin sudah dikosongkan, tetapi riwayat gagal diperbarui ({e})")))?;
    match (sebelum, sesudah) {
        (Some(a), Some(b)) => Ok(b.saturating_sub(a)),
        _ => Err(OpError::Os("Recycle Bin sudah dikosongkan, tetapi ruang kosong drive tidak bisa diukur".into())),
    }
}

/// Hasil urungkan per item, untuk menentukan status akhir.
#[derive(Default)]
struct Hitung {
    pulih: usize,
    /// Gagal tapi masih bisa dicoba lagi (mis. path asal tidak bisa dibuat).
    bisa_diulang: usize,
}

/// Pindahkan `dari` ke `asal`, atau `asal (2)`, `(3)`, ... bila terisi. Tidak pernah
/// menimpa (rename tanpa REPLACE_EXISTING; balapan "sudah ada" dicoba nama berikutnya).
fn pulihkan_rename(dari: &Path, asal: &Path) -> io::Result<PathBuf> {
    if let Some(p) = asal.parent() {
        fs::create_dir_all(p)?;
    }
    for n in 1..=10_000 {
        let dest = dengan_akhiran(asal, n);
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

fn undo_karantina(e: &OpEntry, nama: &str, rep: &mut OpReport, h: &mut Hitung) {
    let mut ts_dirs: Vec<PathBuf> = Vec::new();
    for it in item_relevan(e) {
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
                rep.skipped.push((asal, SkipReason::Gagal(ALASAN_KARANTINA_KOSONG.into())));
                continue;
            }
            Err(err) => {
                h.bisa_diulang += 1;
                rep.skipped.push((asal, alasan_io(&err)));
                continue;
            }
            Ok(_) => {}
        }
        match pulihkan_rename(&to, &asal) {
            Ok(dest) => {
                h.pulih += 1;
                rep.bytes += it.size;
                if kunci(&dest) != kunci(&asal) {
                    rep.renamed.push((asal.clone(), dest.clone()));
                }
                rep.done.push(OpItem { from: to.clone(), to: Some(dest), size: it.size, ok: true, error: None });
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

/// Kunci pencocokan path asli di Recycle Bin: induk dikanonikkan bila masih ada (nama
/// pendek 8.3 dan `\\?\` disamakan dengan yang dicatat Windows).
fn kunci_asli(p: &Path) -> Vec<String> {
    match (p.parent().and_then(|d| fs::canonicalize(d).ok()), p.file_name()) {
        (Some(d), Some(n)) => kunci(&d.join(n)),
        _ => kunci(p),
    }
}

fn undo_recycle(e: &OpEntry, rep: &mut OpReport, h: &mut Hitung) -> Result<(), OpError> {
    let items = item_relevan(e);
    if items.is_empty() {
        return Ok(());
    }
    let mut isi_bin = platform::list_bin().map_err(OpError::Os)?;
    for it in items {
        let asal = it.from.clone();
        let k = kunci_asli(&asal);
        // Cocokkan path asli, hanya yang dihapus setelah operasi ini dimulai; ambil yang
        // paling akhir. Satu item bin tidak dipakai dua kali.
        let pilih = isi_bin
            .iter()
            .enumerate()
            .filter(|(_, b)| b.time_deleted >= e.time - TOLERANSI_WAKTU && kunci(&b.original_parent.join(&b.name)) == k)
            .max_by_key(|(_, b)| b.time_deleted)
            .map(|(i, _)| i);
        let Some(i) = pilih else {
            rep.skipped.push((asal, SkipReason::Gagal(ALASAN_BIN_KOSONG.into())));
            continue;
        };
        let mut bin_item = isi_bin.swap_remove(i);
        let dest = match asal.parent().map_or(Ok(()), fs::create_dir_all) {
            Ok(()) => (1..=10_000).map(|n| dengan_akhiran(&asal, n)).find(|d| !ada(d)),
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
            Ok(()) if ada(&dest) => {
                h.pulih += 1;
                rep.bytes += it.size;
                if kunci(&dest) != kunci(&asal) {
                    rep.renamed.push((asal.clone(), dest.clone()));
                }
                rep.done.push(OpItem { from: asal, to: Some(dest), size: it.size, ok: true, error: None });
            }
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
/// - Recycle: cari di Recycle Bin menurut path asli dan waktu hapus terakhir (tidak lebih
///   awal dari mulainya operasi), lalu pulihkan hanya item operasi ini.
/// - Pindah: Tugas 9.
///
/// Status akhir: `Diurungkan` bila tidak ada item yang masih bisa dicoba ulang dan minimal
/// satu pulih; `TidakBisaDiurungkan` bila tidak ada yang pulih (bin/karantina sudah
/// dikosongkan); selain itu tidak berubah (urungkan sebagian, bisa diulang).
pub fn undo(op_id: u64, j: &Journal) -> Result<OpReport, OpError> {
    let e = j.get(op_id).map_err(|e| OpError::Os(format!("Riwayat tidak terbaca ({e})")))?.ok_or(OpError::EntriTidakAda(op_id))?;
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
        OpKind::Move { .. } => return Err(OpError::TidakBerlaku("Urungkan pindah belum tersedia".into())),
    };
    let status = if h.bisa_diulang > 0 {
        None
    } else if h.pulih > 0 {
        Some(OpStatus::Diurungkan)
    } else if item_relevan(&e).is_empty() {
        Some(OpStatus::TidakBisaDiurungkan { alasan: "Tidak ada item yang bisa dipulihkan".into() })
    } else {
        Some(OpStatus::TidakBisaDiurungkan { alasan: habis.into() })
    };
    if let Some(s) = status
        && let Err(err) = j.set_status(op_id, s)
    {
        rep.journal_error = Some(format!("Riwayat gagal diperbarui setelah urungkan: {err}"));
    }
    Ok(rep)
}

#[cfg(windows)]
mod platform {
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

    use crate::ops::SkipReason;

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

    /// Jalankan `f` di thread khusus dengan COM apartment-threaded.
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

    fn alasan_trash(e: trash::Error) -> SkipReason {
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

    /// Daur tiap path satu per satu (hasil per item). Lewat `trash::delete` =
    /// `ITransferSource::RecycleItem`: tidak pernah menghapus permanen.
    pub fn recycle_each(paths: &[PathBuf]) -> Vec<Result<(), SkipReason>> {
        di_thread_com(|| paths.iter().map(|p| trash::delete(p).map_err(alasan_trash)).collect::<Vec<_>>())
            .unwrap_or_else(|| paths.iter().map(|_| Err(SkipReason::Gagal("Proses Recycle Bin berhenti tak terduga".into()))).collect())
    }

    pub fn list_bin() -> Result<Vec<trash::TrashItem>, String> {
        di_thread_com(trash::os_limited::list)
            .ok_or_else(|| "Proses Recycle Bin berhenti tak terduga".to_string())?
            .map_err(|e| format!("Isi Recycle Bin tidak terbaca ({e})"))
    }

    /// Pulihkan satu item. `trash` menolak bila tujuan sudah ada (pengecekan awal); nama
    /// tujuan sudah dipilih bebas oleh pemanggil.
    pub fn restore(item: trash::TrashItem) -> Result<(), String> {
        di_thread_com(|| trash::os_limited::restore_all([item]))
            .ok_or_else(|| "Proses Recycle Bin berhenti tak terduga".to_string())?
            .map_err(|e| match e {
                trash::Error::RestoreCollision { .. } => "Path asal sudah terisi".to_string(),
                e => format!("Gagal dipulihkan dari Recycle Bin ({e})"),
            })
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
        .unwrap_or_else(|| Err("Proses Recycle Bin berhenti tak terduga".into()))
    }

    pub fn free_space(root: &Path) -> Option<u64> {
        let w = wide(root.as_os_str());
        let mut free = 0u64;
        // SAFETY: w nul-terminated; parameter opsional lain tidak dipakai.
        unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None) }.ok().map(|_| free)
    }
}

#[cfg(not(windows))]
mod platform {
    use std::io;
    use std::path::{Path, PathBuf};

    use crate::ops::SkipReason;

    const TIDAK: &str = "Hanya tersedia di Windows";

    pub fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
        if std::fs::symlink_metadata(to).is_ok() {
            return Err(io::Error::from_raw_os_error(17));
        }
        std::fs::rename(from, to)
    }
    pub fn recycle_each(paths: &[PathBuf]) -> Vec<Result<(), SkipReason>> {
        paths.iter().map(|_| Err(SkipReason::Gagal(TIDAK.into()))).collect()
    }
    pub struct TrashItem {
        pub name: std::ffi::OsString,
        pub original_parent: PathBuf,
        pub time_deleted: i64,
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
