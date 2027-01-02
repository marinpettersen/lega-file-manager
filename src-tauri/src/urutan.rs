//! Cache urutan anak untuk tabel Peta Disk (R-U7): folder berisi ratusan ribu item diurutkan sekali, bukan tiap halaman.
//!
//! Kuncinya pohon itu sendiri (penunjuk lemah), folder, dan kolom. Pohon yang diganti, atau diubah lewat
//! `Arc::make_mut` (yang memindahkannya bila masih ada penunjuk lemah), tidak pernah cocok lagi dengan entri lama.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use lega_core::tree::{ChildView, SortKey};
use lega_core::{NodeId, Tree};

const MAKS_ENTRI: usize = 4;

/// Semua anak sebuah folder menurut satu kolom, beserta petak treemap dan posisi tiap petak di urutan itu.
pub(crate) struct Urutan {
    pub anak: Vec<NodeId>,
    pub peta: Vec<(ChildView, Option<usize>)>,
}

type Kunci = (NodeId, SortKey, bool);
type Entri = (Weak<Tree>, Kunci, Arc<Urutan>);

#[derive(Default)]
pub struct CacheUrutan {
    isi: Mutex<VecDeque<Entri>>,
    dihitung: AtomicUsize,
}

impl CacheUrutan {
    pub(crate) fn ambil(&self, tree: &Arc<Tree>, id: NodeId, sort: SortKey, desc: bool) -> Arc<Urutan> {
        let kunci = (id, sort, desc);
        let lemah = Arc::downgrade(tree);
        let cocok = |e: &Entri| e.1 == kunci && e.0.ptr_eq(&lemah);
        {
            let mut isi = self.isi.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(i) = isi.iter().position(cocok) {
                let e = isi.remove(i).expect("indeks baru dicari");
                let u = e.2.clone();
                isi.push_front(e);
                return u;
            }
        }
        // Dihitung di luar kunci: mengurutkan ratusan ribu nama tidak boleh menahan permintaan lain.
        let anak = tree.anak_terurut(id, sort, desc);
        let petak = tree.view_children(id, SortKey::Size, true);
        let mut posisi: HashMap<NodeId, usize> = petak.iter().filter_map(|v| v.id).map(|c| (c, 0)).collect();
        for (i, c) in anak.iter().enumerate() {
            if let Some(p) = posisi.get_mut(c) {
                *p = i;
            }
        }
        let peta = petak.into_iter().filter(|v| v.size > 0).map(|v| { let p = v.id.map(|c| posisi[&c]); (v, p) }).collect();
        let u = Arc::new(Urutan { anak, peta });
        self.dihitung.fetch_add(1, Ordering::Relaxed);
        let mut isi = self.isi.lock().unwrap_or_else(|e| e.into_inner());
        isi.retain(|e| e.0.strong_count() > 0 && !cocok(e));
        isi.push_front((lemah.clone(), kunci, u.clone()));
        isi.truncate(MAKS_ENTRI);
        u
    }

    /// Dipanggil saat sebuah pohon diganti: entrinya tidak akan cocok lagi, jadi memorinya dilepas sekarang.
    pub(crate) fn buang_mati(&self) {
        self.isi.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| e.0.strong_count() > 0);
    }

    #[cfg(test)]
    pub(crate) fn jumlah(&self) -> usize {
        self.isi.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    #[cfg(test)]
    pub(crate) fn dihitung(&self) -> usize {
        self.dihitung.load(Ordering::Relaxed)
    }
}
