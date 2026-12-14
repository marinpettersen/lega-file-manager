//! Pembangun fixture sintetis di folder sementara. Tidak pernah memakai data asli.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

pub struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    pub fn new() -> Fixture {
        Fixture { dir: tempfile::tempdir().expect("tempdir") }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn p(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// Buat folder (beserta induknya).
    pub fn dir(&self, rel: &str) -> PathBuf {
        let p = self.p(rel);
        fs::create_dir_all(&p).expect("buat folder");
        p
    }

    /// Buat file berisi `size` byte (beserta folder induknya).
    pub fn file(&self, rel: &str, size: usize) -> PathBuf {
        let p = self.p(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("buat folder induk");
        }
        fs::write(&p, vec![b'x'; size]).expect("tulis file");
        p
    }

    /// Junction `link` -> `target` lewat `mklink /J` (tanpa hak Administrator).
    #[cfg(windows)]
    pub fn junction(&self, link: &str, target: &str) -> PathBuf {
        let l = self.p(link);
        let t = self.p(target);
        let st = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&l)
            .arg(&t)
            .output()
            .expect("jalankan mklink");
        assert!(st.status.success(), "mklink gagal: {}", String::from_utf8_lossy(&st.stderr));
        l
    }
}
