//! Status aplikasi: hasil pindaian (satu pohon per root, R-6), grup duplikat, riwayat, kunci operasi berkas, dan
//! resolusi path dari frontend ke node pohon.
//!
//! Aturan kunci: satu `Mutex` kecil (`inner`) hanya untuk memegang data di memori. Tidak ada kerja disk dan tidak ada
//! `emit` sambil memegangnya. Pohon disimpan sebagai `Arc<Tree>`: pembaca mengambil salinan `Arc` lalu bekerja tanpa
//! kunci; `apply_removed` memakai `Arc::make_mut` (menyalin pohon hanya bila ada pembaca yang sedang memegangnya,
//! misalnya pencarian duplikat yang sedang berjalan).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use lega_core::ops::{OpReport, Target};
use lega_core::{DupCtl, DupGroup, Journal, Node, NodeId, ProtectCtx, Tree, is_protected};

use crate::urutan::CacheUrutan;
use crate::cache_cari::CacheCari;
use crate::drives::{DrivePoller, SumberDrive};
use crate::error::AppError;
use crate::events::Pemancar;
use crate::fileops::Berkas;
use crate::jalur::{self, di_bawah_atau_sama, di_bawah_ketat};
use crate::terakhir::Terakhir;

// ---------------------------------------------------------------------------------------------
// Riwayat: buka sekali
// ---------------------------------------------------------------------------------------------

#[derive(Debug)]
pub enum GalatJurnal {
    /// Instance Lega lain sudah memegang kunci riwayat.
    SudahTerbuka,
    Lain(String),
}

impl GalatJurnal {
    pub fn pesan(&self) -> String {
        match self {
            GalatJurnal::SudahTerbuka => "Lega sudah terbuka di jendela lain".to_string(),
            GalatJurnal::Lain(p) => p.clone(),
        }
    }
}

/// Buka riwayat di `dir`. `WouldBlock` = kunci dipegang instance lain.
pub fn buka_jurnal(dir: &Path) -> Result<Arc<Journal>, GalatJurnal> {
    match Journal::open(dir) {
        Ok(j) => Ok(Arc::new(j)),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Err(GalatJurnal::SudahTerbuka),
        Err(e) => Err(GalatJurnal::Lain(format!(
            "Riwayat tidak bisa dibuka di {} ({})",
            dir.display(),
            e.raw_os_error().map_or_else(|| "kode tidak diketahui".to_string(), |c| format!("kode {c}"))
        ))),
    }
}

// ---------------------------------------------------------------------------------------------
// Struktur
// ---------------------------------------------------------------------------------------------

pub struct Konfigurasi {
    pub data_dir: PathBuf,
    pub protect: ProtectCtx,
    /// `Err` = pesan Indonesia mengapa riwayat tidak terbuka; operasi berkas lalu ditolak (R-33).
    pub journal: Result<Arc<Journal>, String>,
    pub berkas: Arc<dyn Berkas>,
    pub em: Arc<dyn Pemancar>,
    pub sumber_drive: Arc<dyn SumberDrive>,
    /// Satu pembacaan per huruf drive, dibagi poller dan gerbang kapasitas Recycle Bin.
    pub registri: Arc<crate::drives::RegistriBaca>,
}

pub(crate) struct Slot {
    /// Berubah tiap pohon diganti (identitas pohon, untuk `apply_removed` yang aman).
    pub seq: u64,
    pub key: Vec<String>,
    pub tree: Arc<Tree>,
    pub perlu_pindai_ulang: bool,
    pub waktu: i64,
}

pub(crate) struct JobPindai {
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
}

pub(crate) struct JobDup {
    pub id: u64,
    pub ctl: Arc<DupCtl>,
    /// `tree_gen` saat mulai: berubah = hasilnya basi.
    pub gen_mulai: u64,
}

pub(crate) struct JobArsip {
    pub id: u64,
    pub cancel: Arc<AtomicBool>,
    /// Digantikan oleh pencarian yang lebih baru (bukan dibatalkan pengguna): hasilnya dibuang.
    pub digantikan: Arc<AtomicBool>,
}

