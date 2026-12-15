//! "Terakhir dipakai": paling banyak 5 folder tujuan pindah (R-23), disimpan di folder data Lega.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAKS: usize = 5;
const NAMA_FILE: &str = "terakhir.json";

pub struct Terakhir {
    file: PathBuf,
    daftar: Mutex<Vec<String>>,
}

impl Terakhir {
    /// Baca dari `dir`. File hilang atau rusak = daftar kosong.
    pub fn buka(dir: &Path) -> Terakhir {
        let file = dir.join(NAMA_FILE);
        let daftar = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .map(|mut v| {
                v.truncate(MAKS);
                v
            })
            .unwrap_or_default();
        Terakhir { file, daftar: Mutex::new(daftar) }
    }

    pub fn daftar(&self) -> Vec<String> {
        self.daftar.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Taruh `dir` di paling atas (tanpa dobel menurut huruf kecil) dan simpan. Gagal menyimpan tidak fatal:
    /// daftar tetap berlaku sampai aplikasi ditutup.
    pub fn tambah(&self, dir: &str) {
        let snapshot = {
            let mut d = self.daftar.lock().unwrap_or_else(|e| e.into_inner());
            let k = dir.to_lowercase();
            d.retain(|x| x.to_lowercase() != k);
            d.insert(0, dir.to_string());
            d.truncate(MAKS);
            d.clone()
        };
        // Disk di luar kunci. Tulis ke file sementara lalu ganti nama, supaya file tidak terpotong.
        let Ok(isi) = serde_json::to_vec(&snapshot) else { return };
        let tmp = self.file.with_extension("json.tmp");
        if let Some(induk) = self.file.parent() {
            let _ = std::fs::create_dir_all(induk);
        }
        if std::fs::write(&tmp, isi).is_ok() && std::fs::rename(&tmp, &self.file).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}
