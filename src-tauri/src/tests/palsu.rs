//! Perkakas test: pemancar palsu, `Berkas` palsu (tidak pernah menyentuh Recycle Bin atau drive nyata),
//! lingkup aset palsu, sumber drive palsu, dan pembangun pohon sintetis. Semua file nyata hanya ada di
//! folder sementara milik test.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use lega_core::drives::{DriveInfo, DriveKind, RecycleInfo};
use lega_core::ops::movefs::{Dest, MoveOpts};
use lega_core::ops::{OpError, OpReport, Target};
use lega_core::{Category, Journal, Node, NodeId, OpItem, ProtectCtx, Tree};
use serde_json::Value;

use crate::drives::SumberDrive;
use crate::events::Pemancar;
use crate::fileops::{Berkas, HasilKosong};
use crate::state::{AppState, Konfigurasi};

pub const MTIME: i64 = 1_700_000_000;

// ---------------------------------------------------------------------------------------------
// Pemancar
// ---------------------------------------------------------------------------------------------

type Pengait = Box<dyn Fn(&Value) + Send + Sync>;

#[derive(Default)]
pub struct PemancarPalsu {
    kejadian: Mutex<Vec<(String, Value)>>,
    pengait: Mutex<Vec<(String, Arc<Pengait>)>>,
    cv: Condvar,
}

impl PemancarPalsu {
    pub fn baru() -> Arc<PemancarPalsu> {
        Arc::new(PemancarPalsu::default())
    }

    /// Jalankan `f` setiap kali `event` dipancarkan (di thread pemancar, tanpa memegang kunci apa pun).
    pub fn pada(&self, event: &str, f: impl Fn(&Value) + Send + Sync + 'static) {
        self.pengait.lock().unwrap().push((event.to_string(), Arc::new(Box::new(f))));
    }

    pub fn ambil(&self, event: &str) -> Vec<Value> {
        self.kejadian.lock().unwrap().iter().filter(|(e, _)| e == event).map(|(_, v)| v.clone()).collect()
    }

    /// Tunggu sampai `event` muncul sedikitnya `n` kali (paling lama 20 detik).
    pub fn tunggu_n(&self, event: &str, n: usize) -> Vec<Value> {
        let batas = Instant::now() + Duration::from_secs(20);
        let mut g = self.kejadian.lock().unwrap();
        loop {
            let v: Vec<Value> = g.iter().filter(|(e, _)| e == event).map(|(_, v)| v.clone()).collect();
            if v.len() >= n {
                return v;
            }
            let sisa = batas.saturating_duration_since(Instant::now());
            assert!(!sisa.is_zero(), "event {event} tidak muncul {n} kali dalam 20 detik");
            g = self.cv.wait_timeout(g, sisa).unwrap().0;
        }
    }

    pub fn tunggu(&self, event: &str) -> Value {
        self.tunggu_n(event, 1).remove(0)
    }
}

impl Pemancar for PemancarPalsu {
    fn emit(&self, event: &str, payload: Value) {
        // Pengait berjalan lebih dulu dan tanpa kunci apa pun (boleh memanggil kembali perintah). Event baru tercatat
        // sesudahnya, sehingga test yang menunggu event ini pasti melihat efek pengaitnya.
        let pengait: Vec<Arc<Pengait>> = self.pengait.lock().unwrap().iter().filter(|(e, _)| e == event).map(|(_, f)| f.clone()).collect();
        for f in pengait {
            f(&payload);
        }
        self.kejadian.lock().unwrap().push((event.to_string(), payload));
        self.cv.notify_all();
    }
}

// ---------------------------------------------------------------------------------------------
// Berkas palsu
// ---------------------------------------------------------------------------------------------

/// Galat lega-core palsu yang menjaga jenisnya (OpError tidak bisa di-clone).
#[derive(Clone, Debug)]
pub enum GalatPalsu {
    Os(String),
    TidakBisaDiurungkan(String),
    TidakBerlaku(String),
    SudahKosong(String),
    SebagianGagal(String),
}

