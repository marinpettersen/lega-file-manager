//! lega-core: logika murni Lega (pindai, pohon, duplikat, cari, arsip, pindah, hapus,
//! riwayat, pratinjau). Tanpa Tauri. Modul ditambahkan per tugas.

pub mod category;
pub mod scan;
pub mod tree;

pub use category::{Category, FileKind, category_of, file_kind_of};
pub use scan::{ScanError, ScanProgress, scan};
pub use tree::{Node, NodeId, Tree, Unreadable, WAKTU_TIDAK_DIKETAHUI};

/// Versi crate, dipakai shell untuk memastikan lega-core terhubung.
pub fn versi() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