#[derive(Default)]
pub(crate) struct StatusDup {
    pub job: Option<JobDup>,
    /// Grup yang sudah pasti selagi pencarian berjalan (belum final, belum terurut).
    pub mengalir: Vec<DupGroup>,
    /// Hasil akhir pencarian yang selesai.
    pub akhir: Vec<DupGroup>,
    /// Path (kunci) yang dihapus selagi pencarian berjalan: disaring dari hasil akhir.
    pub dihapus: HashSet<Vec<String>>,
}

#[derive(Default)]
pub(crate) struct Inner {
    pub slots: Vec<Slot>,
    pub next_seq: u64,
    /// Naik tiap kumpulan pohon berubah.
    pub tree_gen: u64,
    pub pindai: Option<JobPindai>,
    pub dup: StatusDup,
    pub arsip: Option<JobArsip>,
    pub op_sibuk: bool,
    pub batal_pindah: Option<Arc<AtomicBool>>,
}

impl Inner {
    /// Pohon terluar (bukan di dalam pohon lain).
    pub(crate) fn terluar(&self) -> Vec<(String, Arc<Tree>)> {
        self.slots
            .iter()
            .filter(|s| !self.slots.iter().any(|o| di_bawah_ketat(&s.key, &o.key)))
            .map(|s| (crate::dto::teks(&s.tree.root_path), s.tree.clone()))
            .collect()
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub protect: ProtectCtx,
    pub journal: Result<Arc<Journal>, String>,
    pub berkas: Arc<dyn Berkas>,
    pub em: Arc<dyn Pemancar>,
    pub drives: Arc<DrivePoller>,
    pub terakhir: Terakhir,
    /// Bendera batal per penelusuran isi karantina (token dari frontend).
    pub(crate) batal_isi: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    pub(crate) inner: Mutex<Inner>,
    pub(crate) id_seq: AtomicU64,
    pub urutan: CacheUrutan,
    pub cari: CacheCari,
    /// Naik saat operasi berkas mulai dan selesai: pindaian yang berjalan selama itu ditandai usang.
    pub(crate) epoch: AtomicU64,
    /// Hanya test: perlambat tiap pembacaan hash (ms) agar jeda bisa diuji tanpa balapan.
    #[cfg(test)]
    pub(crate) uji_vertraging_dup_ms: AtomicU64,
}

/// Mengunci operasi berkas; dilepas di `Drop` (termasuk saat panik).
///
/// `epoch` hanya naik bila operasi benar-benar mulai mengubah berkas ([`KunciOperasi::mulai_ubah`]); operasi yang ditolak
/// lebih awal atau tidak menyentuh data pindaian tidak membuat pindaian yang sedang berjalan ditandai usang. Bila panik
/// terjadi sesudah `mulai_ubah`, berkas mungkin sudah berubah: pohon yang memuat path itu ditandai perlu dipindai ulang.
pub struct KunciOperasi<'a> {
    st: &'a AppState,
    menyentuh: std::cell::RefCell<Option<Vec<PathBuf>>>,
}

impl KunciOperasi<'_> {
    /// Panggil tepat sebelum lega-core diminta mengubah berkas. `paths` = yang mungkin terpengaruh.
    pub fn mulai_ubah(&self, paths: Vec<PathBuf>) {
        self.st.epoch.fetch_add(1, Ordering::SeqCst);
        *self.menyentuh.borrow_mut() = Some(paths);
    }
}

impl Drop for KunciOperasi<'_> {
    fn drop(&mut self) {
        let disentuh = self.menyentuh.borrow_mut().take();
        {
            let mut g = self.st.kunci();
            g.op_sibuk = false;
            g.batal_pindah = None;
        }
        if let Some(paths) = disentuh {
            if std::thread::panicking() {
                self.st.tandai_terpengaruh(&paths);
            }
            self.st.epoch.fetch_add(1, Ordering::SeqCst);
        }
    }
}

pub(crate) fn nama_huruf_kecil(n: &str) -> String {
    n.to_lowercase()
}

/// Akibat satu operasi pada pohon pindaian.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HasilTerap {
    /// Root pohon yang ditandai perlu dipindai ulang.
    pub perlu: Vec<String>,
    /// Root pohon yang dibuang dari state karena seluruh isinya hilang.
    pub dibuang: Vec<String>,
}

/// Hasil resolusi satu path.
#[derive(Debug, Clone)]
pub struct Terpilih {
    /// Path menurut pohon (huruf besar-kecil dari pindaian).
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
    pub is_dir: bool,
    pub name: String,
    pub link: bool,
}

