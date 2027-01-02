//! Celah ke operasi berkas lega-core. Semua yang bisa mengubah file pengguna (Recycle Bin, karantina, pindah,
//! kosongkan, urungkan) lewat trait [`Berkas`], sehingga test memakai tiruan dan tidak pernah menyentuh
//! Recycle Bin atau drive nyata.

use lega_core::ops::delete::PeriksaKarantina;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use lega_core::drives::DriveInfo;

use crate::drives::{PEMILIK_GERBANG, RegistriBaca};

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
    #[allow(clippy::too_many_arguments)]
    fn move_items(
        &self,
        t: Vec<Target>,
        dest: &Dest,
        ctx: &ProtectCtx,
        j: &Journal,
        on_progress: &dyn Fn(u64, u64),
        on_item: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<OpReport, OpError>;
    /// Info drive yang dibaca segar, untuk memeriksa isi bin tepat sebelum dikosongkan. `None` = tidak terbaca.
    fn info_drive(&self, root: &Path) -> Result<Option<DriveInfo>, OpError>;
    /// Kosongkan seluruh Recycle Bin satu drive (R-31a, permanen).
    fn empty_recycle(&self, drive: &Path, j: &Journal) -> Result<HasilKosong, OpError>;
    /// Kosongkan karantina satu operasi (R-31, permanen).
    /// Hanya yang tercantum di `p` (yang dibandingkan dengan dialog) yang boleh dihapus.
    fn empty_quarantine(&self, p: &PeriksaKarantina, ctx: &ProtectCtx, j: &Journal) -> Result<HasilKosong, OpError>;
    fn undo(&self, op_id: u64, j: &Journal) -> Result<OpReport, OpError>;
}

/// Hasil `empty_recycle_bin` lega-core ke bentuk shell. Bin yang sudah dikosongkan tetapi ruang kosongnya tidak
/// terukur (atau riwayat gagal diperbarui) bukan kegagalan: `freed = None` ("Tidak tersedia", R-U5) dengan peringatan.
pub fn terjemahkan_kosong(r: Result<u64, OpError>) -> Result<HasilKosong, OpError> {
    match r {
        Ok(freed) => Ok(HasilKosong { freed: Some(freed), bytes: None, peringatan: None }),
        Err(OpError::SudahKosong(m)) => Ok(HasilKosong { freed: None, bytes: None, peringatan: Some(m) }),
        Err(e) => Err(e),
    }
}

/// Pembaca info satu drive (diganti di test).
pub type PembacaDrive = Arc<dyn Fn(&Path) -> Option<DriveInfo> + Send + Sync>;

/// Batas waktu membaca info drive untuk gerbang kapasitas Recycle Bin.
pub const BATAS_BACA_DRIVE: Duration = Duration::from_secs(10);

/// Pembacaan drive yang sudah berumur segini tanpa kembali dianggap macet: gerbang menolak seketika dan menyebut drive-nya.
/// Yang lebih muda (mis. pembacaan poller yang sedang jalan) ditunggu sampai berumur segini.
pub const BATAS_MACET_GERBANG: Duration = Duration::from_secs(3);

