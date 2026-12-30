//! Pencari duplikat (R-13 sampai R-17).
//!
//! Tahapan (R-14): kelompok per ukuran persis, lalu hash blake3 dari 64 KiB pertama
//! dan 64 KiB terakhir (file <= 128 KiB: seluruh isi), lalu hash blake3 penuh (dibaca
//! berpotongan 1 MiB, tidak pernah seluruh file di memori). Hanya file dengan hash
//! penuh yang sama yang dilaporkan.
//!
//! Hardlink: file yang sama dengan dua nama bukan duplikat (menghapus salah satunya
//! tidak membebaskan apa pun). Modul ini mengandalkan pemindai, yang sudah memberi
//! ukuran 0 pada hardlink kedua dan seterusnya untuk file >= 1 MiB, sehingga setiap
//! identitas file muncul sekali di pohon. Bila `min_size` diturunkan di bawah 1 MiB,
//! hardlink kecil tidak terdeteksi dan bisa tampil sebagai duplikat; menghapus salah
//! satunya tetap tidak merusak data (nama yang lain tetap ada).
//!
//! Progres (R-15), tiga ukuran:
//! - `done`/`total`: **byte yang dibaca pada tahap berjalan** (tahap hash parsial, lalu
//!   tahap hash penuh; keduanya mulai dari 0 saat tahap berganti).
//! - `files_done`/`files_total`: satuan "file-tahap". `files_total` mulai dari jumlah
//!   kandidat dan bertambah sebesar jumlah file yang lolos ke hash penuh saat tahap itu
//!   dimulai; `files_done` naik tiap file selesai diproses di tahapnya (juga yang
//!   dibuang). Keduanya tidak pernah turun, dan sama di akhir.
//! - `fraction` (0..=1), untuk persen di UI: tahap parsial berbobot 30% dan tahap penuh
//!   70% dari byte (hash penuh jauh lebih berat). Tidak pernah turun, dan tepat 1.0 hanya
//!   bila pencarian selesai tanpa dibatalkan.
//!
//! `on_progress` dan `on_group` selalu dipanggil dari thread pemanggil.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::{Serialize, Serializer};

use crate::ops::delete::di_karantina;
use crate::ops::{OpError, Target, kunci};
use crate::protect::{ProtectCtx, is_protected};
use crate::tree::{NodeId, Tree, WAKTU_TIDAK_DIKETAHUI};

/// Ambang bawaan kandidat (R-13): 1 MiB.
pub const MIN_SIZE_BAWAAN: u64 = 1_048_576;
const PARSIAL: u64 = 64 * 1024;
/// File sebesar ini atau lebih kecil: hash parsial = hash seluruh isi.
const SELURUH: u64 = 2 * PARSIAL;
const POTONGAN_PENUH: usize = 1 << 20;
const JEDA_CEK: Duration = Duration::from_millis(50);
const SELANG_PROGRES: Duration = Duration::from_millis(100);

/// Pencarian dibatalkan pengguna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pencarian duplikat dibatalkan")
    }
}
impl std::error::Error for Cancelled {}

fn hex<S: Serializer>(h: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&blake3::Hash::from_bytes(*h).to_hex())
}

/// Satu salinan dalam grup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DupFile {
    pub id: NodeId,
    /// Indeks pohon asal di daftar yang diberikan ke [`find_duplicates`] (tambahan di luar
    /// plan: `NodeId` hanya unik per pohon).
    pub tree_idx: usize,
    pub path: PathBuf,
    pub size: u64,
    /// Detik Unix dari hasil pindai; `i64::MIN` = tidak diketahui.
    pub mtime: i64,
    /// Detik Unix dari hasil pindai; `i64::MIN` = tidak diketahui.
    pub created: i64,
}

