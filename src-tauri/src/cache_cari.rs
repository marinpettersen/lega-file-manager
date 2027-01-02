//! Cache hasil pencarian nama (R-19, R-U7): satu pencarian per kata kunci, opsi, dan isi pohon; halaman berikutnya
//! dilayani dari hasil itu. Kuncinya pohon itu sendiri (penunjuk lemah), seperti [`crate::urutan`], jadi pohon yang
//! diganti atau diubah tidak pernah cocok lagi. Pencarian untuk kunci lain membatalkan yang masih berjalan.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use lega_core::Tree;
use lega_core::search::{HasilCari, KindFilter, SearchOpts, cari};

const MAKS_ENTRI: usize = 2;

pub(crate) struct Kunci {
    pohon: Vec<Weak<Tree>>,
    kw: String,
    fuzzy: bool,
    kind: KindFilter,
    drives: Option<Vec<PathBuf>>,
}

impl Kunci {
    pub(crate) fn baru(pohon: &[(String, Arc<Tree>)], kw: &str, o: &SearchOpts) -> Kunci {
        Kunci {
            pohon: pohon.iter().map(|(_, t)| Arc::downgrade(t)).collect(),
            kw: kw.to_string(),
            fuzzy: o.fuzzy,
            kind: o.kind,
            drives: o.drives.clone(),
        }
    }

    fn sama(&self, l: &Kunci) -> bool {
        self.kw == l.kw
            && self.fuzzy == l.fuzzy
            && self.kind == l.kind
            && self.drives == l.drives
            && self.pohon.len() == l.pohon.len()
            && self.pohon.iter().zip(&l.pohon).all(|(a, b)| a.ptr_eq(b))
    }
}

#[derive(Default)]
struct Isi {
    entri: VecDeque<(Kunci, u64, Arc<HasilCari>)>,
    /// Pencarian terbaru yang sedang dihitung, dan bendera batalnya.
    berjalan: Option<(Kunci, Arc<AtomicBool>)>,
}

#[derive(Default)]
pub struct CacheCari {
    isi: Mutex<Isi>,
    dihitung: AtomicU64,
}

impl CacheCari {
    fn kunci_isi(&self) -> MutexGuard<'_, Isi> {
        self.isi.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Bendera batal untuk pencarian `k`; pencarian lain yang masih berjalan dibatalkan.
    fn mulai(&self, k: Kunci) -> Arc<AtomicBool> {
        let mut g = self.kunci_isi();
        if let Some((lama, bendera)) = &g.berjalan {
            if lama.sama(&k) {
                return bendera.clone();
            }
            bendera.store(true, Ordering::SeqCst);
        }
        let bendera = Arc::new(AtomicBool::new(false));
        g.berjalan = Some((k, bendera.clone()));
        bendera
    }

    /// Hasil (beserta nomornya) untuk kunci ini, dari cache atau dihitung. `None` bila digantikan pencarian lain.
    pub(crate) fn ambil(&self, pohon: &[(String, Arc<Tree>)], kw: &str, o: &SearchOpts) -> Option<(u64, Arc<HasilCari>)> {
        let kunci = || Kunci::baru(pohon, kw, o);
        {
            let k = kunci();
            let mut g = self.kunci_isi();
            if let Some(i) = g.entri.iter().position(|e| e.0.sama(&k)) {
                let e = g.entri.remove(i).expect("indeks baru dicari");
                let hasil = (e.1, e.2.clone());
                g.entri.push_front(e);
                return Some(hasil);
            }
        }
        let batal = self.mulai(kunci());
        // Dihitung di luar kunci: pencarian di jutaan node tidak boleh menahan permintaan lain.
        let refs: Vec<&Tree> = pohon.iter().map(|(_, t)| &**t).collect();
        let hasil = Arc::new(cari(&refs, kw, o, &batal)?);
        let nomor = self.dihitung.fetch_add(1, Ordering::Relaxed) + 1;
        let mut g = self.kunci_isi();
        if g.berjalan.as_ref().is_some_and(|b| Arc::ptr_eq(&b.1, &batal)) {
            g.berjalan = None;
        }
        g.entri.retain(|e| e.0.pohon.iter().all(|t| t.strong_count() > 0));
        g.entri.push_front((kunci(), nomor, hasil.clone()));
        g.entri.truncate(MAKS_ENTRI);
        Some((nomor, hasil))
    }

    /// Dipanggil saat sebuah pohon diganti atau diubah: hasil lama tidak akan cocok lagi, jadi memorinya dilepas.
    pub(crate) fn buang_mati(&self) {
        self.kunci_isi().entri.retain(|e| e.0.pohon.iter().all(|t| t.strong_count() > 0));
    }

    #[cfg(test)]
    pub(crate) fn jumlah(&self) -> usize {
        self.kunci_isi().entri.len()
    }

    #[cfg(test)]
    pub(crate) fn dihitung(&self) -> u64 {
        self.dihitung.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn r19_pencarian_baru_membatalkan_yang_masih_berjalan() {
        let o = SearchOpts { fuzzy: false, archives: false, drives: None, kind: KindFilter::Semua };
        let c = CacheCari::default();
        let a = c.mulai(Kunci::baru(&[], "a", &o));
        assert!(!c.mulai(Kunci::baru(&[], "a", &o)).load(Ordering::SeqCst) && !a.load(Ordering::SeqCst), "kunci sama tidak membatalkan");
        let b = c.mulai(Kunci::baru(&[], "ab", &o));
        assert!(a.load(Ordering::SeqCst) && !b.load(Ordering::SeqCst));
    }
}
