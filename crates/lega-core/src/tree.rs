//! Pohon hasil pindaian dalam bentuk arena (R-2, R-3, R-4, R-9).
//!
//! Node disimpan rapat di satu `Vec`: nama `Box<str>`, tanpa `PathBuf` per node
//! (P-3). Path lengkap disusun ulang dari rantai induk lewat [`Tree::path_of`].
//! Anak setiap node disimpan bersebelahan sehingga [`Tree::children`] bisa
//! mengembalikan irisan tanpa alokasi.

use std::path::PathBuf;

use serde::Serialize;

use crate::category::Category;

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
        Tree { nodes, root, root_path, unreadable, kids, kid_range }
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
}