/// Sekumpulan file dengan isi identik (minimal 2), terurut menurut path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DupGroup {
    #[serde(serialize_with = "hex")]
    pub hash: [u8; 32],
    pub size: u64,
    pub files: Vec<DupFile>,
    /// `size * (jumlah salinan - 1)` (R-16).
    pub savings: u64,
}

/// Kendali dari luar: jeda dan batal (R-15). Pekerja memeriksanya di antara file dan di
/// dalam loop potongan, tidur 50 ms per pemeriksaan saat dijeda.
#[derive(Debug, Default)]
pub struct DupCtl {
    pub paused: AtomicBool,
    pub cancel: AtomicBool,
    /// Pengait uji: tidur (ms) setelah tiap potongan dibaca, supaya jeda/batal bisa diuji
    /// tanpa bergantung pada kecepatan disk.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub vertraging_ms: AtomicU64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct DupProgress {
    /// Byte yang sudah dibaca pada tahap berjalan.
    pub done: u64,
    /// Byte yang harus dibaca pada tahap berjalan.
    pub total: u64,
    /// File yang dibuang dari pencarian karena tidak terbaca (terkunci, hilang, akses ditolak).
    pub skipped: u64,
    /// Kandidat yang sudah selesai diproses (satuan file-tahap, lihat dokumentasi modul).
    pub files_done: u64,
    pub files_total: u64,
    /// Kemajuan keseluruhan 0..=1, tidak pernah turun.
    pub fraction: f64,
}

/// Aturan memilih satu salinan yang disimpan (R-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum KeepRule {
    /// Waktu dibuat paling awal (jatuh ke waktu ubah bila waktu dibuat tidak diketahui).
    Terlama,
    /// Waktu ubah paling akhir.
    Terbaru,
    /// Path dengan karakter paling sedikit, seri menurut urutan path.
    PathTerpendek,
}

// ---------------------------------------------------------------- kandidat

struct Kand {
    tree_idx: usize,
    id: NodeId,
    path: PathBuf,
    size: u64,
    mtime: i64,
    created: i64,
}

impl Kand {
    fn ke_file(&self) -> DupFile {
        DupFile { id: self.id, tree_idx: self.tree_idx, path: self.path.clone(), size: self.size, mtime: self.mtime, created: self.created }
    }
}

fn batal(ctl: &DupCtl) -> bool {
    ctl.cancel.load(Ordering::Relaxed)
}

/// Kandidat (R-13): file biasa, bukan tautan, belum dihapus dari pohon, `size >= min_size`
/// (dan > 0), bukan area terlindungi (R-12), bukan isi karantina (bisa dikosongkan kapan saja, jadi tidak
/// boleh menjadi satu-satunya salinan yang tersisa, R-17), dan punya setidaknya satu file lain dengan
/// ukuran sama. Path yang sama di dua pohon dihitung sekali. Terurut (ukuran, path).
fn kumpulkan(trees: &[&Tree], min_size: u64, ctx: &ProtectCtx, ctl: &DupCtl) -> Result<Vec<Kand>, Cancelled> {
    let min = min_size.max(1);
    let mut per_ukuran: HashMap<u64, Vec<(usize, NodeId)>> = HashMap::new();
    let mut n = 0usize;
    for (ti, t) in trees.iter().enumerate() {
        for (i, node) in t.nodes.iter().enumerate() {
            n += 1;
            if n.is_multiple_of(65_536) && batal(ctl) {
                return Err(Cancelled);
            }
            let id = NodeId(i as u32);
            if node.is_dir || node.link || node.size < min || t.is_removed(id) {
                continue;
            }
            per_ukuran.entry(node.size).or_default().push((ti, id));
        }
    }
    let mut out = Vec::new();
    for (size, anggota) in per_ukuran {
        if anggota.len() < 2 {
            continue;
        }
        if batal(ctl) {
            return Err(Cancelled);
        }
        let mut terlihat: HashSet<Vec<String>> = HashSet::new();
        let mut bucket = Vec::with_capacity(anggota.len());
        for (ti, id) in anggota {
            let t = trees[ti];
            let path = t.path_of(id);
            if is_protected(&path, ctx) || di_karantina(&path) || !terlihat.insert(kunci(&path)) {
                continue;
            }
            let node = t.node(id);
            bucket.push(Kand { tree_idx: ti, id, path, size, mtime: node.mtime, created: node.created });
        }
        if bucket.len() >= 2 {
            out.append(&mut bucket);
        }
    }
    out.sort_by(|a, b| a.size.cmp(&b.size).then_with(|| a.path.cmp(&b.path)));
    Ok(out)
}

