//! lega-core: logika murni Lega (pindai, pohon, duplikat, cari, arsip, pindah, hapus,
//! riwayat, pratinjau). Tanpa Tauri. Modul ditambahkan per tugas.

pub mod archive;
pub mod category;
pub mod drives;
pub mod dupes;
pub mod journal;
pub mod ops;
pub mod preview;
pub mod protect;
pub mod scan;
pub mod search;
pub mod shell;
pub mod tree;

pub use dupes::{Cancelled, DupCtl, DupFile, DupGroup, DupProgress, KeepRule, find_duplicates, pick_keep, removal_targets};
pub use journal::{Journal, OpEntry, OpItem, OpKind, OpStatus};
pub use protect::{ProtectCtx, is_protected};
pub use category::{Category, FileKind, category_of, file_kind_of};
pub use scan::{ScanError, ScanProgress, scan};
pub use tree::{BigFile, ChildView, Node, NodeId, SortKey, Tree, Unreadable, WAKTU_TIDAK_DIKETAHUI, top_files};

/// `true` bila crate ini dikompilasi dengan `test-hooks`: langkah akhir ke Shell (buka, tampilkan, thumbnail)
/// hanya dicatat dan tidak melakukan apa pun. Aplikasi sungguhan harus menolak berjalan bila ini `true`.
pub const MODE_UJI: bool = cfg!(feature = "test-hooks");

/// Versi crate, dipakai shell untuk memastikan lega-core terhubung.
pub fn versi() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
