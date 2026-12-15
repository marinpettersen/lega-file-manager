//! Pencarian kata kunci dan nama mirip di nama file/folder hasil pindaian (R-19, R-20, R-22).
//!
//! Hanya membaca nama di memori; tidak menyentuh disk. Pencarian isi arsip (kelompok
//! `Arsip`, R-21) ditambahkan di modul `archive` (Tugas 12): di sini `archive_hits` selalu 0.
//!
//! Penilaian (R-20), setelah [`normalize`] (lihat di sana untuk aturan aksen dan huruf kecil):
//! 1. nama mengandung kata kunci: `Nama`, skor 1,0;
//! 2. (a) nama tanpa pemisah mengandung kata kunci tanpa pemisah: skor 0,95;
//! 3. (b) Jaro-Winkler tertinggi antara kata kunci dan tiap token atau gabungan dua token
//!    bersebelahan, dihitung bila >= 0,85.
//!
//! Hasil `Mirip` memakai nilai tertinggi dari (a) dan (b), dijepit < 1,0.
//!
//! Pemisah = karakter non-alfanumerik setelah normalisasi. Token (b) juga dipecah di batas
//! camelCase pada teks yang huruf besar-kecilnya masih utuh: huruf kecil/angka diikuti huruf
//! besar, dan huruf besar yang diikuti huruf besar+kecil (`HTMLParser` = `html`, `parser`). Untuk file, ekstensi terakhir
//! dibuang dulu agar ".pdf" tidak memengaruhi skor. Kata kunci < 3 karakter hanya
//! memakai kecocokan `Nama` (tanpa fuzzy, mencegah derau). Pada (b) hanya token yang
//! panjangnya dalam +-max(2, panjang_kata_kunci / 3) yang dibandingkan.

use std::path::{Path, PathBuf};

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

/// Normalisasi untuk pencocokan: NFD, buang tanda gabung (aksen) hanya bila huruf dasarnya
/// Latin, Yunani, atau Sirilik, huruf kecil, lalu NFC.
///
/// Alasan: membuang semua tanda gabung membuat `が` sama dengan `か` (dakuten dibuang) dan
/// NFD memecah suku kata Hangul jadi jamo sehingga `하` cocok dengan `학`. Dengan aturan ini
/// tanda pada aksara lain tetap, dan NFC menyusun kembali Hangul. Catatan yang diketahui:
/// huruf lebar penuh (`ＺＥＴＡ`) tidak disamakan dengan ASCII (tanpa NFKD); `ı` (i tanpa titik)
/// tidak sama dengan `i`, sedangkan `İ` menjadi `i`.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    fold_into(s, &mut out, true);
    out
}

fn aksara_beraksen(c: char) -> bool {
    matches!(c,
        'A'..='Z' | 'a'..='z'
        | '\u{00C0}'..='\u{024F}' | '\u{1E00}'..='\u{1EFF}'
        | '\u{0370}'..='\u{03FF}' | '\u{1F00}'..='\u{1FFF}'
        | '\u{0400}'..='\u{052F}')
}

/// Seperti [`normalize`], dengan `lower = false` huruf besar-kecil dipertahankan (untuk camelCase).
fn fold_into(s: &str, out: &mut String, lower: bool) {
    out.clear();
    if s.is_ascii() {
        if lower {
            out.extend(s.bytes().map(|b| b.to_ascii_lowercase() as char));
        } else {
            out.push_str(s);
        }
        return;
    }
    let mut tmp = String::with_capacity(s.len());
    let mut buang = false; // tanda gabung dibuang bila huruf dasar sebelumnya beraksen
    for c in s.nfd() {
        if is_combining_mark(c) {
            if !buang {
                tmp.push(c);
            }
        } else {
            buang = aksara_beraksen(c);
            if lower {
                tmp.extend(c.to_lowercase());
            } else {
                tmp.push(c);
            }
        }
    }
    out.extend(tmp.nfc());
}

/// Pecah di non-alfanumerik dan batas camelCase; `f` menerima potongan dengan huruf asli.
fn camel_tokens(s: &str, mut f: impl FnMut(&str)) {
    let mut start: Option<usize> = None;
    let mut prev = ' ';
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if !c.is_alphanumeric() {
            if let Some(st) = start.take() {
                f(&s[st..i]);
            }
            continue;
        }
        match start {
            None => start = Some(i),
            Some(st) => {
                let next_lower = it.peek().is_some_and(|&(_, n)| n.is_lowercase());
                if c.is_uppercase() && (prev.is_lowercase() || prev.is_numeric() || (prev.is_uppercase() && next_lower)) {
                    f(&s[st..i]);
                    start = Some(i);
                }
            }
        }
        prev = c;
    }
    if let Some(st) = start {
        f(&s[st..]);
    }
}