// ---------------------------------------------------------------- hash

#[derive(Default)]
struct Bersama {
    /// Tahap berjalan: 2 = hash parsial, 3 = hash penuh.
    tahap: AtomicU8,
    selesai: AtomicBool,
    d2: AtomicU64,
    t2: AtomicU64,
    d3: AtomicU64,
    t3: AtomicU64,
    skipped: AtomicU64,
    f_done: AtomicU64,
    f_total: AtomicU64,
}

impl Bersama {
    fn tambah(&self, tahap: u8, n: u64) {
        let d = if tahap == 2 { &self.d2 } else { &self.d3 };
        d.fetch_add(n, Ordering::Relaxed);
    }

    fn snapshot(&self) -> DupProgress {
        let tahap = self.tahap.load(Ordering::SeqCst);
        let (done, total) = if tahap >= 3 {
            (self.d3.load(Ordering::SeqCst), self.t3.load(Ordering::SeqCst))
        } else {
            (self.d2.load(Ordering::SeqCst), self.t2.load(Ordering::SeqCst))
        };
        let bagian = |d: u64, t: u64| if t == 0 { 1.0 } else { (d as f64 / t as f64).min(1.0) };
        let fraction = if self.selesai.load(Ordering::SeqCst) {
            1.0
        } else if tahap >= 3 {
            0.3 + 0.7 * if self.t3.load(Ordering::SeqCst) == 0 { 0.0 } else { bagian(done, total) }
        } else {
            0.3 * bagian(done, total)
        };
        DupProgress {
            done,
            total,
            skipped: self.skipped.load(Ordering::Relaxed),
            files_done: self.f_done.load(Ordering::SeqCst),
            files_total: self.f_total.load(Ordering::SeqCst),
            fraction,
        }
    }
}

enum Henti {
    Batal,
    Lewati,
}
impl From<io::Error> for Henti {
    fn from(_: io::Error) -> Self {
        Henti::Lewati
    }
}

/// Tidur 50 ms per pemeriksaan selama dijeda; `Err(Batal)` bila dibatalkan (juga saat dijeda).
fn jeda(ctl: &DupCtl) -> Result<(), Henti> {
    loop {
        if batal(ctl) {
            return Err(Henti::Batal);
        }
        if !ctl.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        thread::sleep(JEDA_CEK);
    }
}

/// Baca `sisa` byte (`None` = sampai EOF) dari posisi file sekarang ke `h`.
/// File lebih pendek dari yang dijanjikan = `Lewati`.
#[allow(clippy::too_many_arguments)]
fn baca_hash(
    f: &mut File,
    mut sisa: Option<u64>,
    potongan: usize,
    h: &mut blake3::Hasher,
    ctl: &DupCtl,
    st: &Bersama,
    tahap: u8,
    terbaca: &mut u64,
) -> Result<(), Henti> {
    let mut buf = vec![0u8; potongan];
    loop {
        jeda(ctl)?;
        let mau = match sisa {
            Some(0) => return Ok(()),
            Some(s) => s.min(potongan as u64) as usize,
            None => potongan,
        };
        let n = match f.read(&mut buf[..mau]) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        if n == 0 {
            return if sisa.is_some() { Err(Henti::Lewati) } else { Ok(()) };
        }
        h.update(&buf[..n]);
        *terbaca += n as u64;
        st.tambah(tahap, n as u64);
        if let Some(s) = sisa.as_mut() {
            *s -= n as u64;
        }
        #[cfg(feature = "test-hooks")]
        {
            let ms = ctl.vertraging_ms.load(Ordering::Relaxed);
            if ms > 0 {
                thread::sleep(Duration::from_millis(ms));
            }
        }
    }
}

