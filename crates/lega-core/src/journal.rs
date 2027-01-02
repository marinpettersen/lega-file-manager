//! Riwayat operasi (R-33): `riwayat.jsonl`, hanya-tambah (append-only), satu baris JSON
//! per versi entri. `list`/`get` melipat baris menurut id, baris terakhir menang.
//!
//! Jaminan R-33: `begin` menulis dan `sync_data` sebelum kembali, jadi catatan sudah ada di
//! disk sebelum operasi pertama dimulai. Baris rusak/terpotong (mis. crash saat menulis)
//! dilewati, tidak fatal. Riwayat tidak pernah ditulis ulang.
//!
//! Entri `Berjalan` sisa sesi sebelumnya dilaporkan sebagai `TidakSelesai` oleh `list`/`get`
//! (tanpa menulis apa pun saat `open`); entri yang dimulai sesi ini tetap `Berjalan`.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const NAMA_FILE: &str = "riwayat.jsonl";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "jenis")]
pub enum OpKind {
    Recycle,
    Karantina { root: PathBuf },
    Move { dest: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status")]
pub enum OpStatus {
    Berjalan,
    Selesai,
    TidakSelesai,
    Diurungkan,
    TidakBisaDiurungkan { alasan: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpItem {
    pub from: PathBuf,
    pub to: Option<PathBuf>,
    pub size: u64,
    pub ok: bool,
    pub error: Option<String>,
    /// Path tempat item dipulihkan oleh urungkan sebelumnya (urungkan sebagian). `None` =
    /// belum dipulihkan. Opsional di JSON: baris lama tanpa field ini tetap terbaca.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dipulihkan: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpEntry {
    pub id: u64,
    /// Detik Unix saat `begin`.
    pub time: i64,
    pub kind: OpKind,
    pub items: Vec<OpItem>,
    /// Jumlah ukuran item (saat `begin`: semua rencana; setelah `finish`: hanya yang `ok`).
    pub size: u64,
    pub status: OpStatus,
}

/// Satu file atau tautan di dalam item karantina, seperti saat dipindahkan.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct CatatanIsi {
    /// Indeks item di entri.
    pub item: usize,
    /// Path relatif terhadap item; kosong bila item itu sendiri.
    pub path: String,
    pub tautan: bool,
    pub bytes: u64,
    /// Nanodetik Unix.
    pub diubah: u64,
}

/// **Satu instance per folder.** `open` mengunci `<dir>/riwayat.lock` (kunci eksklusif OS)
/// selama `Journal` hidup; `open` kedua pada folder yang sama (proses lain atau proses ini)
/// gagal dengan `io::ErrorKind::WouldBlock` (shell menampilkan "Lega sudah terbuka di
/// jendela lain"). Kunci dilepas saat `Journal` di-drop. Pemanggil harus berbagi satu
/// `Arc<Journal>`; jangan membuka dua kali.
pub struct Journal {
    pub path: PathBuf,
    _kunci: File,
    /// Id berikutnya; mutex juga menserialkan semua penulisan dalam proses.
    next_id: Mutex<u64>,
    /// Id yang masih `Berjalan` saat `open`: sisa sesi lama.
    stale: HashSet<u64>,
}

fn io_err<E: std::error::Error + Send + Sync + 'static>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// Lipat baris menurut id (baris terakhir menang); baris rusak dilewati.
fn read_folded(path: &Path) -> io::Result<BTreeMap<u64, OpEntry>> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(e),
    };
    let mut out = BTreeMap::new();
    for line in bytes.split(|b| *b == b'\n') {
        if line.iter().all(|b| b.is_ascii_whitespace()) {
            continue;
        }
        if let Ok(e) = serde_json::from_slice::<OpEntry>(line) {
            out.insert(e.id, e);
        }
    }
    Ok(out)
}

/// Tambah satu baris utuh lalu `sync_data`. Bila file berakhir tanpa `\n` (baris terpotong
/// akibat crash), awali dengan `\n` supaya baris baru tidak menempel pada sisa itu.
fn append_line(path: &Path, entry: &OpEntry) -> io::Result<()> {
    let mut line = serde_json::to_vec(entry).map_err(io_err)?;
    line.push(b'\n');
    let mut f = OpenOptions::new().read(true).append(true).create(true).open(path)?;
    let len = f.metadata()?.len();
    if len > 0 {
        f.seek(SeekFrom::Start(len - 1))?;
        let mut last = [0u8; 1];
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            line.insert(0, b'\n');
        }
    }
    f.write_all(&line)?;
    f.sync_data()
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn not_found(id: u64) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("entri riwayat {id} tidak ditemukan"))
}