impl From<Terpilih> for Target {
    fn from(t: Terpilih) -> Target {
        Target { path: t.path, size: t.size, mtime: t.mtime }
    }
}

struct SnapSlot {
    seq: u64,
    key: Vec<String>,
    tree: Arc<Tree>,
}

enum Cari {
    Tidak,
    Akar,
    Ketemu(NodeId),
    Ambigu,
}

type CacheAnak = HashMap<(usize, u32), HashMap<String, Vec<NodeId>>>;

fn anak_hidup<'a>(cache: &'a mut CacheAnak, si: usize, tree: &Tree, dir: NodeId) -> &'a HashMap<String, Vec<NodeId>> {
    cache.entry((si, dir.0)).or_insert_with(|| {
        let mut m: HashMap<String, Vec<NodeId>> = HashMap::new();
        for &k in tree.children(dir) {
            if !tree.is_removed(k) {
                m.entry(nama_huruf_kecil(&tree.node(k).name)).or_default().push(k);
            }
        }
        m
    })
}

/// Cari node untuk `bagian` (huruf asli) di satu pohon: komponen dicocokkan seperti Windows (tanpa membedakan
/// huruf besar-kecil). Nama yang hanya beda huruf besar-kecil dalam satu folder: yang persis sama dipilih;
/// bila tidak ada yang persis, `Ambigu`.
fn cari_di_pohon(si: usize, tree: &Tree, root_key: &[String], bagian: &[String], cache: &mut CacheAnak) -> Cari {
    let kunci: Vec<String> = bagian.iter().map(|b| nama_huruf_kecil(b)).collect();
    if !di_bawah_atau_sama(&kunci, root_key) {
        return Cari::Tidak;
    }
    if kunci.len() == root_key.len() {
        return Cari::Akar;
    }
    let mut cur = tree.root;
    for (n, asli) in bagian[root_key.len()..].iter().enumerate() {
        if !tree.node(cur).is_dir {
            return Cari::Tidak;
        }
        let k = &kunci[root_key.len() + n];
        let kandidat = anak_hidup(cache, si, tree, cur).get(k).cloned().unwrap_or_default();
        cur = match kandidat.len() {
            0 => return Cari::Tidak,
            1 => kandidat[0],
            _ => match kandidat.iter().find(|c| &*tree.node(**c).name == asli.as_str()) {
                Some(c) => *c,
                None => return Cari::Ambigu,
            },
        };
    }
    Cari::Ketemu(cur)
}

impl AppState {
    pub fn baru(k: Konfigurasi) -> Arc<AppState> {
        let drives = DrivePoller::baru(k.sumber_drive, k.em.clone(), k.registri);
        let terakhir = Terakhir::buka(&k.data_dir);
        Arc::new(AppState {
            data_dir: k.data_dir,
            protect: k.protect,
            journal: k.journal,
            berkas: k.berkas,
            batal_isi: Mutex::default(),
            em: k.em,
            drives,
            terakhir,
            inner: Mutex::new(Inner::default()),
            id_seq: AtomicU64::new(0),
            urutan: CacheUrutan::default(),
            cari: CacheCari::default(),
            epoch: AtomicU64::new(0),
            #[cfg(test)]
            uji_vertraging_dup_ms: AtomicU64::new(0),
        })
    }