fn hash_parsial_file(k: &Kand, ctl: &DupCtl, st: &Bersama, terbaca: &mut u64) -> Result<[u8; 32], Henti> {
    let mut f = File::open(&k.path)?;
    let mut h = blake3::Hasher::new();
    if k.size <= SELURUH {
        baca_hash(&mut f, Some(k.size), PARSIAL as usize, &mut h, ctl, st, 2, terbaca)?;
    } else {
        baca_hash(&mut f, Some(PARSIAL), PARSIAL as usize, &mut h, ctl, st, 2, terbaca)?;
        f.seek(SeekFrom::Start(k.size - PARSIAL))?;
        baca_hash(&mut f, Some(PARSIAL), PARSIAL as usize, &mut h, ctl, st, 2, terbaca)?;
    }
    Ok(*h.finalize().as_bytes())
}

fn hash_penuh_file(k: &Kand, ctl: &DupCtl, st: &Bersama, terbaca: &mut u64) -> Result<[u8; 32], Henti> {
    let mut f = File::open(&k.path)?;
    let mut h = blake3::Hasher::new();
    baca_hash(&mut f, None, POTONGAN_PENUH, &mut h, ctl, st, 3, terbaca)?;
    Ok(*h.finalize().as_bytes())
}

type HashFile = fn(&Kand, &DupCtl, &Bersama, &mut u64) -> Result<[u8; 32], Henti>;

/// `Ok(None)` = file dibuang dari pencarian (dihitung di `skipped`); progres tetap maju
/// sebesar byte yang direncanakan supaya bar bisa mencapai 100%.
fn hash_satu(
    k: &Kand,
    rencana: u64,
    tahap: u8,
    f: HashFile,
    ctl: &DupCtl,
    st: &Bersama,
) -> Result<Option<[u8; 32]>, Cancelled> {
    jeda(ctl).map_err(|_| Cancelled)?;
    let mut terbaca = 0u64;
    let hasil = match f(k, ctl, st, &mut terbaca) {
        Ok(h) => Some(h),
        Err(Henti::Batal) => return Err(Cancelled),
        Err(Henti::Lewati) => {
            st.skipped.fetch_add(1, Ordering::Relaxed);
            st.tambah(tahap, rencana.saturating_sub(terbaca));
            None
        }
    };
    st.f_done.fetch_add(1, Ordering::SeqCst);
    Ok(hasil)
}

/// Satu entri per file fisik (R-17): path berbeda yang menunjuk file yang sama (hardlink, `subst`, drive terpetakan,
/// junction sebagai akar pindaian) bukan salinan, dan menghapus salah satunya tidak membebaskan apa pun atau malah
/// menghapus satu-satunya file. Identitas = volume + file ID; yang identitasnya tak terbaca tetap dipertahankan (tidak
/// bisa dibuktikan sama), dan `removal_targets` menolaknya (gagal tertutup). Mengembalikan `None` bila tersisa < 2.
fn buat_grup(hash: [u8; 32], size: u64, mut files: Vec<DupFile>) -> Option<DupGroup> {
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut terlihat: HashSet<(u32, u64)> = HashSet::new();
    files.retain(|f| match crate::scan::identitas_file(&f.path) {
        Some(id) => terlihat.insert(id),
        None => true,
    });
    if files.len() < 2 {
        return None;
    }
    let savings = size * (files.len() as u64 - 1);
    Some(DupGroup { hash, size, files, savings })
}