impl Journal {
    /// Buka (dan buat bila perlu) `<dir>/riwayat.jsonl` dan ambil kunci instance tunggal.
    /// Error `WouldBlock` berarti folder ini sudah dibuka Journal lain.
    pub fn open(dir: &Path) -> io::Result<Journal> {
        fs::create_dir_all(dir)?;
        let kunci = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join("riwayat.lock"))?;
        match kunci.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(io::ErrorKind::WouldBlock, "riwayat sudah dibuka oleh instance Lega lain"));
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
        let path = dir.join(NAMA_FILE);
        let folded = read_folded(&path)?;
        let next = folded.keys().next_back().map_or(1, |m| m + 1);
        let stale = folded
            .values()
            .filter(|e| e.status == OpStatus::Berjalan)
            .map(|e| e.id)
            .collect();
        Ok(Journal { path, _kunci: kunci, next_id: Mutex::new(next), stale })
    }

    fn view(&self, mut e: OpEntry) -> OpEntry {
        if e.status == OpStatus::Berjalan && self.stale.contains(&e.id) {
            e.status = OpStatus::TidakSelesai;
        }
        e
    }

    /// Catat operasi `Berjalan` dan pastikan sudah tersimpan di disk sebelum kembali (R-33).
    pub fn begin(&self, kind: OpKind, planned: &[OpItem]) -> io::Result<u64> {
        let mut next = self.next_id.lock().unwrap_or_else(|p| p.into_inner());
        let id = *next;
        let entry = OpEntry {
            id,
            time: now_secs(),
            kind,
            items: planned.to_vec(),
            size: planned.iter().map(|i| i.size).sum(),
            status: OpStatus::Berjalan,
        };
        append_line(&self.path, &entry)?;
        *next += 1;
        Ok(id)
    }

    fn berkas_isi(&self, id: u64) -> PathBuf {
        self.path.with_file_name(format!("karantina-{id}.isi.json"))
    }

    /// Catatan isi karantina operasi `id` saat dipindahkan, di samping riwayat (bukan bagian dari `riwayat.jsonl`).
    pub(crate) fn simpan_catatan_isi(&self, id: u64, catatan: &[CatatanIsi]) -> io::Result<()> {
        let mut f = File::create(self.berkas_isi(id))?;
        f.write_all(&serde_json::to_vec(catatan).map_err(io_err)?)?;
        f.sync_data()
    }

    /// `None` = tidak pernah dicatat (operasi terputus) atau catatannya rusak.
    pub(crate) fn catatan_isi(&self, id: u64) -> Option<Vec<CatatanIsi>> {
        serde_json::from_slice(&fs::read(self.berkas_isi(id)).ok()?).ok()
    }

    /// Ganti item dengan hasil akhir per item dan set status.
    pub fn finish(&self, id: u64, items: Vec<OpItem>, status: OpStatus) -> io::Result<()> {
        let _g = self.next_id.lock().unwrap_or_else(|p| p.into_inner());
        let mut e = read_folded(&self.path)?.remove(&id).ok_or_else(|| not_found(id))?;
        e.size = items.iter().filter(|i| i.ok).map(|i| i.size).sum();
        e.items = items;
        e.status = status;
        append_line(&self.path, &e)
    }

    /// Ubah status saja (mis. `Diurungkan`, `TidakBisaDiurungkan`).
    pub fn set_status(&self, id: u64, s: OpStatus) -> io::Result<()> {
        let _g = self.next_id.lock().unwrap_or_else(|p| p.into_inner());
        let mut e = read_folded(&self.path)?.remove(&id).ok_or_else(|| not_found(id))?;
        e.status = s;
        append_line(&self.path, &e)
    }

    /// Satu entri menurut id (untuk Urungkan).
    pub fn get(&self, id: u64) -> io::Result<Option<OpEntry>> {
        Ok(read_folded(&self.path)?.remove(&id).map(|e| self.view(e)))
    }

    /// Semua entri, terbaru di atas.
    pub fn list(&self) -> io::Result<Vec<OpEntry>> {
        let mut v: Vec<OpEntry> = read_folded(&self.path)?.into_values().map(|e| self.view(e)).collect();
        v.reverse();
        Ok(v)
    }
}
