//! Pohon hasil pindaian dalam bentuk arena (R-2, R-3, R-4, R-9).
//!
//! Node disimpan rapat di satu `Vec`: nama `Box<str>`, tanpa `PathBuf` per node
//! (P-3). Path lengkap disusun ulang dari rantai induk lewat [`Tree::path_of`].
//! Anak setiap node disimpan bersebelahan sehingga [`Tree::children`] bisa
//! mengembalikan irisan tanpa alokasi.

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::category::{Category, FileKind, file_kind_of};
use crate::protect::{ProtectCtx, is_protected};

/// Penanda waktu yang tidak diketahui pada [`Node::mtime`] dan [`Node::created`].
/// UI wajib menampilkannya sebagai "Tidak tersedia", bukan tanggal (R-U5).
pub const WAKTU_TIDAK_DIKETAHUI: i64 = i64::MIN;

/// Indeks node di [`Tree::nodes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct NodeId(pub u32);

impl NodeId {
    pub fn idx(self) -> usize {
        self.0 as usize
    }
}

/// Satu file, folder, atau tautan hasil pindaian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    /// Nama entri. Untuk akar: path akar seperti yang ditampilkan.
    pub name: Box<str>,
    pub parent: Option<NodeId>,
    pub is_dir: bool,
    /// Ukuran logis dalam byte (R-3). Folder: jumlah ukuran anaknya.
    /// Tautan (symlink/junction/mount point): 0 (R-2). Hardlink kedua dan
    /// seterusnya ke file yang sama (file >= 1 MiB): 0, karena sudah dihitung
    /// pada tautan pertama. Placeholder cloud hanya-online: 0 (tidak memakai
    /// ruang lokal, lihat `scan::ukuran_lokal`).
    pub size: u64,
    /// Jumlah file di bawahnya (file: 1, tautan: 0).
    pub files: u64,
    /// Waktu diubah, detik Unix. [`WAKTU_TIDAK_DIKETAHUI`] (`i64::MIN`) bila tidak diketahui.
    pub mtime: i64,
    /// Waktu dibuat, detik Unix. [`WAKTU_TIDAK_DIKETAHUI`] (`i64::MIN`) bila tidak diketahui.
    pub created: i64,
    /// File: kategori ekstensi. Folder: kategori dominan menurut byte (R-9).
    pub category: Category,
    /// Symlink, junction, mount point, atau reparse point name surrogate lain.
    /// Tidak pernah ditelusuri (R-2). Reparse point non-surrogate (placeholder
    /// cloud, dedup) bukan tautan.
    pub link: bool,
    /// Folder yang isinya tidak (seluruhnya) bisa dibaca (R-4). Ukurannya hanya
    /// mencakup bagian yang terbaca, jadi jangan ditampilkan sebagai 0 B.
    pub unreadable: bool,
}

/// Path yang tidak bisa dibaca beserta alasannya (R-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unreadable {
    pub path: PathBuf,
    /// Alasan dalam Bahasa Indonesia, mis. "Akses ditolak" atau "Sedang dipakai".
    pub reason: String,
}

/// Pohon hasil satu pindaian.
#[derive(Debug, Clone)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub root: NodeId,
    /// Path akar dalam bentuk biasa (tanpa awalan `\\?\`).
    pub root_path: PathBuf,
    pub unreadable: Vec<Unreadable>,
    /// Semua anak, dikelompokkan per induk.
    kids: Vec<NodeId>,
    /// (awal, panjang) di `kids` untuk setiap node.
    kid_range: Vec<(u32, u32)>,
    /// Node yang sudah dihapus dari tampilan lewat [`Tree::apply_removed`].
    removed: Vec<bool>,
    /// Node yang dirinya atau isinya tidak seluruhnya terbaca (R-4).
    tak_lengkap: Vec<bool>,
}

/// Kolom pengurutan tabel Peta Disk (R-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    Size,
    Name,
    Files,
    Mtime,
}