    pub(crate) fn kunci(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// `true` bila kunci state sedang bebas (dipakai test untuk membuktikan tidak ada `emit` sambil mengunci).
    pub fn kunci_bebas(&self) -> bool {
        self.inner.try_lock().is_ok()
    }

    pub(crate) fn id_baru(&self) -> u64 {
        self.id_seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn jurnal(&self) -> Result<&Arc<Journal>, AppError> {
        self.journal.as_ref().map_err(|p| AppError::riwayat_tidak_tersedia(p))
    }

    /// Ambil kunci operasi berkas; galat bila ada operasi lain yang berjalan.
    pub fn ambil_kunci_operasi(&self) -> Result<KunciOperasi<'_>, AppError> {
        {
            let mut g = self.kunci();
            if g.op_sibuk {
                return Err(AppError::operasi_berjalan());
            }
            g.op_sibuk = true;
        }
        Ok(KunciOperasi { st: self, menyentuh: std::cell::RefCell::new(None) })
    }

    pub(crate) fn pasang_bendera_batal_pindah(&self, b: Arc<AtomicBool>) {
        self.kunci().batal_pindah = Some(b);
    }

    pub(crate) fn operasi_sibuk(&self) -> bool {
        self.kunci().op_sibuk
    }

    // ----- pohon ------------------------------------------------------------------------------------------------

    /// Pasang hasil pindaian: root yang sama menggantikan yang lama (R-6), root lain disimpan bersamaan.
    /// Grup duplikat lama dibuang (dasarnya berubah).
    pub fn pasang_pohon(&self, tree: Tree) {
        self.pasang_pohon_dengan(tree, false);
    }

    pub(crate) fn pasang_pohon_dengan(&self, tree: Tree, usang: bool) {
        let key = jalur::kunci(&tree.root_path);
        let waktu = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut g = self.kunci();
        g.next_seq += 1;
        let slot = Slot { seq: g.next_seq, key: key.clone(), tree: Arc::new(tree), perlu_pindai_ulang: usang, waktu };
        match g.slots.iter().position(|s| s.key == key) {
            Some(i) => g.slots[i] = slot,
            None => g.slots.push(slot),
        }
        g.tree_gen += 1;
        g.dup.akhir.clear();
        self.urutan.buang_mati();
        self.cari.buang_mati();
    }

    /// Pohon terluar saja (bukan di dalam pohon lain), terurut menurut pemasangan. Mengembalikan `(root, pohon)`.
    pub(crate) fn pohon_terluar(&self) -> Vec<(String, Arc<Tree>)> {
        self.kunci().terluar()
    }

    fn snapshot(&self) -> Vec<SnapSlot> {
        self.kunci().slots.iter().map(|s| SnapSlot { seq: s.seq, key: s.key.clone(), tree: s.tree.clone() }).collect()
    }

    /// Pohon menurut root beserta versinya (berubah tiap pohon root itu diganti).
    pub(crate) fn pohon_berversi(&self, root: &str) -> Result<(Arc<Tree>, u64), AppError> {
        let k = jalur::kunci(&jalur::dari_frontend(root)?);
        self.kunci()
            .slots
            .iter()
            .find(|s| s.key == k)
            .map(|s| (s.tree.clone(), s.seq))
            .ok_or_else(|| AppError::new("tidak_ada_pindaian", format!("Belum ada hasil pindaian untuk {root}. Pindai dulu.")))
    }

    // ----- resolusi path ----------------------------------------------------------------------------------------

    /// Resolusikan path dari frontend ke node hidup di pohon pindaian. Hanya yang ditemukan yang diterima.
    pub fn selesaikan(&self, paths: &[String]) -> Result<Vec<Terpilih>, AppError> {
        let snap = self.snapshot();
        let mut cache: CacheAnak = HashMap::new();
        let mut out = Vec::with_capacity(paths.len());
        for teks in paths {
            let p = jalur::dari_frontend(teks)?;
            let bagian = jalur::bagian(&p);
            let mut terbaik: Option<(u64, usize, NodeId)> = None;
            let mut akar = false;
            for (si, s) in snap.iter().enumerate() {
                match cari_di_pohon(si, &s.tree, &s.key, &bagian, &mut cache) {
                    Cari::Ketemu(id) if terbaik.is_none_or(|(seq, _, _)| s.seq > seq) => terbaik = Some((s.seq, si, id)),
                    Cari::Ketemu(_) | Cari::Tidak => {}
                    Cari::Akar => akar = true,
                    Cari::Ambigu => {
                        return Err(AppError::new("path_ambigu", format!("Ada dua item yang hanya beda huruf besar-kecil, tidak bisa dipastikan mana yang dimaksud: {teks}")));
                    }
                }
            }
            let Some((_, si, id)) = terbaik else {
                return Err(if akar {
                    AppError::new("akar_pindaian", format!("{teks} adalah folder yang dipindai. Pilih isinya, bukan folder pindaian itu sendiri."))
                } else {
                    AppError::new("path_tidak_dipindai", format!("Path ini tidak ada di hasil pindaian: {teks}. Pindai ulang bila file baru dibuat."))
                });
            };
            let t = &snap[si].tree;
            let n: &Node = t.node(id);
            out.push(Terpilih { path: t.path_of(id), size: n.size, mtime: n.mtime, is_dir: n.is_dir, name: n.name.to_string(), link: n.link });
        }
        Ok(out)
    }

    /// Path menjadi `Target` (ukuran dan waktu ubah dari pindaian, supaya lega-core menolak file yang berubah).
    pub fn resolve_targets(&self, paths: &[String]) -> Result<Vec<Target>, AppError> {
        Ok(self.selesaikan(paths)?.into_iter().map(Target::from).collect())
    }

    /// Tolak seluruh permintaan bila ada target terlindungi (R-12, ditegakkan di backend).
    pub fn tolak_terlindungi(&self, paths: &[&Path]) -> Result<(), AppError> {
        let buruk: Vec<String> = paths.iter().filter(|p| is_protected(p, &self.protect)).map(|p| p.display().to_string()).collect();
        if buruk.is_empty() {
            return Ok(());
        }
        let contoh: Vec<&str> = buruk.iter().take(3).map(String::as_str).collect();
        Err(AppError::new(
            "terlindungi",
            format!("Area terlindungi tidak bisa dihapus atau dipindahkan ({}{}). Tidak ada yang diubah.", contoh.join(", "), if buruk.len() > 3 { ", dan lainnya" } else { "" }),
        ))
    }

    // ----- sesudah operasi --------------------------------------------------------------------------------------

    /// Terapkan hasil operasi ke pohon dan grup duplikat tanpa memindai ulang (R-30).
    ///
    /// - Item yang benar-benar hilang dari asalnya (`done`) dikeluarkan lewat `Tree::apply_removed`, dan semua anggota
    ///   grup duplikat di atau di bawah path itu ikut dibuang.
    /// - Pohon yang root-nya di atau di bawah path yang hilang sepenuhnya (pindaian bersarang, mis. `C:\x\y` saat
    ///   `C:\x\y` dihapus lewat pohon `C:\x`) dibuang dari state: [`HasilTerap::dibuang`].
    /// - Item yang dilewati di dalam folder yang `done` (tautan dan hanya-online yang tertinggal saat folder dipindah
    ///   antar drive) membuat folder itu tidak dikeluarkan; pohon yang memuatnya DAN pohon bersarang di bawahnya
    ///   ditandai perlu dipindai ulang.
    /// - `tandai`: path yang kini berisi item baru (tujuan pindah, hasil urungkan); pohon yang memuatnya ditandai.
    ///
    /// `urungkan`: laporan urungkan. Yang `done` di sana adalah item yang DIPULIHKAN (path itu ada lagi), bukan yang hilang:
    /// tidak ada node dikeluarkan, tidak ada pohon dibuang, tidak ada anggota grup dibuang; hanya `tandai` yang dipakai.
    pub fn terapkan_laporan(&self, rep: &OpReport, tandai: &[PathBuf], urungkan: bool) -> HasilTerap {
        let dilewati: Vec<Vec<String>> = rep.skipped.iter().map(|(p, _)| jalur::kunci(p)).collect();
        let mut hilang: Vec<PathBuf> = Vec::new();
        let mut sebagian: Vec<PathBuf> = Vec::new();
        for it in rep.done.iter().filter(|_| !urungkan) {
            let k = jalur::kunci(&it.from);
            if dilewati.iter().any(|d| di_bawah_ketat(d, &k)) {
                sebagian.push(it.from.clone());
            } else {
                hilang.push(it.from.clone());
            }
        }
        let mut perlu: HashSet<usize> = HashSet::new();
        let mut g = self.kunci();
        let mut cache: CacheAnak = HashMap::new();
        // Cari dulu (pembaca), baru ubah.
        let mut keluar: Vec<Vec<NodeId>> = vec![Vec::new(); g.slots.len()];
        for p in &hilang {
            let bagian = jalur::bagian(p);
            for (si, s) in g.slots.iter().enumerate() {
                if let Cari::Ketemu(id) = cari_di_pohon(si, &s.tree, &s.key, &bagian, &mut cache) {
                    keluar[si].push(id);
                }
            }
        }
        for p in sebagian.iter().chain(tandai.iter()) {
            let k = jalur::kunci(p);
            for (si, s) in g.slots.iter().enumerate() {
                if di_bawah_atau_sama(&k, &s.key) {
                    perlu.insert(si);
                }
            }
        }
        for p in &sebagian {
            let k = jalur::kunci(p);
            for (si, s) in g.slots.iter().enumerate() {
                if di_bawah_atau_sama(&s.key, &k) {
                    perlu.insert(si);
                }
            }
        }
        for (si, ids) in keluar.into_iter().enumerate() {
            if !ids.is_empty() {
                Arc::make_mut(&mut g.slots[si].tree).apply_removed(&ids);
            }
        }
        for &si in &perlu {
            g.slots[si].perlu_pindai_ulang = true;
        }
        let keys: HashSet<Vec<String>> = hilang.iter().map(|p| jalur::kunci(p)).collect();
        if !keys.is_empty() {
            kurangi_grup(&mut g.dup, &keys);
        }
        // Pohon bersarang di dalam path yang hilang sepenuhnya tidak punya isi lagi.
        let mut dibuang: Vec<String> = Vec::new();
        let mut roots_perlu: Vec<String> = Vec::new();
        for (si, s) in g.slots.iter().enumerate() {
            let root = crate::dto::teks(&s.tree.root_path);
            if keys.iter().any(|k| di_bawah_atau_sama(&s.key, k)) {
                dibuang.push(root);
            } else if perlu.contains(&si) {
                roots_perlu.push(root);
            }
        }
        if !dibuang.is_empty() {
            g.slots.retain(|s| !keys.iter().any(|k| di_bawah_atau_sama(&s.key, k)));
            g.tree_gen += 1;
        }
        roots_perlu.sort();
        dibuang.sort();
        self.urutan.buang_mati();
        self.cari.buang_mati();
        HasilTerap { perlu: roots_perlu, dibuang }
    }

    /// Grup duplikat saat ini (yang sudah pasti, final atau mengalir).
    pub(crate) fn semua_grup(&self) -> Vec<DupGroup> {
        let g = self.kunci();
        if g.dup.job.is_some() { g.dup.mengalir.clone() } else { g.dup.akhir.clone() }
    }
}

/// Buang dari semua grup setiap anggota yang berada di atau di bawah salah satu `keys` (file atau folder yang hilang);
/// grup di bawah dua salinan dihapus, penghematan dihitung ulang.
fn kurangi_grup(d: &mut StatusDup, keys: &HashSet<Vec<String>>) {
    for daftar in [&mut d.mengalir, &mut d.akhir] {
        for g in daftar.iter_mut() {
            g.files.retain(|f| !tercakup(&jalur::kunci(&f.path), keys));
            g.savings = g.size.saturating_mul(g.files.len().saturating_sub(1) as u64);
        }
        daftar.retain(|g| g.files.len() >= 2);
    }
    if d.job.is_some() {
        d.dihapus.extend(keys.iter().cloned());
    }
}

/// `k` sama dengan atau di bawah salah satu path di `keys` (diperiksa lewat awalan, jadi murah untuk banyak path).
pub(crate) fn tercakup(k: &[String], keys: &HashSet<Vec<String>>) -> bool {
    (1..=k.len()).any(|n| keys.contains(&k[..n]))
}

impl AppState {
    /// Tandai pohon yang memuat salah satu `paths` sebagai perlu dipindai ulang; kembalikan root-nya.
    pub fn tandai_perlu_pindai(&self, paths: &[PathBuf]) -> Vec<String> {
        self.tandai_dengan(paths, false)
    }

    /// Seperti [`Self::tandai_perlu_pindai`], tetapi juga pohon bersarang di bawah path (dipakai saat operasi panik
    /// sesudah mungkin mengubah berkas: isi folder itu tidak lagi bisa dipercaya).
    pub fn tandai_terpengaruh(&self, paths: &[PathBuf]) -> Vec<String> {
        self.tandai_dengan(paths, true)
    }

    fn tandai_dengan(&self, paths: &[PathBuf], dengan_dalam: bool) -> Vec<String> {
        let mut g = self.kunci();
        let mut roots = Vec::new();
        for s in g.slots.iter_mut() {
            if paths.iter().any(|p| {
                let k = jalur::kunci(p);
                di_bawah_atau_sama(&k, &s.key) || (dengan_dalam && di_bawah_atau_sama(&s.key, &k))
            }) {
                s.perlu_pindai_ulang = true;
                roots.push(crate::dto::teks(&s.tree.root_path));
            }
        }
        roots.sort();
        roots
    }

    pub(crate) fn epoch_sekarang(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }
}
