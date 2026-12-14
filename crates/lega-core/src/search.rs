//! Pencarian kata kunci dan nama mirip di nama file/folder hasil pindaian (R-19, R-20, R-22).
//!
//! Hanya membaca nama di memori; tidak menyentuh disk. Pencarian isi arsip (kelompok
//! `Arsip`, R-21) ditambahkan di modul `archive` (Tugas 12): di sini `archive_hits` selalu 0.
//!
//! Penilaian (R-20), setelah [`normalize`] (NFD, tanda gabung dibuang, huruf kecil):
//! 1. nama mengandung kata kunci: `Nama`, skor 1,0;
//! 2. (a) nama tanpa pemisah mengandung kata kunci tanpa pemisah: `Mirip`, skor 0,95;
//! 3. (b) Jaro-Winkler tertinggi antara kata kunci dan tiap token atau gabungan dua token
//!    bersebelahan; `Mirip` bila >= 0,85 (skor dijepit < 1,0).
//!
//! Pemisah = karakter non-alfanumerik setelah normalisasi. Untuk file, ekstensi terakhir
//! dibuang dulu agar ".pdf" tidak memengaruhi skor. Kata kunci < 3 karakter hanya
//! memakai kecocokan `Nama` (tanpa fuzzy, mencegah derau). Pada (b) hanya token yang
//! panjangnya dalam +-max(2, panjang_kata_kunci / 3) yang dibandingkan.

use std::path::PathBuf;

use rayon::prelude::*;
use serde::Serialize;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::tree::{NodeId, Tree};

/// Kelompok hasil (R-20). Urutan deklarasi = urutan tampil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum MatchGroup {
    Nama,
    Mirip,
    Arsip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindFilter {
    Semua,
    File,
    Folder,
}

#[derive(Debug, Clone)]
pub struct SearchOpts {
    /// Cari nama mirip (kelompok 2).
    pub fuzzy: bool,
    /// Periksa isi arsip (kelompok 3). Dipakai Tugas 12; diabaikan oleh `search_names`.
    pub archives: bool,
    /// Batasi ke drive ini (awalan `root_path` pohon). `None` = semua. `Some(vec![])` = tidak ada.
    pub drives: Option<Vec<PathBuf>>,
    pub kind: KindFilter,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub id: NodeId,
    /// Indeks pohon di irisan yang diberikan ke `search_names` (NodeId hanya unik per pohon).
    pub tree_idx: usize,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub group: MatchGroup,
    /// 1,0 untuk `Nama`; 0,85..1,0 untuk `Mirip`.
    pub score: f32,
    pub archive_hits: u32,
    pub archive_note: Option<String>,
    /// Status awal "Relevan" (R-22).
    pub relevant: bool,
}

/// Status awal Relevan menurut kelompok (R-22): hanya kelompok 1.
pub fn relevan_awal(g: MatchGroup) -> bool {
    g == MatchGroup::Nama
}

const AMBANG_MIRIP: f64 = 0.85;
const SKOR_PEMISAH_DIBUANG: f32 = 0.95;
const SKOR_MIRIP_MAKS: f32 = 0.999;
const PANJANG_MIN_FUZZY: usize = 3;

/// NFD, buang tanda gabung (aksen), huruf kecil.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    normalize_into(s, &mut out);
    out
}

fn normalize_into(s: &str, out: &mut String) {
    out.clear();
    if s.is_ascii() {
        out.extend(s.bytes().map(|b| b.to_ascii_lowercase() as char));
    } else {
        for c in s.nfd().filter(|c| !is_combining_mark(*c)) {
            out.extend(c.to_lowercase());
        }
    }
}

/// Kata kunci yang sudah dinormalisasi sekali.
struct Kw {
    norm: String,
    /// Hanya karakter alfanumerik.
    stripped: String,
    /// Jumlah karakter `norm` (kata kunci kurang dari 3 karakter tidak di-fuzzy).
    nchars: usize,
    nstripped: usize,
}

impl Kw {
    fn new(kw: &str) -> Option<Kw> {
        let norm = normalize(kw.trim());
        if norm.is_empty() {
            return None;
        }
        let stripped: String = norm.chars().filter(|c| c.is_alphanumeric()).collect();
        Some(Kw { nchars: norm.chars().count(), nstripped: stripped.chars().count(), norm, stripped })
    }

    fn fuzzy_ok(&self) -> bool {
        self.nchars >= PANJANG_MIN_FUZZY && self.nstripped >= PANJANG_MIN_FUZZY
    }
}

