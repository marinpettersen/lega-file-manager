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

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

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

/// Folder berisi file milik program atau proyek (R-22), selain yang namanya diawali titik.
const FOLDER_PROGRAM: [&str; 11] = [
    "node_modules",
    "bower_components",
    "site-packages",
    "dist-packages",
    "__pycache__",
    "venv",
    "AppData",
    "ProgramData",
    "Program Files",
    "Program Files (x86)",
    "$Recycle.Bin",
];

fn folder_program(name: &str) -> bool {
    name.starts_with('.') || FOLDER_PROGRAM.iter().any(|f| f.eq_ignore_ascii_case(name))
}

/// Posisi `c` adalah awal kata (R-22). Huruf tanpa besar-kecil (mis. kanji) selalu dianggap awal kata.
fn awal_kata(prev: Option<char>, c: char, next: Option<char>) -> bool {
    let Some(p) = prev else { return true };
    if !p.is_alphanumeric() || !c.is_alphanumeric() {
        return true;
    }
    if p.is_numeric() || c.is_numeric() {
        return p.is_numeric() != c.is_numeric();
    }
    if !p.is_lowercase() && !p.is_uppercase() {
        return true;
    }
    c.is_uppercase() && (p.is_lowercase() || next.is_some_and(char::is_lowercase))
}

/// Kata kunci muncul di awal kata pada `teks`. `buf` = buffer kerja.
fn cocok_di_awal_kata(teks: &str, kw: &Kw, buf: &mut String) -> bool {
    fold_into(teks, buf, false);
    let mut prev = None;
    for (i, c) in buf.char_indices() {
        let sisa = &buf[i..];
        if awal_kata(prev, c, sisa.chars().nth(1)) {
            let mut huruf = sisa.chars().flat_map(char::to_lowercase);
            if kw.norm.chars().all(|k| huruf.next() == Some(k)) {
                return true;
            }
        }
        prev = Some(c);
    }
    false
}

/// Status awal Relevan (R-22) untuk hasil kelompok `Nama`: kata kunci di awal kata, dan item bukan folder program atau
/// isinya. Akar pindaian tidak dinilai karena dipilih sendiri oleh pengguna.
fn relevan_awal(t: &Tree, id: NodeId, kw: &Kw, buf: &mut String) -> bool {
    let n = t.node(id);
    if !cocok_di_awal_kata(dasar(&n.name, n.is_dir), kw, buf) && !(kw.titik && cocok_di_awal_kata(&n.name, kw, buf)) {
        return false;
    }
    let mut kini = n;
    while let Some(p) = kini.parent {
        if kini.is_dir && folder_program(&kini.name) {
            return false;
        }
        kini = t.node(p);
    }
    true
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
    /// Himpunan huruf `stripped`, satu bit per `huruf % 64`: dipakai membuang calon yang mustahil mencapai ambang.
    huruf: u64,
    /// Matikan hanya di test, untuk membuktikan saringan huruf tidak mengubah hasil.
    saring: bool,
}

impl Kw {
    fn new(kw: &str) -> Option<Kw> {
        let norm = normalize(kw.trim());
        if norm.is_empty() {
            return None;
        }
        let stripped: String = norm.chars().filter(|c| c.is_alphanumeric()).collect();
        let huruf = stripped.chars().fold(0, |m, c| m | bit(c));
        Some(Kw { nchars: norm.chars().count(), nstripped: stripped.chars().count(), titik: norm.contains('.'), huruf, saring: true, norm, stripped })
    }

    /// Batas atas jumlah huruf `s` yang bisa cocok dengan kata kunci (tabrakan bit hanya membuatnya lebih besar).
    fn sehuruf(&self, s: &str) -> usize {
        s.chars().filter(|&c| self.huruf & bit(c) != 0).count()
    }

    /// Jaro-Winkler menaikkan Jaro paling banyak 0,4 x (1 - Jaro), jadi ambang 0,85 menuntut Jaro >= 0,75. Dengan `m`
    /// huruf cocok, Jaro <= (m/a + m/k + 1) / 3, jadi harus `m (1/a + 1/k) >= 1,25`.
    fn mungkin(&self, m: usize, a: usize) -> bool {
        !self.saring || m as f64 * (1.0 / a as f64 + 1.0 / self.nstripped as f64) >= 1.25 - 1e-9
    }

    fn fuzzy_ok(&self) -> bool {
        self.nchars >= PANJANG_MIN_FUZZY && self.nstripped >= PANJANG_MIN_FUZZY
    }
}