impl GalatPalsu {
    pub fn buat(&self) -> OpError {
        match self {
            GalatPalsu::Os(m) => OpError::Os(m.clone()),
            GalatPalsu::TidakBisaDiurungkan(m) => OpError::TidakBisaDiurungkan(m.clone()),
            GalatPalsu::TidakBerlaku(m) => OpError::TidakBerlaku(m.clone()),
            GalatPalsu::SudahKosong(m) => OpError::SudahKosong(m.clone()),
            GalatPalsu::SebagianGagal(m) => OpError::SebagianGagal { bytes: 1, gagal: vec![(std::path::PathBuf::from("Q:\\asal"), m.clone())] },
        }
    }
}

pub type FungsiHapus = Arc<dyn Fn(&[Target]) -> Result<OpReport, OpError> + Send + Sync>;

/// Laporan sukses untuk semua target.
pub fn semua_berhasil(t: &[Target]) -> OpReport {
    let done: Vec<OpItem> = t
        .iter()
        .map(|x| OpItem { from: x.path.clone(), to: None, size: x.size, ok: true, error: None, dipulihkan: None })
        .collect();
    OpReport { op_id: 7, bytes: done.iter().map(|d| d.size).sum(), done, ..OpReport::default() }
}

pub struct BerkasPalsu {
    /// Nama panggilan berurutan, mis. "recycle", "karantina", "pindah", "kosongkan_bin", "kosongkan_karantina", "urungkan".
    pub panggilan: Mutex<Vec<String>>,
    /// Target yang diterima panggilan hapus/karantina/pindah terakhir.
    pub target_terakhir: Mutex<Vec<Target>>,
    pub recycle_fn: Mutex<Option<FungsiHapus>>,
    pub karantina_fn: Mutex<Option<FungsiHapus>>,
    pub pindah_fn: Mutex<Option<FungsiHapus>>,
    /// `true`: `move_items` memakai lega-core sungguhan (aman: hanya menyentuh folder sementara test).
    pub pindah_nyata: AtomicBool,
    /// Yang dibaca ulang sebelum mengosongkan bin.
    pub info_bin: Mutex<Option<DriveInfo>>,
    pub hasil_kosong_bin: Mutex<Result<HasilKosong, GalatPalsu>>,
    pub hasil_kosong_karantina: Mutex<Result<HasilKosong, GalatPalsu>>,
    pub hasil_urungkan: Mutex<Option<Result<OpReport, GalatPalsu>>>,
    /// Urutan panggilan `on_progress` yang dimainkan `move_items` palsu.
    pub progres_palsu: Mutex<Vec<(u64, u64)>>,
    pub id_urungkan: Mutex<Vec<u64>>,
    /// Nilai bendera batal yang dilihat `move_items` palsu sesudah pekerjaannya selesai.
    pub cancel_terlihat: AtomicBool,
}

impl BerkasPalsu {
    pub fn baru() -> Arc<BerkasPalsu> {
        Arc::new(BerkasPalsu {
            panggilan: Mutex::default(),
            target_terakhir: Mutex::default(),
            recycle_fn: Mutex::default(),
            karantina_fn: Mutex::default(),
            pindah_fn: Mutex::default(),
            pindah_nyata: AtomicBool::new(false),
            info_bin: Mutex::new(Some(drive_palsu('Q', 100))),
            hasil_kosong_bin: Mutex::new(Ok(HasilKosong { freed: Some(1234), bytes: None, peringatan: None })),
            hasil_kosong_karantina: Mutex::new(Ok(HasilKosong { freed: Some(55), bytes: Some(60), peringatan: None })),
            hasil_urungkan: Mutex::default(),
            progres_palsu: Mutex::default(),
            id_urungkan: Mutex::default(),
            cancel_terlihat: AtomicBool::new(false),
        })
    }

