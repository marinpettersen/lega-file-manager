//! Event ke frontend. Logika perintah memancarkan lewat trait [`Pemancar`] supaya bisa diuji tanpa runtime Tauri.
//!
//! Aturan: tidak pernah memancarkan sambil memegang kunci state (pemancar bisa memanggil balik perintah),
//! dan progres dibatasi paling sering tiap 100 ms ([`GerbangProgres`]).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

pub const SCAN_PROGRESS: &str = "scan://progress";
pub const SCAN_DONE: &str = "scan://done";
pub const DUPES_PROGRESS: &str = "dupes://progress";
pub const DUPES_GROUP: &str = "dupes://group";
pub const DUPES_DONE: &str = "dupes://done";
pub const ARCHIVE_PROGRESS: &str = "archive://progress";
pub const ARCHIVE_HIT: &str = "archive://hit";
pub const ARCHIVE_DONE: &str = "archive://done";
pub const MOVE_PROGRESS: &str = "move://progress";
pub const DRIVES_CHANGED: &str = "drives://changed";

/// Jarak minimum antar event progres (R-5).
pub const JEDA_PROGRES: Duration = Duration::from_millis(100);

pub trait Pemancar: Send + Sync {
    fn emit(&self, event: &str, payload: Value);
}

/// Pemancar sungguhan: event global ke semua jendela.
pub struct PemancarTauri(pub tauri::AppHandle);

impl Pemancar for PemancarTauri {
    fn emit(&self, event: &str, payload: Value) {
        use tauri::Emitter;
        // Kegagalan memancar (jendela tertutup) tidak boleh menjatuhkan pekerjaan di latar.
        let _ = self.0.emit(event, payload);
    }
}

/// Pembatas laju: lolos bila sudah lewat `jeda` sejak yang terakhir lolos.
pub struct GerbangProgres {
    jeda: Duration,
    terakhir: Mutex<Option<Instant>>,
}

impl GerbangProgres {
    pub fn baru(jeda: Duration) -> GerbangProgres {
        GerbangProgres { jeda, terakhir: Mutex::new(None) }
    }

    pub fn standar() -> GerbangProgres {
        GerbangProgres::baru(JEDA_PROGRES)
    }

    pub fn boleh(&self) -> bool {
        self.boleh_pada(Instant::now())
    }

    pub fn boleh_pada(&self, sekarang: Instant) -> bool {
        let mut t = self.terakhir.lock().unwrap_or_else(|p| p.into_inner());
        match *t {
            Some(sebelum) if sekarang.saturating_duration_since(sebelum) < self.jeda => false,
            _ => {
                *t = Some(sekarang);
                true
            }
        }
    }
}