/// Token nama (camelCase dan pemisah dipecah, huruf kecil), seperti yang dipakai (b).
pub fn tokenize(s: &str) -> Vec<String> {
    let mut cased = String::new();
    fold_into(s, &mut cased, false);
    let mut v = Vec::new();
    camel_tokens(&cased, |t| v.push(t.chars().flat_map(char::to_lowercase).collect()));
    v
}

/// Kata kunci yang sudah dinormalisasi sekali.
struct Kw {
    norm: String,
    /// Hanya karakter alfanumerik.
    stripped: String,
    /// Jumlah karakter `norm` (kata kunci kurang dari 3 karakter tidak di-fuzzy).
    nchars: usize,
    nstripped: usize,
    /// Mengandung titik: dicocokkan juga terhadap nama lengkap beserta ekstensinya.
    titik: bool,
}

impl Kw {
    fn new(kw: &str) -> Option<Kw> {
        let norm = normalize(kw.trim());
        if norm.is_empty() {
            return None;
        }
        let stripped: String = norm.chars().filter(|c| c.is_alphanumeric()).collect();
        Some(Kw { nchars: norm.chars().count(), nstripped: stripped.chars().count(), titik: norm.contains('.'), norm, stripped })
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
    cased: String,
    strip: String,
    join: String,
    tok: String,
    prev: String,
}

fn score(name: &str, is_dir: bool, kw: &Kw, fuzzy: bool, b: &mut Buf) -> Option<(MatchGroup, f32)> {
    let stem = dasar(name, is_dir);
    fold_into(stem, &mut b.norm, true);
    if b.norm.contains(kw.norm.as_str()) {
        return Some((MatchGroup::Nama, 1.0));
    }
    // Kata kunci bertitik (mis. "notulen.docx", ".pdf"): cocokkan juga dengan nama lengkap.
    if kw.titik && stem.len() != name.len() {
        fold_into(name, &mut b.strip, true);
        if b.strip.contains(kw.norm.as_str()) {
            return Some((MatchGroup::Nama, 1.0));
        }
    }
    if !fuzzy || !kw.fuzzy_ok() {
        return None;
    }
    // (a) pemisah dibuang.
    b.strip.clear();
    b.strip.extend(b.norm.chars().filter(|c| c.is_alphanumeric()));
    let skor_a = if b.strip.contains(kw.stripped.as_str()) { SKOR_PEMISAH_DIBUANG } else { 0.0 };
    // (b) Jaro-Winkler atas token (camelCase dipecah) dan gabungan dua token bersebelahan.
    fold_into(stem, &mut b.cased, false);
    let Buf { cased, join, tok, prev, .. } = b;
    let toleransi = 2.max(kw.nstripped / 3);
    let dekat = |n: usize| n.abs_diff(kw.nstripped) <= toleransi;
    // Gabungan token yang persis sama dengan kata kunci = kecocokan (a): 0,95, bukan 1,0.
    let nilai = |j: f64| if j >= 1.0 { f64::from(SKOR_PEMISAH_DIBUANG) } else { j };
    let mut terbaik = 0.0f64;
    let mut prev_len = 0usize;
    let mut ada_prev = false;
    camel_tokens(cased, |t| {
        tok.clear();
        tok.extend(t.chars().flat_map(char::to_lowercase));
        let len = if tok.is_ascii() { tok.len() } else { tok.chars().count() };
        if dekat(len) {
            terbaik = terbaik.max(nilai(strsim::jaro_winkler(tok, &kw.stripped)));
        }
        if ada_prev && dekat(prev_len + len) {
            join.clear();
            join.push_str(prev);
            join.push_str(tok);
            terbaik = terbaik.max(nilai(strsim::jaro_winkler(join, &kw.stripped)));
        }
        std::mem::swap(prev, tok);
        prev_len = len;
        ada_prev = true;
    });
    let skor_b = if terbaik >= AMBANG_MIRIP { terbaik as f32 } else { 0.0 };
    let skor = skor_a.max(skor_b);
    if skor == 0.0 {
        return None;
    }
    Some((MatchGroup::Mirip, skor.min(SKOR_MIRIP_MAKS)))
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
            && !drives.iter().any(|d| mulai_dengan(&t.root_path, d))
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

/// `path` diawali `awal`, per komponen dan tanpa membedakan huruf besar-kecil (drive `d:\\` = `D:\\`).
pub(crate) fn mulai_dengan(path: &Path, awal: &Path) -> bool {
    let mut p = path.components();
    awal.components().all(|a| {
        p.next().is_some_and(|c| c.as_os_str().to_string_lossy().to_lowercase() == a.as_os_str().to_string_lossy().to_lowercase())
    })
}