    pub fn jumlah(&self, nama: &str) -> usize {
        self.panggilan.lock().unwrap().iter().filter(|n| *n == nama).count()
    }

    pub fn semua(&self) -> Vec<String> {
        self.panggilan.lock().unwrap().clone()
    }

    fn catat(&self, nama: &str, t: &[Target]) {
        self.panggilan.lock().unwrap().push(nama.to_string());
        *self.target_terakhir.lock().unwrap() = t.to_vec();
    }

    fn jalankan(&self, f: &Mutex<Option<FungsiHapus>>, t: &[Target]) -> Result<OpReport, OpError> {
        // Kunci dilepas sebelum memanggil fungsi (fungsi boleh memblokir).
        let fungsi = f.lock().unwrap().clone();
        match fungsi {
            Some(f) => f(t),
            None => Ok(semua_berhasil(t)),
        }
    }
}

impl Berkas for BerkasPalsu {
    fn recycle(&self, t: Vec<Target>, _ctx: &ProtectCtx, _j: &Journal) -> Result<OpReport, OpError> {
        self.catat("recycle", &t);
        self.jalankan(&self.recycle_fn, &t)
    }

    fn quarantine(&self, t: Vec<Target>, _ctx: &ProtectCtx, _j: &Journal, _now: i64) -> Result<OpReport, OpError> {
        self.catat("karantina", &t);
        self.jalankan(&self.karantina_fn, &t)
    }