/// Bagian nama yang dinilai: file tanpa ekstensi terakhir (".gitignore" tetap utuh).
fn dasar(name: &str, is_dir: bool) -> &str {
    if is_dir {
        return name;
    }
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

/// Buffer kerja per thread agar tidak mengalokasi per node.
#[derive(Default)]
struct Buf {
    norm: String,
    strip: String,
    join: String,
}

fn score(name: &str, is_dir: bool, kw: &Kw, fuzzy: bool, b: &mut Buf) -> Option<(MatchGroup, f32)> {
    normalize_into(dasar(name, is_dir), &mut b.norm);
    if b.norm.contains(kw.norm.as_str()) {
        return Some((MatchGroup::Nama, 1.0));
    }
    if !fuzzy || !kw.fuzzy_ok() {
        return None;
    }
    // (a) pemisah dibuang.
    b.strip.clear();
    b.strip.extend(b.norm.chars().filter(|c| c.is_alphanumeric()));
    if b.strip.contains(kw.stripped.as_str()) {
        return Some((MatchGroup::Mirip, SKOR_PEMISAH_DIBUANG));
    }
    // (b) Jaro-Winkler atas token dan gabungan dua token bersebelahan.
    let toleransi = 2.max(kw.nstripped / 3);
    let dekat = |n: usize| n.abs_diff(kw.nstripped) <= toleransi;
    let mut terbaik = 0.0f64;
    let mut prev: Option<&str> = None;
    let mut prev_len = 0usize;
    for tok in b.norm.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()) {
        let len = if tok.is_ascii() { tok.len() } else { tok.chars().count() };
        if dekat(len) {
            terbaik = terbaik.max(strsim::jaro_winkler(tok, &kw.stripped));
        }
        if let Some(p) = prev
            && dekat(prev_len + len)
        {
            b.join.clear();
            b.join.push_str(p);
            b.join.push_str(tok);
            terbaik = terbaik.max(strsim::jaro_winkler(&b.join, &kw.stripped));
        }
        prev = Some(tok);
        prev_len = len;
    }
    if terbaik >= AMBANG_MIRIP {
        return Some((MatchGroup::Mirip, (terbaik as f32).min(SKOR_MIRIP_MAKS)));
    }
    None
}

/// Nilai nama (diperlakukan sebagai file: ekstensi terakhir diabaikan) terhadap kata kunci.
/// `None` bila kata kunci kosong atau tidak cocok. Selalu mengaktifkan fuzzy.
pub fn name_score(name: &str, kw: &str) -> Option<(MatchGroup, f32)> {
    name_score_for(name, false, kw)
}

/// Seperti [`name_score`], dengan `is_dir`: folder tidak dibuang ekstensinya.
pub fn name_score_for(name: &str, is_dir: bool, kw: &str) -> Option<(MatchGroup, f32)> {
    let kw = Kw::new(kw)?;
    score(name, is_dir, &kw, true, &mut Buf::default())
}

/// Cari nama file/folder yang cocok di semua pohon (R-19, R-20). Akar, node terhapus, dan
/// tautan dilewati. Folder yang cocok tidak diperluas ke isinya. Urutan: kelompok, skor
/// menurun, path. Path hanya disusun untuk yang cocok.
pub fn search_names(trees: &[&Tree], kw: &str, o: &SearchOpts) -> Vec<Hit> {
    let Some(kw) = Kw::new(kw) else { return Vec::new() };
    let kw = &kw;
    let mut mentah: Vec<(usize, NodeId, MatchGroup, f32)> = Vec::new();
    for (ti, t) in trees.iter().enumerate() {
        if let Some(drives) = &o.drives
            && !drives.iter().any(|d| t.root_path.starts_with(d))
        {
            continue;
        }
        let ketemu: Vec<(usize, NodeId, MatchGroup, f32)> = t
            .nodes
            .par_iter()
            .enumerate()
            .map_init(Buf::default, |b, (i, n)| {
                if n.parent.is_none() || n.link {
                    return None;
                }
                match o.kind {
                    KindFilter::File if n.is_dir => return None,
                    KindFilter::Folder if !n.is_dir => return None,
                    _ => {}
                }
                let id = NodeId(i as u32);
                if t.is_removed(id) {
                    return None;
                }
                score(&n.name, n.is_dir, kw, o.fuzzy, b).map(|(g, s)| (ti, id, g, s))
            })
            .flatten()
            .collect();
        mentah.extend(ketemu);
    }
    let mut hits: Vec<Hit> = mentah
        .into_iter()
        .map(|(ti, id, group, score)| {
            let t = trees[ti];
            let n = t.node(id);
            Hit {
                id,
                tree_idx: ti,
                path: t.path_of(id),
                is_dir: n.is_dir,
                size: n.size,
                group,
                score,
                archive_hits: 0,
                archive_note: None,
                relevant: relevan_awal(group),
            }
        })
        .collect();
    hits.sort_by(|a, b| {
        a.group
            .cmp(&b.group)
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.path.cmp(&b.path))
    });
    hits
}