/// Tahap 2 dan 3, dijalankan di thread terpisah; grup yang pasti dikirim lewat `tx`.
fn kerjakan(kand: &[Kand], ctl: &DupCtl, st: &Bersama, tx: mpsc::Sender<DupGroup>) -> Result<(), Cancelled> {
    // Tahap 2: hash parsial. `total` sudah diisi pemanggil.
    let parsial: Vec<Option<[u8; 32]>> = kand
        .par_iter()
        .map(|k| hash_satu(k, k.size.min(SELURUH), 2, hash_parsial_file, ctl, st))
        .collect::<Result<_, _>>()?;
    let mut kelompok: HashMap<(u64, [u8; 32]), Vec<usize>> = HashMap::new();
    for (i, h) in parsial.iter().enumerate() {
        if let Some(h) = h {
            kelompok.entry((kand[i].size, *h)).or_default().push(i);
        }
    }
    let mut perlu_penuh: Vec<Vec<usize>> = Vec::new();
    let mut ukuran_penuh = 0u64;
    for ((size, hash), idx) in kelompok {
        if idx.len() < 2 {
            continue;
        }
        if size <= SELURUH {
            // Hash parsial sudah hash seluruh isi.
            let files = idx.iter().map(|&i| kand[i].ke_file()).collect();
            if let Some(g) = buat_grup(hash, size, files) {
                let _ = tx.send(g);
            }
        } else {
            ukuran_penuh += size * idx.len() as u64;
            perlu_penuh.push(idx);
        }
    }
    // Tahap 3: hash penuh; tahap baru, progres mulai dari nol.
    st.f_total.fetch_add(perlu_penuh.iter().map(|g| g.len() as u64).sum(), Ordering::SeqCst);
    st.d3.store(0, Ordering::SeqCst);
    st.t3.store(ukuran_penuh, Ordering::SeqCst);
    st.tahap.store(3, Ordering::SeqCst);
    perlu_penuh.par_iter().try_for_each_with(tx, |tx, idx| -> Result<(), Cancelled> {
        let hasil: Vec<Option<[u8; 32]>> = idx
            .par_iter()
            .map(|&i| hash_satu(&kand[i], kand[i].size, 3, hash_penuh_file, ctl, st))
            .collect::<Result<_, _>>()?;
        let mut per_hash: HashMap<[u8; 32], Vec<DupFile>> = HashMap::new();
        for (&i, h) in idx.iter().zip(hasil) {
            if let Some(h) = h {
                per_hash.entry(h).or_default().push(kand[i].ke_file());
            }
        }
        for (hash, files) in per_hash {
            if files.len() >= 2 {
                let size = files[0].size;
                if let Some(g) = buat_grup(hash, size, files) {
                    let _ = tx.send(g);
                }
            }
        }
        Ok(())
    })?;
    st.selesai.store(true, Ordering::SeqCst);
    Ok(())
}