    fn move_items(
        &self,
        t: Vec<Target>,
        dest: &Dest,
        ctx: &ProtectCtx,
        j: &Journal,
        on_progress: &dyn Fn(u64, u64),
        on_item: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<OpReport, OpError> {
        self.catat("pindah", &t);
        if self.pindah_nyata.load(Ordering::SeqCst) {
            return lega_core::ops::movefs::move_items_berhitung(t, dest, ctx, j, MoveOpts::default(), on_progress, on_item, cancel);
        }
        for (a, b) in self.progres_palsu.lock().unwrap().clone() {
            on_progress(a, b);
        }
        on_progress(t.len() as u64, t.len() as u64);
        let hasil = self.jalankan(&self.pindah_fn, &t);
        self.cancel_terlihat.store(cancel.load(Ordering::SeqCst), Ordering::SeqCst);
        hasil
    }

    fn info_drive(&self, _root: &Path) -> Result<Option<DriveInfo>, OpError> {
        Ok(self.info_bin.lock().unwrap().clone())
    }

    fn empty_recycle(&self, _drive: &Path, _j: &Journal) -> Result<HasilKosong, OpError> {
        self.panggilan.lock().unwrap().push("kosongkan_bin".into());
        clone_hasil(&self.hasil_kosong_bin.lock().unwrap())
    }

    fn empty_quarantine(&self, _p: &lega_core::ops::delete::PeriksaKarantina, _ctx: &ProtectCtx, _j: &Journal) -> Result<HasilKosong, OpError> {
        self.panggilan.lock().unwrap().push("kosongkan_karantina".into());
        clone_hasil(&self.hasil_kosong_karantina.lock().unwrap())
    }

    fn undo(&self, op_id: u64, _j: &Journal) -> Result<OpReport, OpError> {
        self.panggilan.lock().unwrap().push("urungkan".into());
        self.id_urungkan.lock().unwrap().push(op_id);
        match self.hasil_urungkan.lock().unwrap().as_ref() {
            Some(Ok(r)) => Ok(r.clone()),
            Some(Err(e)) => Err(e.buat()),
            None => Ok(OpReport { op_id, ..OpReport::default() }),
        }
    }
}

fn clone_hasil(r: &Result<HasilKosong, GalatPalsu>) -> Result<HasilKosong, OpError> {
    match r {
        Ok(h) => Ok(h.clone()),
        Err(e) => Err(e.buat()),
    }
}

/// Blokir sampai dilepas: dipakai untuk menahan satu operasi di tengah jalan.
#[derive(Default)]
pub struct Gerbang {
    terbuka: Mutex<bool>,
    cv: Condvar,
    sampai: Mutex<bool>,
    cv_sampai: Condvar,
}

impl Gerbang {
    pub fn baru() -> Arc<Gerbang> {
        Arc::new(Gerbang::default())
    }
    /// Dipanggil pekerja: beri tahu "sudah sampai di sini" lalu tunggu `buka`.
    pub fn tahan(&self) {
        *self.sampai.lock().unwrap() = true;
        self.cv_sampai.notify_all();
        let mut g = self.terbuka.lock().unwrap();
        let batas = Instant::now() + Duration::from_secs(30);
        while !*g {
            let sisa = batas.saturating_duration_since(Instant::now());
            if sisa.is_zero() {
                return; // jangan menggantung selamanya bila test gagal
            }
            g = self.cv.wait_timeout(g, sisa).unwrap().0;
        }
    }
    pub fn tunggu_sampai(&self) {
        let mut g = self.sampai.lock().unwrap();
        let batas = Instant::now() + Duration::from_secs(20);
        while !*g {
            let sisa = batas.saturating_duration_since(Instant::now());
            assert!(!sisa.is_zero(), "pekerja tidak pernah sampai ke gerbang");
            g = self.cv_sampai.wait_timeout(g, sisa).unwrap().0;
        }
    }
    pub fn buka(&self) {
        *self.terbuka.lock().unwrap() = true;
        self.cv.notify_all();
    }
}

// ---------------------------------------------------------------------------------------------
// Sumber drive palsu
// ---------------------------------------------------------------------------------------------

pub fn drive_palsu(huruf: char, free: u64) -> DriveInfo {
    DriveInfo {
        volume: Some(format!("vol-{huruf}")),
        root: PathBuf::from(format!("{huruf}:\\")),
        label: String::new(),
        kind: DriveKind::Lokal,
        fs: "NTFS".into(),
        total: 1 << 40,
        free,
        recycle: RecycleInfo { supported: true, size: 0, items: 0, max_bytes: Some(1 << 30), nuke_on_delete: false, query_failed: false },
    }
}

pub struct SumberPalsu {
    /// `None` = diturunkan dari huruf drive di `daftar`.
    pub topeng: Mutex<Option<u32>>,
    pub daftar: Mutex<Vec<DriveInfo>>,
    /// Jumlah `info()` per huruf drive.
    pub panggilan: Mutex<std::collections::HashMap<char, usize>>,
    /// Drive yang `info()`-nya memblokir sampai gerbang dibuka (drive yang menggantung).
    pub macet: Mutex<std::collections::HashMap<char, Arc<Gerbang>>>,
    pub bersamaan: AtomicUsize,
    pub bersamaan_maks: AtomicUsize,
    /// Huruf yang `info()`-nya panik.
    pub panik: Mutex<std::collections::HashSet<char>>,
}

impl SumberPalsu {
    pub fn baru(daftar: Vec<DriveInfo>, topeng: Option<u32>) -> Arc<SumberPalsu> {
        Arc::new(SumberPalsu {
            topeng: Mutex::new(topeng),
            daftar: Mutex::new(daftar),
            panggilan: Mutex::default(),
            macet: Mutex::default(),
            bersamaan: AtomicUsize::new(0),
            bersamaan_maks: AtomicUsize::new(0),
            panik: Mutex::default(),
        })
    }

    pub fn total_panggilan(&self) -> usize {
        self.panggilan.lock().unwrap().values().sum()
    }

