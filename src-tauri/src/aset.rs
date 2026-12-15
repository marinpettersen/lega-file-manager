//! Lingkup protokol aset (`asset:`): dimulai kosong, dan satu file diizinkan hanya setelah `preview` di
//! lega-core memvalidasinya dan mengembalikan jenis berpath (foto, PDF, media). Tidak pernah folder atau pola.
//!
//! Lingkup Tauri tidak punya cara mencabut izin yang sudah diberikan (`forbid_file` menolak selamanya, termasuk
//! bila file itu dipratinjau lagi), jadi izin hanya bertambah selama sesi. Jumlahnya dibatasi
//! ([`BATAS_FILE_ASET`]); lewat batas, file baru tidak diizinkan dan pratinjaunya diganti keterangan.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lega_core::preview::Preview;

use crate::jalur;

/// Paling banyak file yang boleh diizinkan selama satu sesi.
pub const BATAS_FILE_ASET: usize = 500;

/// Celah ke lingkup aset Tauri (`app.asset_protocol_scope()`), supaya bisa diuji.
pub trait ScopeAset: Send + Sync {
    fn allow_file(&self, p: &Path) -> Result<(), String>;
}

impl ScopeAset for tauri::scope::fs::Scope {
    fn allow_file(&self, p: &Path) -> Result<(), String> {
        tauri::scope::fs::Scope::allow_file(self, p).map_err(|e| e.to_string())
    }
}

/// Path file yang boleh dibuka lewat protokol aset untuk hasil pratinjau ini, bila ada. Hanya jenis yang
/// membawa path (Gambar, Pdf, Media), hanya path absolut yang tanpa karakter pola, dan hanya file biasa.
pub fn keputusan_aset(p: &Preview) -> Option<PathBuf> {
    let path = match p {
        Preview::Gambar { path, .. } | Preview::Pdf { path } | Preview::Media { path } => path,
        _ => return None,
    };
    if !path.is_absolute() || jalur::dari_frontend(&path.to_string_lossy()).is_err() {
        return None;
    }
    // Pola glob: `*`, `**` dan `?` tidak mungkin ada di nama file Windows; menolaknya di path mana pun menutup
    // kemungkinan pola lolos sebagai "path".
    if path.to_string_lossy().chars().any(|c| matches!(c, '*' | '?')) {
        return None;
    }
    let md = std::fs::symlink_metadata(path).ok()?;
    (md.is_file() && !md.file_type().is_symlink()).then(|| path.clone())
}

pub struct GerbangAset {
    scope: Arc<dyn ScopeAset>,
    diizinkan: Mutex<HashSet<Vec<String>>>,
}

impl GerbangAset {
    pub fn baru(scope: Arc<dyn ScopeAset>) -> GerbangAset {
        GerbangAset { scope, diizinkan: Mutex::new(HashSet::new()) }
    }

    /// Izinkan satu file. `false` bila lewat batas atau scope menolak. Mengizinkan file yang sama dua kali
    /// tidak menambah entri.
    pub fn izinkan(&self, p: &Path) -> bool {
        let k = jalur::kunci(p);
        {
            let mut g = self.diizinkan.lock().unwrap_or_else(|e| e.into_inner());
            if g.contains(&k) {
                return true;
            }
            if g.len() >= BATAS_FILE_ASET {
                return false;
            }
            g.insert(k.clone());
        }
        // Scope dipanggil di luar kunci. Gagal = dicabut dari catatan (tidak dianggap diizinkan).
        if self.scope.allow_file(p).is_err() {
            self.diizinkan.lock().unwrap_or_else(|e| e.into_inner()).remove(&k);
            return false;
        }
        true
    }
}