/// Cari duplikat di `trees` (R-13 sampai R-16).
///
/// - `on_progress`: panggilan pertama langsung, lalu paling sering tiap 100 ms, ditambah
///   satu panggilan akhir.
/// - `on_group`: dipanggil begitu hash penuh sebuah grup terkonfirmasi (R-15); urutan
///   panggilan tidak deterministik. Hasil akhir terurut: penghematan menurun, lalu
///   ukuran menurun, lalu path file pertama; file dalam grup terurut menurut path.
/// - Dibatalkan (`ctl.cancel`, juga saat dijeda): `Err(Cancelled)`. Grup yang sudah dikirim
///   lewat `on_group` harus dibuang pemanggil saat fungsi mengembalikan `Err(Cancelled)`.
///   Permintaan batal yang masuk sebelum fungsi kembali selalu menang, walau semua grup sudah ditemukan.
/// - File yang tidak bisa dibuka atau dibaca dibuang diam-diam dan dihitung di
///   `DupProgress::skipped`.
pub fn find_duplicates(
    trees: &[&Tree],
    min_size: u64,
    ctx: &ProtectCtx,
    ctl: &DupCtl,
    on_progress: &dyn Fn(&DupProgress),
    on_group: &dyn Fn(&DupGroup),
) -> Result<Vec<DupGroup>, Cancelled> {
    if batal(ctl) {
        return Err(Cancelled);
    }
    let kand = kumpulkan(trees, min_size, ctx, ctl)?;
    let st = Bersama::default();
    st.tahap.store(2, Ordering::SeqCst);
    st.t2.store(kand.iter().map(|k| k.size.min(SELURUH)).sum(), Ordering::SeqCst);
    st.f_total.store(kand.len() as u64, Ordering::SeqCst);
    // Pecahan tidak pernah turun, apa pun urutan pembacaan atom.
    let maks = Mutex::new(0f64);
    let snap = || {
        let mut p = st.snapshot();
        let mut m = maks.lock().unwrap();
        *m = m.max(p.fraction);
        p.fraction = *m;
        p
    };

    let (tx, rx) = mpsc::channel::<DupGroup>();
    let mut out: Vec<DupGroup> = Vec::new();
    let hasil = thread::scope(|s| {
        let pekerja = s.spawn(|| {
            // Kolam sendiri: jeda tidak menahan kolam global rayon milik pekerjaan lain.
            let n = thread::available_parallelism().map_or(2, |n| n.get());
            let jalan = || kerjakan(&kand, ctl, &st, tx);
            match rayon::ThreadPoolBuilder::new().num_threads(n).build() {
                Ok(kolam) => kolam.install(jalan),
                Err(_) => jalan(),
            }
        });
        let mut terakhir: Option<Instant> = None;
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(g) => {
                    on_group(&g);
                    out.push(g);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if terakhir.is_none_or(|t| t.elapsed() >= SELANG_PROGRES) {
                on_progress(&snap());
                terakhir = Some(Instant::now());
            }
        }
        pekerja.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
    });
    on_progress(&snap());
    hasil?;
    if batal(ctl) {
        return Err(Cancelled);
    }
    out.sort_by(|a, b| {
        b.savings
            .cmp(&a.savings)
            .then_with(|| b.size.cmp(&a.size))
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    Ok(out)
}

// ---------------------------------------------------------------- aturan simpan

/// Indeks salinan yang disimpan menurut `r` (R-17). Waktu yang tidak diketahui tidak
/// pernah dipilih mengalahkan waktu yang diketahui. Seri jatuh ke path terdahulu (urutan
/// path), lalu indeks terkecil. Grup kosong mengembalikan 0.
pub fn pick_keep(g: &DupGroup, r: KeepRule) -> usize {
    // Kunci menaik: yang terkecil disimpan.
    let kunci_waktu = |f: &DupFile| -> i64 {
        match r {
            KeepRule::Terlama => {
                let t = if f.created != WAKTU_TIDAK_DIKETAHUI { f.created } else { f.mtime };
                if t == WAKTU_TIDAK_DIKETAHUI { i64::MAX } else { t }
            }
            KeepRule::Terbaru => {
                if f.mtime == WAKTU_TIDAK_DIKETAHUI { i64::MAX } else { -f.mtime }
            }
            KeepRule::PathTerpendek => 0,
        }
    };
    let panjang = |f: &DupFile| -> usize {
        if r == KeepRule::PathTerpendek { f.path.to_string_lossy().chars().count() } else { 0 }
    };
    (0..g.files.len())
        .min_by(|&a, &b| {
            let (x, y) = (&g.files[a], &g.files[b]);
            kunci_waktu(x)
                .cmp(&kunci_waktu(y))
                .then_with(|| panjang(x).cmp(&panjang(y)))
                .then_with(|| x.path.cmp(&y.path))
                .then_with(|| a.cmp(&b))
        })
        .unwrap_or(0)
}

/// Semua file grup kecuali `keep`, dengan ukuran dan waktu ubah dari hasil pindai (untuk
/// `restat`). Menolak bila grup kurang dari 2 file atau `keep` di luar jangkauan; tidak
/// pernah menghasilkan target yang mencakup semua salinan (R-17): salinan yang disimpan
/// dicek ulang di disk (harus masih file biasa dengan ukuran dan waktu ubah hasil pindai),
/// dan entri lain yang path-nya sama dengan `keep` tidak ikut.
pub fn removal_targets(g: &DupGroup, keep: usize) -> Result<Vec<Target>, OpError> {
    if g.files.len() < 2 {
        return Err(OpError::TidakBerlaku("Grup duplikat harus punya minimal dua salinan".into()));
    }
    if keep >= g.files.len() {
        return Err(OpError::TidakBerlaku("Pilih satu salinan yang disimpan; semua salinan tidak boleh dihapus".into()));
    }
    // Cek ulang salinan yang disimpan tepat sebelum menghasilkan target: bila sudah hilang,
    // berubah, atau bukan file lagi, menghapus yang lain bisa menghapus semua salinan (R-17).
    let simpan = &g.files[keep];
    if di_karantina(&simpan.path) {
        return Err(OpError::TidakBerlaku("Salinan yang disimpan ada di karantina; pindai ulang lalu pilih salinan lain".into()));
    }
    let utuh = std::fs::symlink_metadata(&simpan.path)
        .is_ok_and(|md| md.is_file() && md.len() == simpan.size && crate::scan::waktu(&md).0 == simpan.mtime);
    if !utuh {
        return Err(OpError::TidakBerlaku("Salinan yang disimpan sudah berubah atau hilang; pindai ulang dulu".into()));
    }
    let dijaga = kunci(&simpan.path);
    let id_simpan = crate::scan::identitas_file(&simpan.path);
    let targets: Vec<Target> = g
        .files
        .iter()
        .enumerate()
        .filter(|&(i, f)| i != keep && kunci(&f.path) != dijaga)
        .map(|(_, f)| Target { path: f.path.clone(), size: f.size, mtime: f.mtime })
        .collect();
    if targets.is_empty() {
        return Err(OpError::TidakBerlaku("Tidak ada salinan lain yang bisa dihapus".into()));
    }
    // Gagal tertutup (R-17): tiap target dibandingkan lagi dengan salinan yang disimpan menurut identitas fisik. Path
    // lain yang ternyata file yang sama (hardlink, subst, junction) atau identitas yang tak terbaca menolak permintaan.
    let Some(id_simpan) = id_simpan else {
        return Err(OpError::TidakBerlaku("Identitas salinan yang disimpan tidak bisa dibaca (dipakai aplikasi lain, tanpa izin, atau filesystem jaringan tanpa ID file), jadi tidak ada yang dihapus. Tutup aplikasi yang memakainya lalu pindai ulang, atau hapus salinan itu manual lewat Explorer.".into()));
    };
    for t in &targets {
        match crate::scan::identitas_file(&t.path) {
            Some(id) if id == id_simpan => {
                return Err(OpError::TidakBerlaku(format!("{} ternyata file yang sama dengan salinan yang disimpan (tautan), jadi tidak dihapus", t.path.display())));
            }
            Some(_) => {}
            // Sudah hilang: tidak ada yang bisa dihapus dan `restat` akan melaporkannya; bukan alasan menolak.
            None if !crate::ops::ada(&t.path) => {}
            None => {
                return Err(OpError::TidakBerlaku(format!("Identitas {} tidak bisa dibaca (dipakai aplikasi lain, tanpa izin, atau filesystem jaringan tanpa ID file), jadi tidak ada yang dihapus. Tutup aplikasi yang memakainya lalu pindai ulang, atau hapus file itu manual lewat Explorer.", t.path.display())));
            }
        }
    }
    Ok(targets)
}