/// Satu baris anak untuk treemap dan tabel (R-7, R-10).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChildView {
    /// `None` untuk petak "Lainnya" hasil gabungan.
    pub id: Option<NodeId>,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub files: u64,
    /// [`WAKTU_TIDAK_DIKETAHUI`] bila tidak diketahui. "Lainnya": waktu terbaru yang diketahui.
    pub mtime: i64,
    pub category: Category,
    /// Ukuran dibagi total folder (0 bila total 0).
    pub share: f32,
    /// Jumlah anak yang digabung; 0 untuk baris biasa.
    pub other_count: u32,
    /// Ukurannya belum tentu utuh karena ada bagian yang tidak terbaca (R-4). "Lainnya": salah satu anaknya begitu.
    pub tak_lengkap: bool,
}

/// Satu baris File Besar (R-11).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BigFile {
    pub id: NodeId,
    /// Indeks pohon asal di daftar yang diberikan ke [`top_files`] (penambahan di luar plan,
    /// perlu karena hasilnya menggabung banyak pohon).
    pub tree_idx: usize,
    pub path: PathBuf,
    pub size: u64,
    pub kind: FileKind,
    pub mtime: i64,
    /// Area terlindungi (R-12): UI tidak boleh menawarkan hapus/pindah.
    pub protected: bool,
}

/// Anak di bawah 0,5% total folder digabung jadi "Lainnya" (R-7).
const AMBANG_PERMIL: u128 = 5;

struct Entri {
    size: u64,
    path: PathBuf,
    tree_idx: usize,
    id: NodeId,
}

// Urutan menaik = paling buruk dulu: ukuran kecil, lalu path besar. Min-heap `BinaryHeap<Reverse<_>>`
// akan membuang yang paling buruk.
impl Ord for Entri {
    fn cmp(&self, o: &Self) -> Ordering {
        self.size
            .cmp(&o.size)
            .then_with(|| o.path.cmp(&self.path))
            .then_with(|| o.tree_idx.cmp(&self.tree_idx))
            .then_with(|| o.id.cmp(&self.id))
    }
}
impl PartialOrd for Entri {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl PartialEq for Entri {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Entri {}

/// Maksimal `n` file terbesar dari semua pohon (R-11), menurun menurut ukuran, seri menurut path.
/// File yang sudah dihapus, tautan, dan folder dilewati. `protected` hanya dihitung untuk hasil akhir.
pub fn top_files(trees: &[&Tree], n: usize, min_size: u64, kind: Option<FileKind>, protect: &ProtectCtx) -> Vec<BigFile> {
    if n == 0 {
        return Vec::new();
    }
    let mut heap: BinaryHeap<Reverse<Entri>> = BinaryHeap::with_capacity(n + 1);
    for (ti, t) in trees.iter().enumerate() {
        for (i, node) in t.nodes.iter().enumerate() {
            if node.is_dir || node.link || t.removed[i] || node.size < min_size {
                continue;
            }
            if kind.is_some_and(|k| file_kind_of(&node.name) != k) {
                continue;
            }
            // Path baru disusun bila file ini bisa masuk (ukuran >= terkecil di heap penuh).
            if heap.len() >= n && heap.peek().is_some_and(|m| node.size < m.0.size) {
                continue;
            }
            let id = NodeId(i as u32);
            heap.push(Reverse(Entri { size: node.size, path: t.path_of(id), tree_idx: ti, id }));
            if heap.len() > n {
                heap.pop();
            }
        }
    }
    let mut v: Vec<Entri> = heap.into_iter().map(|r| r.0).collect();
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter()
        .map(|e| {
            let node = trees[e.tree_idx].node(e.id);
            BigFile {
                id: e.id,
                tree_idx: e.tree_idx,
                size: e.size,
                kind: file_kind_of(&node.name),
                mtime: node.mtime,
                protected: is_protected(&e.path, protect),
                path: e.path,
            }
        })
        .collect()
}

impl Tree {
    /// Bangun pohon dari node yang sudah lengkap. Akar adalah node tanpa induk
    /// pertama. Urutan anak mengikuti urutan di `nodes`. Ukuran tidak dihitung
    /// ulang.
    ///
    /// Panik bila tidak ada akar atau sebuah `parent` menunjuk ke luar `nodes`.
    pub fn from_nodes(root_path: PathBuf, nodes: Vec<Node>, unreadable: Vec<Unreadable>) -> Tree {
        let root = nodes
            .iter()
            .position(|n| n.parent.is_none())
            .map(|i| NodeId(i as u32))
            .expect("pohon tanpa akar");
        let n = nodes.len();
        // Counting sort menurut induk: stabil, O(n), tanpa alokasi per node.
        let mut count = vec![0u32; n];
        for node in &nodes {
            if let Some(p) = node.parent {
                count[p.idx()] += 1;
            }
        }
        let mut kid_range = Vec::with_capacity(n);
        let mut start = 0u32;
        for &c in &count {
            kid_range.push((start, c));
            start += c;
        }
        let mut fill: Vec<u32> = kid_range.iter().map(|r| r.0).collect();
        let mut kids = vec![NodeId(0); start as usize];
        for (i, node) in nodes.iter().enumerate() {
            if let Some(p) = node.parent {
                let slot = &mut fill[p.idx()];
                kids[*slot as usize] = NodeId(i as u32);
                *slot += 1;
            }
        }
        let removed = vec![false; n];
        let mut tak_lengkap = vec![false; n];
        for i in 0..n {
            if !nodes[i].unreadable {
                continue;
            }
            let mut cur = Some(NodeId(i as u32));
            // Berhenti di leluhur yang sudah ditandai: seluruhnya O(n).
            while let Some(c) = cur.filter(|c| !tak_lengkap[c.idx()]) {
                tak_lengkap[c.idx()] = true;
                cur = nodes[c.idx()].parent;
            }
        }
        Tree { nodes, root, root_path, unreadable, kids, kid_range, removed, tak_lengkap }
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.idx()]
    }