    pub fn panggilan_drive(&self, c: char) -> usize {
        self.panggilan.lock().unwrap().get(&c).copied().unwrap_or(0)
    }
}

fn huruf_root(r: &Path) -> char {
    r.to_string_lossy().chars().next().unwrap_or('?').to_ascii_uppercase()
}

impl SumberDrive for SumberPalsu {
    fn topeng(&self) -> u32 {
        match *self.topeng.lock().unwrap() {
            Some(t) => t,
            None => self.daftar.lock().unwrap().iter().fold(0, |m, d| m | (1 << (huruf_root(&d.root) as u8 - b'A'))),
        }
    }
    fn info(&self, root: &Path) -> Option<DriveInfo> {
        let c = huruf_root(root);
        *self.panggilan.lock().unwrap().entry(c).or_insert(0) += 1;
        let n = self.bersamaan.fetch_add(1, Ordering::SeqCst) + 1;
        self.bersamaan_maks.fetch_max(n, Ordering::SeqCst);
        // Data dibaca lebih dulu, lalu (bila macet) menunggu: hasil yang terlambat membawa data zamannya.
        let d = self.daftar.lock().unwrap().iter().find(|d| huruf_root(&d.root) == c).cloned();
        let g = self.macet.lock().unwrap().get(&c).cloned();
        if let Some(g) = g {
            g.tahan();
        }
        self.bersamaan.fetch_sub(1, Ordering::SeqCst);
        if self.panik.lock().unwrap().contains(&c) {
            panic!("pembacaan drive panik (uji)");
        }
        d
    }
}

// ---------------------------------------------------------------------------------------------
// Lingkungan
// ---------------------------------------------------------------------------------------------

/// Konteks dengan drive sistem palsu `Q:`: folder sementara di drive lain tidak terlindungi.
pub fn ctx_bebas() -> ProtectCtx {
    ProtectCtx::new(Path::new("Q:\\"), Path::new("Q:\\Windows"), Path::new("Q:\\Users\\uji"), Path::new("Q:\\Users"))
}

pub struct Lingkungan {
    pub st: Arc<AppState>,
    pub em: Arc<PemancarPalsu>,
    pub berkas: Arc<BerkasPalsu>,
    pub sumber: Arc<SumberPalsu>,
    pub registri: Arc<crate::drives::RegistriBaca>,
    /// Folder data aplikasi (riwayat, terakhir dipakai).
    pub data: tempfile::TempDir,
    /// Folder file uji.
    pub tmp: tempfile::TempDir,
}

impl Lingkungan {
    pub fn baru() -> Lingkungan {
        Self::dengan(true)
    }

    pub fn tanpa_jurnal() -> Lingkungan {
        Self::dengan(false)
    }

    fn dengan(jurnal_ok: bool) -> Lingkungan {
        let data = tempfile::tempdir().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let em = PemancarPalsu::baru();
        let berkas = BerkasPalsu::baru();
        let sumber = SumberPalsu::baru(vec![drive_palsu('Q', 1 << 30)], None);
        let jurnal = if jurnal_ok { Journal::open(data.path()).map(Arc::new).map_err(|e| e.to_string()) } else { Err("Riwayat tidak bisa dibuka (uji)".to_string()) };
        let registri = crate::drives::RegistriBaca::baru();
        let st = AppState::baru(Konfigurasi {
            data_dir: data.path().to_path_buf(),
            protect: ctx_bebas(),
            journal: jurnal,
            berkas: berkas.clone(),
            em: em.clone(),
            sumber_drive: sumber.clone(),
            registri: registri.clone(),
        });
        Lingkungan { st, em, berkas, sumber, registri, data, tmp }
    }

    pub fn p(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }

    /// Buat file berisi `size` byte `isi` (beserta folder induknya).
    pub fn file(&self, rel: &str, size: usize) -> PathBuf {
        self.file_isi(rel, &vec![b'x'; size])
    }

    pub fn file_isi(&self, rel: &str, isi: &[u8]) -> PathBuf {
        let p = self.p(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, isi).unwrap();
        p
    }

    /// Pindai folder sungguhan (hanya membaca) dan pasang hasilnya.
    pub fn pindai(&self, path: &Path) {
        let batal = AtomicBool::new(false);
        let tree = lega_core::scan(path, &|_| {}, &batal).expect("pindai folder uji");
        self.st.pasang_pohon(tree);
    }

