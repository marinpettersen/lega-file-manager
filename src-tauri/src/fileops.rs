//! Celah ke operasi berkas lega-core. Semua yang bisa mengubah file pengguna (Recycle Bin, karantina, pindah,
//! kosongkan, urungkan) lewat trait [`Berkas`], sehingga test memakai tiruan dan tidak pernah menyentuh
//! Recycle Bin atau drive nyata.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use lega_core::ops::movefs::{Dest, MoveOpts};
use lega_core::ops::{OpError, OpReport, Target};
use lega_core::{Journal, ProtectCtx};

/// Hasil pengosongan. `freed`: ruang kosong drive sesudah dikurangi sebelum; `None` = tidak bisa diukur
/// (UI: "Tidak tersedia", bukan 0, R-U5).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HasilKosong {
    pub freed: Option<u64>,
    /// Byte isi yang dihapus (hanya karantina).
    pub bytes: Option<u64>,
    /// Peringatan Indonesia, mis. riwayat gagal diperbarui sesudah pengosongan.
    pub peringatan: Option<String>,
}

pub trait Berkas: Send + Sync {
    /// Ke Recycle Bin (R-28). Daftar drive dibaca segar untuk gerbang kapasitas (R-28a).
    fn recycle(&self, t: Vec<Target>, ctx: &ProtectCtx, j: &Journal) -> Result<OpReport, OpError>;
    fn quarantine(&self, t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64) -> Result<OpReport, OpError>;
    fn move_items(
        &self,
        t: Vec<Target>,
        dest: &Dest,
        ctx: &ProtectCtx,
        j: &Journal,
        on_progress: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<OpReport, OpError>;
    /// Kosongkan seluruh Recycle Bin satu drive (R-31a, permanen).
    fn empty_recycle(&self, drive: &Path, j: &Journal) -> Result<HasilKosong, OpError>;
    /// Kosongkan karantina satu operasi (R-31, permanen).
    fn empty_quarantine(&self, op_id: u64, ctx: &ProtectCtx, j: &Journal) -> Result<HasilKosong, OpError>;
    fn undo(&self, op_id: u64, j: &Journal) -> Result<OpReport, OpError>;
}

/// Hasil `empty_recycle_bin` lega-core ke bentuk shell. Bin yang sudah dikosongkan tetapi ruang kosongnya tidak
/// terukur (atau riwayat gagal diperbarui) bukan kegagalan: `freed = None` ("Tidak tersedia", R-U5) dengan peringatan.
pub fn terjemahkan_kosong(r: Result<u64, OpError>) -> Result<HasilKosong, OpError> {
    match r {
        Ok(freed) => Ok(HasilKosong { freed: Some(freed), bytes: None, peringatan: None }),
        Err(OpError::Os(m)) if m.starts_with("Recycle Bin sudah dikosongkan") => Ok(HasilKosong { freed: None, bytes: None, peringatan: Some(m) }),
        Err(e) => Err(e),
    }
}

/// Implementasi sungguhan: meneruskan ke lega-core.
pub struct BerkasNyata;

impl Berkas for BerkasNyata {
    fn recycle(&self, t: Vec<Target>, ctx: &ProtectCtx, j: &Journal) -> Result<OpReport, OpError> {
        let drives = lega_core::drives::list_drives();
        lega_core::ops::delete::delete_to_recycle(t, &drives, ctx, j)
    }

    fn quarantine(&self, t: Vec<Target>, ctx: &ProtectCtx, j: &Journal, now: i64) -> Result<OpReport, OpError> {
        lega_core::ops::delete::quarantine(t, ctx, j, now)
    }

    fn move_items(
        &self,
        t: Vec<Target>,
        dest: &Dest,
        ctx: &ProtectCtx,
        j: &Journal,
        on_progress: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<OpReport, OpError> {
        lega_core::ops::movefs::move_items(t, dest, ctx, j, MoveOpts::default(), on_progress, cancel)
    }

    fn empty_recycle(&self, drive: &Path, j: &Journal) -> Result<HasilKosong, OpError> {
        terjemahkan_kosong(lega_core::ops::delete::empty_recycle_bin(drive, j))
    }

    fn empty_quarantine(&self, op_id: u64, ctx: &ProtectCtx, j: &Journal) -> Result<HasilKosong, OpError> {
        // Ruang kosong diukur di drive tempat karantina berada (dari catatan riwayat).
        let drive = j
            .get(op_id)
            .ok()
            .flatten()
            .and_then(|e| match e.kind {
                lega_core::OpKind::Karantina { root } => Some(root),
                _ => None,
            })
            .and_then(|r| crate::sistem::akar_drive(&r));
        let sebelum = drive.as_deref().and_then(crate::sistem::ruang_kosong);
        let bytes = lega_core::ops::delete::empty_quarantine(op_id, ctx, j)?;
        let sesudah = drive.as_deref().and_then(crate::sistem::ruang_kosong);
        let freed = match (sebelum, sesudah) {
            (Some(a), Some(b)) => Some(b.saturating_sub(a)),
            _ => None,
        };
        Ok(HasilKosong { freed, bytes: Some(bytes), peringatan: None })
    }

    fn undo(&self, op_id: u64, j: &Journal) -> Result<OpReport, OpError> {
        lega_core::ops::delete::undo(op_id, j)
    }
}