    /// Anak langsung dari `id`, dalam urutan pemindaian.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        let (s, l) = self.kid_range[id.idx()];
        &self.kids[s as usize..(s + l) as usize]
    }

    /// Path lengkap node, disusun dari `root_path` dan nama-nama leluhurnya.
    pub fn path_of(&self, id: NodeId) -> PathBuf {
        let mut chain = Vec::new();
        let mut cur = id;
        while cur != self.root {
            chain.push(cur);
            cur = match self.nodes[cur.idx()].parent {
                Some(p) => p,
                None => break,
            };
        }
        let mut path = self.root_path.clone();
        for id in chain.iter().rev() {
            path.push(&*self.nodes[id.idx()].name);
        }
        path
    }

    /// Apakah node sudah dihapus dari tampilan ([`Tree::apply_removed`]).
    pub fn is_removed(&self, id: NodeId) -> bool {
        self.removed[id.idx()]
    }

    /// Apakah ukuran `id` belum tentu utuh karena dirinya atau isinya tidak seluruhnya terbaca (R-4).
    pub fn tak_lengkap(&self, id: NodeId) -> bool {
        self.tak_lengkap[id.idx()]
    }

    /// Semua anak yang masih ada, terurut (R-10): tabel memuat setiap anak, juga yang di treemap digabung. Seri diurut
    /// menurut nama (tanpa membedakan huruf besar/kecil), lalu urutan pindai.
    pub fn anak_terurut(&self, id: NodeId, sort: SortKey, desc: bool) -> Vec<NodeId> {
        let anak = self.children(id).iter().copied().filter(|c| !self.removed[c.idx()]).collect();
        self.urutkan(anak, sort, desc)
    }

