//! Galat perintah: `{ kode, pesan }`. `kode` stabil untuk logika UI (mis. `perlu_konfirmasi`), `pesan` siap
//! tampil dalam Bahasa Indonesia.

use lega_core::ops::OpError;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub kode: String,
    pub pesan: String,
}

impl AppError {
    pub fn new(kode: &str, pesan: impl Into<String>) -> AppError {
        AppError { kode: kode.to_string(), pesan: pesan.into() }
    }

    pub fn path_tidak_valid(detail: &str) -> AppError {
        AppError::new("path_tidak_valid", format!("Path tidak valid: {detail}"))
    }

    pub fn operasi_berjalan() -> AppError {
        AppError::new("operasi_berjalan", "Operasi file lain sedang berjalan. Tunggu sampai selesai, lalu coba lagi.")
    }

    pub fn riwayat_tidak_tersedia(pesan: &str) -> AppError {
        AppError::new(
            "riwayat_tidak_tersedia",
            format!("Riwayat tidak bisa dibuka, jadi operasi file dinonaktifkan agar semuanya tetap bisa diurungkan ({pesan}). Memindai dan melihat tetap berjalan."),
        )
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kode, self.pesan)
    }
}

impl std::error::Error for AppError {}

impl From<OpError> for AppError {
    fn from(e: OpError) -> AppError {
        let kode = match &e {
            OpError::Jurnal(_) => "riwayat_tidak_bisa_ditulis",
            OpError::EntriTidakAda(_) => "entri_tidak_ada",
            OpError::TidakBisaDiurungkan(_) => "tidak_bisa_diurungkan",
            OpError::TidakBerlaku(_) => "tidak_berlaku",
            OpError::Berubah(_) => "isi_berubah",
            OpError::Os(_) => "os",
            OpError::SudahKosong(_) => "sudah_kosong",
            OpError::SebagianGagal { .. } => "sebagian_gagal",
        };
        AppError::new(kode, e.to_string())
    }
}
