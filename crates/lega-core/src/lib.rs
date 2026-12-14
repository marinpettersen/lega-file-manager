//! lega-core: logika murni Lega (pindai, pohon, duplikat, cari, arsip, pindah, hapus,
//! riwayat, pratinjau). Tanpa Tauri. Modul ditambahkan per tugas.

/// Versi crate, dipakai shell untuk memastikan lega-core terhubung.
pub fn versi() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