/// Info segar HANYA untuk drive yang memuat `targets` (R-28a butuh data terkini, tetapi drive lain yang lambat atau
/// terputus tidak boleh ikut menahan operasi). Aturan satu pembacaan per huruf drive dibagi dengan poller
/// ([`RegistriBaca`]): gerbang selalu memakai pembacaan yang dimulainya SETELAH permintaan. Bila huruf itu punya pembacaan
/// macet (>= `macet`), penghapusan ditolak seketika dengan nama drive-nya; drive lain tidak terpengaruh. Tiap drive dibaca
/// di thread sendiri (paling banyak 26 thread secara keseluruhan) dengan batas waktu bersama; drive yang lambat atau
/// infonya tidak terbaca membuat seluruh penghapusan ditolak (tidak lanjut tanpa pemeriksaan kapasitas).
pub fn baca_drive_target(targets: &[Target], baca: PembacaDrive, batas: Duration, registri: &Arc<RegistriBaca>, macet: Duration) -> Result<Vec<DriveInfo>, OpError> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for t in targets {
        if let Some(r) = crate::sistem::akar_drive(&t.path)
            && !roots.iter().any(|x| crate::jalur::kunci(x) == crate::jalur::kunci(&r))
        {
            roots.push(r);
        }
    }
    let mut tiket = Vec::with_capacity(roots.len());
    for r in &roots {
        let huruf = r.to_string_lossy().chars().next().unwrap_or('?').to_ascii_uppercase();
        match registri.ambil_atau_tolak(huruf, PEMILIK_GERBANG, macet) {
            Ok(t) => tiket.push(t),
            Err(_) => {
                return Err(OpError::TidakBerlaku(format!(
                    "Drive {} masih belum menjawab pembacaan sebelumnya, jadi kapasitas Recycle Bin tidak bisa diperiksa. Tidak ada yang dihapus. Periksa atau cabut drive itu, lalu coba lagi.",
                    r.display()
                )));
            }
        }
    }
    let (tx, rx) = mpsc::channel::<(PathBuf, Option<DriveInfo>)>();
    for (r, tiket) in roots.iter().zip(tiket) {
        let (baca, tx, r2) = (baca.clone(), tx.clone(), r.clone());
        let spawn = std::thread::Builder::new().name("lega-baca-drive".into()).spawn(move || {
            // Tiket dilepas di akhir thread, juga bila pembacaan panik.
            let _tiket = tiket;
            let info = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| baca(&r2))).ok().flatten();
            let _ = tx.send((r2, info));
        });
        if spawn.is_err() {
            return Err(OpError::TidakBerlaku("Pembacaan info drive tidak bisa dimulai. Tidak ada yang dihapus.".into()));
        }
    }
    drop(tx);
    let mulai = Instant::now();
    let mut out = Vec::with_capacity(roots.len());
    for _ in 0..roots.len() {
        let sisa = batas.saturating_sub(mulai.elapsed());
        let (root, info) = rx.recv_timeout(sisa).map_err(|_| {
            OpError::TidakBerlaku(format!(
                "Drive {} tidak menjawab dalam {} detik, jadi kapasitas Recycle Bin tidak bisa diperiksa. Tidak ada yang dihapus. Coba lagi, atau periksa drive itu.",
                roots.iter().map(|r| r.display().to_string()).collect::<Vec<_>>().join(", "),
                batas.as_secs()
            ))
        })?;
        match info {
            Some(i) => out.push(i),
            None => {
                return Err(OpError::TidakBerlaku(format!(
                    "Info drive {} tidak bisa dibaca, jadi kapasitas Recycle Bin tidak bisa diperiksa. Tidak ada yang dihapus. Pastikan drive terhubung, lalu coba lagi.",
                    root.display()
                )));
            }
        }
    }
    Ok(out)
}

/// Implementasi sungguhan: meneruskan ke lega-core.
pub struct BerkasNyata {
    /// Satu pembacaan per huruf drive, dibagi dengan poller.
    registri: Arc<RegistriBaca>,
}

impl BerkasNyata {
    pub fn baru(registri: Arc<RegistriBaca>) -> BerkasNyata {
        BerkasNyata { registri }
    }
}

impl Berkas for BerkasNyata {
    fn recycle(&self, t: Vec<Target>, ctx: &ProtectCtx, j: &Journal) -> Result<OpReport, OpError> {
        let drives = baca_drive_target(&t, Arc::new(lega_core::drives::drive_info_for), BATAS_BACA_DRIVE, &self.registri, BATAS_MACET_GERBANG)?;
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
        on_item: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<OpReport, OpError> {
        lega_core::ops::movefs::move_items_berhitung(t, dest, ctx, j, MoveOpts::default(), on_progress, on_item, cancel)
    }

    fn info_drive(&self, root: &Path) -> Result<Option<DriveInfo>, OpError> {
        let t = [Target { path: root.to_path_buf(), size: 0, mtime: i64::MIN }];
        let drives = baca_drive_target(&t, Arc::new(lega_core::drives::drive_info_for), BATAS_BACA_DRIVE, &self.registri, BATAS_MACET_GERBANG)?;
        Ok(drives.into_iter().next())
    }

    fn empty_recycle(&self, drive: &Path, j: &Journal) -> Result<HasilKosong, OpError> {
        terjemahkan_kosong(lega_core::ops::delete::empty_recycle_bin(drive, j))
    }

    fn empty_quarantine(&self, p: &PeriksaKarantina, ctx: &ProtectCtx, j: &Journal) -> Result<HasilKosong, OpError> {
        // Ruang kosong diukur di drive tempat karantina berada (dari catatan riwayat).
        let drive = j
            .get(p.op_id())
            .ok()
            .flatten()
            .and_then(|e| match e.kind {
                lega_core::OpKind::Karantina { root } => Some(root),
                _ => None,
            })
            .and_then(|r| crate::sistem::akar_drive(&r));
        let sebelum = drive.as_deref().and_then(crate::sistem::ruang_kosong);
        let bytes = match lega_core::ops::delete::kosongkan_terperiksa(p, ctx, j) {
            Ok(b) => b,
            // Sudah dikosongkan tetapi riwayat gagal diperbarui: bukan kegagalan, tampilkan sebagai peringatan.
            Err(OpError::SudahKosong(m)) => return Ok(HasilKosong { freed: None, bytes: None, peringatan: Some(m) }),
            Err(e) => return Err(e),
        };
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