    fn urutkan(&self, anak: Vec<NodeId>, sort: SortKey, desc: bool) -> Vec<NodeId> {
        // Nama huruf kecil disiapkan sekali: folder bisa berisi ratusan ribu item.
        let mut v: Vec<(String, NodeId)> = anak.into_iter().map(|c| (self.node(c).name.to_lowercase(), c)).collect();
        v.sort_by(|a, b| {
            let (x, y) = (self.node(a.1), self.node(b.1));
            let utama = match sort {
                SortKey::Size => x.size.cmp(&y.size),
                SortKey::Name => a.0.cmp(&b.0),
                SortKey::Files => x.files.cmp(&y.files),
                SortKey::Mtime => x.mtime.cmp(&y.mtime),
            };
            (if desc { utama.reverse() } else { utama }).then_with(|| a.0.cmp(&b.0))
        });
        v.into_iter().map(|x| x.1).collect()
    }

    /// Petak treemap (R-7): anak di bawah 0,5% dari total folder digabung jadi satu "Lainnya" yang selalu terakhir,
    /// apa pun urutannya (bila hanya satu anak, barisnya memakai nama dan id anak itu dengan `other_count` 1).
    pub fn view_children(&self, id: NodeId, sort: SortKey, desc: bool) -> Vec<ChildView> {
        let total = self.node(id).size;
        let share = |s: u64| if total == 0 { 0.0 } else { (s as f64 / total as f64) as f32 };
        let mut tampil: Vec<NodeId> = Vec::new();
        let mut kecil_terakhir = None;
        let (mut m_size, mut m_files, mut m_count, mut m_mtime, mut m_tak_lengkap) = (0u64, 0u64, 0u32, WAKTU_TIDAK_DIKETAHUI, false);
        for &c in self.children(id) {
            if self.removed[c.idx()] {
                continue;
            }
            let n = self.node(c);
            if total > 0 && (n.size as u128) * 1000 < (total as u128) * AMBANG_PERMIL {
                m_size += n.size;
                m_files += n.files;
                m_count += 1;
                m_tak_lengkap |= self.tak_lengkap(c);
                kecil_terakhir = Some(c);
                m_mtime = m_mtime.max(n.mtime);
            } else {
                tampil.push(c);
            }
        }
        let tampil = self.urutkan(tampil, sort, desc);
        let baris = |c: NodeId, other_count: u32| {
            let n = self.node(c);
            ChildView {
                id: Some(c),
                name: n.name.to_string(),
                is_dir: n.is_dir,
                size: n.size,
                files: n.files,
                mtime: n.mtime,
                category: n.category,
                share: share(n.size),
                other_count,
                tak_lengkap: self.tak_lengkap(c),
            }
        };
        let mut out: Vec<ChildView> = tampil.into_iter().map(|c| baris(c, 0)).collect();
        // "Lainnya" yang hanya berisi satu anak tampil sebagai anak itu (tetap terakhir, `other_count` 1).
        if let (1, Some(c)) = (m_count, kecil_terakhir) {
            out.push(baris(c, 1));
        } else if m_count > 0 {
            out.push(ChildView {
                id: None,
                name: "Lainnya".to_string(),
                is_dir: false,
                size: m_size,
                files: m_files,
                mtime: m_mtime,
                category: Category::Lainnya,
                share: share(m_size),
                other_count: m_count,
                tak_lengkap: m_tak_lengkap,
            });
        }
        out
    }

    /// Tandai node (dan seluruh isinya) sebagai terhapus dan kurangi `size` dan `files` seluruh
    /// leluhurnya. Id ganda, node yang sudah terhapus, dan akar diabaikan.
    pub fn apply_removed(&mut self, ids: &[NodeId]) {
        for &id in ids {
            if self.removed[id.idx()] {
                continue;
            }
            let Some(mut p) = self.nodes[id.idx()].parent else { continue };
            let (size, files) = (self.nodes[id.idx()].size, self.nodes[id.idx()].files);
            loop {
                let n = &mut self.nodes[p.idx()];
                n.size = n.size.saturating_sub(size);
                n.files = n.files.saturating_sub(files);
                match n.parent {
                    Some(pp) => p = pp,
                    None => break,
                }
            }
            let mut tumpukan = vec![id];
            while let Some(x) = tumpukan.pop() {
                self.removed[x.idx()] = true;
                tumpukan.extend_from_slice(self.children(x));
            }
        }
    }
}