    /// Buat folder uji.
    pub fn dir_uji(&self, rel: &str) -> PathBuf {
        let p = self.p(rel);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    pub fn pindai_tmp(&self) {
        self.pindai(self.tmp.path());
    }
}

// ---------------------------------------------------------------------------------------------
// Pohon sintetis
// ---------------------------------------------------------------------------------------------

/// Bangun pohon tanpa menyentuh disk. `berkas` = (path relatif dengan `/`, ukuran).
pub fn pohon_sintetis(root: &str, berkas: &[(&str, u64)]) -> Tree {
    fn tambah(nodes: &mut Vec<Node>, name: &str, parent: Option<NodeId>, is_dir: bool, size: u64) -> NodeId {
        nodes.push(Node {
            name: name.into(),
            parent,
            is_dir,
            size,
            files: if is_dir { 0 } else { 1 },
            mtime: MTIME,
            created: MTIME,
            category: Category::Lainnya,
            link: false,
            unreadable: false,
        });
        NodeId((nodes.len() - 1) as u32)
    }
    let mut nodes: Vec<Node> = Vec::new();
    let akar = tambah(&mut nodes, root, None, true, 0);
    let mut antrean: VecDeque<()> = VecDeque::new();
    antrean.clear();
    for (rel, size) in berkas {
        let bagian: Vec<&str> = rel.split('/').collect();
        let mut cur = akar;
        for (i, b) in bagian.iter().enumerate() {
            let terakhir = i == bagian.len() - 1;
            let ada = nodes.iter().position(|n| n.parent == Some(cur) && &*n.name == *b && n.is_dir == !terakhir);
            cur = match ada {
                Some(x) => NodeId(x as u32),
                None => tambah(&mut nodes, b, Some(cur), !terakhir, if terakhir { *size } else { 0 }),
            };
        }
        // Tambahkan ke semua leluhur.
        let mut p = nodes[cur.idx()].parent;
        while let Some(pid) = p {
            nodes[pid.idx()].size += *size;
            nodes[pid.idx()].files += 1;
            p = nodes[pid.idx()].parent;
        }
    }
    Tree::from_nodes(PathBuf::from(root), nodes, Vec::new())
}

/// Tar minimal (satu header 512 byte + data) berisi file `nama` dengan `isi`.
pub fn tar_sederhana(entri: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (nama, isi) in entri {
        let mut h = [0u8; 512];
        h[..nama.len()].copy_from_slice(nama.as_bytes());
        h[100..107].copy_from_slice(b"0000644");
        h[108..115].copy_from_slice(b"0000000");
        h[116..123].copy_from_slice(b"0000000");
        let ukuran = format!("{:011o}", isi.len());
        h[124..135].copy_from_slice(ukuran.as_bytes());
        h[136..147].copy_from_slice(b"00000000000");
        h[156] = b'0';
        h[257..262].copy_from_slice(b"ustar");
        h[263..265].copy_from_slice(b"00");
        h[148..156].copy_from_slice(b"        ");
        let sum: u32 = h.iter().map(|b| *b as u32).sum();
        let cks = format!("{:06o}\0 ", sum);
        h[148..156].copy_from_slice(cks.as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(isi);
        out.extend(std::iter::repeat_n(0u8, (512 - isi.len() % 512) % 512));
    }
    out.extend(std::iter::repeat_n(0u8, 1024));
    out
}

/// `view_children` halaman pertama memakai versi pohon yang sedang terpasang.
pub fn lihat(st: &std::sync::Arc<crate::state::AppState>, root: &str, node: Option<u32>, sort: &str, desc: bool) -> Result<crate::dto::ChildrenViewDto, crate::error::AppError> {
    let versi = node.and_then(|_| crate::commands::view_children(st, root, None, None, "size", true, 0, None, None).ok().map(|v| v.versi));
    crate::commands::view_children(st, root, node, versi, sort, desc, 0, None, None)
}