fn bit(c: char) -> u64 {
    1 << (c as u32 % 64)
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
    // Token mana pun paling pendek `nstripped - toleransi` huruf: bila seluruh nama tidak punya cukup huruf kata kunci
    // untuk token sependek itu, tidak ada token yang bisa lolos. Hanya untuk nama ASCII (huruf tokennya sama dengan `norm`).
    if stem.is_ascii() && !kw.mungkin(kw.sehuruf(&b.strip), kw.nstripped.saturating_sub(toleransi).max(1)) {
        return (skor_a > 0.0).then_some((MatchGroup::Mirip, skor_a));
    }
    // Gabungan token yang persis sama dengan kata kunci = kecocokan (a): 0,95, bukan 1,0.
    let nilai = |j: f64| if j >= 1.0 { f64::from(SKOR_PEMISAH_DIBUANG) } else { j };
    let mut terbaik = 0.0f64;
    let mut prev_len = 0usize;
    let mut ada_prev = false;
    camel_tokens(cased, |t| {
        tok.clear();
        tok.extend(t.chars().flat_map(char::to_lowercase));
        let len = if tok.is_ascii() { tok.len() } else { tok.chars().count() };
        if dekat(len) && kw.mungkin(kw.sehuruf(tok), len) {
            terbaik = terbaik.max(nilai(strsim::jaro_winkler(tok, &kw.stripped)));
        }
        if ada_prev && dekat(prev_len + len) {
            join.clear();
            join.push_str(prev);
            join.push_str(tok);
            if kw.mungkin(kw.sehuruf(join), prev_len + len) {
                terbaik = terbaik.max(nilai(strsim::jaro_winkler(join, &kw.stripped)));
            }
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

/// Satu calon hasil tanpa path dan tanpa salinan data: cukup untuk mengurutkan dan menyusun halaman nanti.
#[derive(Debug, Clone, Copy)]
struct Calon {
    tree: u32,
    id: NodeId,
    /// Jumlah leluhur.
    dalam: u32,
    group: MatchGroup,
    score: f32,
    relevan: bool,
}

/// Hasil pencarian yang sudah terurut. Path baru disusun saat sebuah halaman diminta.
#[derive(Debug, Default)]
pub struct HasilCari {
    urut: Vec<Calon>,
    /// Jumlah hasil kelompok `Nama` dan `Mirip`.
    pub per_kelompok: [usize; 2],
}

impl HasilCari {
    pub fn len(&self) -> usize {
        self.urut.len()
    }

    pub fn is_empty(&self) -> bool {
        self.urut.is_empty()
    }

    /// `trees` harus irisan pohon yang sama dengan yang diberikan ke [`cari`].
    pub fn halaman(&self, trees: &[&Tree], offset: usize, limit: usize) -> Vec<Hit> {
        self.urut
            .iter()
            .skip(offset)
            .take(limit)
            .map(|c| {
                let t = trees[c.tree as usize];
                let n = t.node(c.id);
                Hit {
                    id: c.id,
                    tree_idx: c.tree as usize,
                    path: t.path_of(c.id),
                    is_dir: n.is_dir,
                    size: n.size,
                    group: c.group,
                    score: c.score,
                    archive_hits: 0,
                    archive_note: None,
                    relevant: c.relevan,
                }
            })
            .collect()
    }
}

/// Urutan yang sama dengan membandingkan `PathBuf` kedua hasil (per komponen), tanpa menyusun path-nya.
fn banding_path(trees: &[&Tree], a: &Calon, b: &Calon) -> Ordering {
    let (t, u) = (trees[a.tree as usize], trees[b.tree as usize]);
    if a.tree != b.tree {
        let (x, y) = (&t.root_path, &u.root_path);
        // Akar yang terpisah sudah menentukan; yang bersarang (tidak terjadi pada pohon terluar) butuh path utuh.
        return if x.starts_with(y) || y.starts_with(x) { t.path_of(a.id).cmp(&u.path_of(b.id)).then(a.tree.cmp(&b.tree)) } else { x.cmp(y) };
    }
    let induk = |id: NodeId| t.node(id).parent.expect("di bawah akar");
    let (mut p, mut q) = (a.id, b.id);
    for _ in b.dalam..a.dalam {
        p = induk(p);
    }
    for _ in a.dalam..b.dalam {
        q = induk(q);
    }
    if p == q {
        return a.dalam.cmp(&b.dalam); // leluhur lebih dulu
    }
    while induk(p) != induk(q) {
        (p, q) = (induk(p), induk(q));
    }
    t.node(p).name.cmp(&t.node(q).name).then(p.cmp(&q))
}

/// Cari nama file/folder yang cocok di semua pohon (R-19, R-20). Akar, node terhapus, dan
/// tautan dilewati. Folder yang cocok tidak diperluas ke isinya. Urutan: kelompok, yang
/// dicentang di awal (R-22), skor menurun, path. `None` bila `batal` diset sebelum selesai (pencarian yang lebih baru).
pub fn cari(trees: &[&Tree], kw: &str, o: &SearchOpts, batal: &AtomicBool) -> Option<HasilCari> {
    let Some(kw) = Kw::new(kw) else { return Some(HasilCari::default()) };
    let kw = &kw;
    let mut urut: Vec<Calon> = Vec::new();
    for (ti, t) in trees.iter().enumerate() {
        if let Some(drives) = &o.drives
            && !drives.iter().any(|d| mulai_dengan(&t.root_path, d))
        {
            continue;
        }
        let ketemu: Vec<Calon> = t
            .nodes
            .par_iter()
            .enumerate()
            .map_init(Buf::default, |b, (i, n)| {
                if n.parent.is_none() || n.link || batal.load(Relaxed) {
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
                let (group, score) = score(&n.name, n.is_dir, kw, o.fuzzy, b)?;
                let mut dalam = 0;
                let mut atas = n.parent;
                while let Some(p) = atas {
                    dalam += 1;
                    atas = t.node(p).parent;
                }
                let relevan = group == MatchGroup::Nama && relevan_awal(t, id, kw, &mut b.cased);
                Some(Calon { tree: ti as u32, id, dalam, group, score, relevan })
            })
            .flatten()
            .collect();
        urut.extend(ketemu);
    }
    if batal.load(Relaxed) {
        return None;
    }
    urut.par_sort_unstable_by(|a, b| a.group.cmp(&b.group).then_with(|| b.relevan.cmp(&a.relevan)).then_with(|| b.score.total_cmp(&a.score)).then_with(|| banding_path(trees, a, b)));
    let nama = urut.partition_point(|c| c.group == MatchGroup::Nama);
    let per_kelompok = [nama, urut.len() - nama];
    (!batal.load(Relaxed)).then_some(HasilCari { urut, per_kelompok })
}

/// Seluruh hasil [`cari`] sekaligus.
pub fn search_names(trees: &[&Tree], kw: &str, o: &SearchOpts) -> Vec<Hit> {
    cari(trees, kw, o, &AtomicBool::new(false)).map(|h| h.halaman(trees, 0, usize::MAX)).unwrap_or_default()
}

/// `path` diawali `awal`, per komponen dan tanpa membedakan huruf besar-kecil (drive `d:\\` = `D:\\`).
pub(crate) fn mulai_dengan(path: &Path, awal: &Path) -> bool {
    let mut p = path.components();
    awal.components().all(|a| {
        p.next().is_some_and(|c| c.as_os_str().to_string_lossy().to_lowercase() == a.as_os_str().to_string_lossy().to_lowercase())
    })
}

#[cfg(test)]
mod uji_saring {
    use super::*;

    /// Saringan huruf hanya boleh mempercepat: skor dengan dan tanpanya sama untuk nama dan kata kunci acak.
    #[test]
    fn r20_saringan_huruf_tidak_mengubah_hasil() {
        let abjad: Vec<char> = "aelnoprtz AE_-.5\u{e9}".chars().collect();
        let mut benih = 20_261_225u64;
        let mut acak = move |n: u64| {
            benih = benih.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (benih >> 33) % n
        };
        let mut b = Buf::default();
        let mut cocok = 0;
        for i in 0..300_000 {
            let mut teks = |maks: u64| (0..1 + acak(maks)).map(|_| abjad[acak(abjad.len() as u64) as usize]).collect::<String>();
            let (nama, kata) = (teks(16), teks(8));
            let Some(mut kw) = Kw::new(&kata) else { continue };
            let dengan = score(&nama, i % 2 == 0, &kw, true, &mut b);
            kw.saring = false;
            let tanpa = score(&nama, i % 2 == 0, &kw, true, &mut b);
            assert_eq!(dengan, tanpa, "nama {nama:?}, kata {kata:?}");
            cocok += usize::from(matches!(dengan, Some((MatchGroup::Mirip, _))));
        }
        assert!(cocok > 1000, "data acak harus menghasilkan cukup banyak nama mirip: {cocok}");
    }
}
