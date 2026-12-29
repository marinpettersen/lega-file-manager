//! Bentuk data yang dikirim ke frontend dan diterima darinya. Aturan:
//! - Waktu yang tidak diketahui (`i64::MIN` di lega-core) dikirim `null`, bukan angka (R-U5).
//! - Path dikirim sebagai string (lossy bila bukan UTF-8), tidak pernah membuat serialisasi gagal.
//! - Daftar selalu dibatasi dan membawa total.

use std::path::{Path, PathBuf};

use lega_core::ops::delete::IsiOperasi;
use lega_core::ops::{OpReport, SkipReason};
use lega_core::{OpEntry, OpItem, OpKind, OpStatus, WAKTU_TIDAK_DIKETAHUI};
use serde::{Deserialize, Serialize};

pub fn teks(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

pub fn waktu(t: i64) -> Option<i64> {
    (t != WAKTU_TIDAK_DIKETAHUI).then_some(t)
}

#[derive(Debug, Clone, Serialize)]
pub struct IdDto {
    pub id: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanInfoDto {
    pub root: String,
    /// Versi pohon root ini; sama dengan `versi` pada `view_children`.
    pub versi: u64,
    pub files: u64,
    pub bytes: u64,
    /// Ada operasi file (pindah sebagian, urungkan, atau pindaian yang bertumpang tindih dengan operasi)
    /// sehingga angka pohon ini tidak lagi bisa dipercaya sepenuhnya: UI menawarkan "Pindai ulang".
    pub perlu_pindai_ulang: bool,
    /// Bukan di dalam pohon pindaian lain (hanya pohon terluar yang dipakai File Besar, Duplikat, dan Cari).
    pub terluar: bool,
    pub tidak_terbaca: usize,
    /// Detik Unix saat pindaian selesai.
    pub waktu: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChildDto {
    /// `null` untuk petak "Lainnya".
    pub id: Option<u32>,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub files: u64,
    pub mtime: Option<i64>,
    pub category: String,
    pub share: f32,
    pub other_count: u32,
    pub link: bool,
    /// Folder yang sama sekali tidak terbaca (R-4): ukurannya tidak diketahui dan tidak bisa dibuka.
    pub unreadable: bool,
    /// Terbaca sebagian (dirinya atau isinya): ukurannya hanya mencakup bagian yang terbaca.
    pub tidak_lengkap: bool,
    /// Sebab `unreadable`, mis. "Akses ditolak".
    pub alasan: Option<String>,
    /// Posisi di tabel menurut urutan yang diminta; `null` untuk "Lainnya".
    pub indeks: Option<usize>,
    /// Area terlindungi (R-12): UI menampilkan gembok dan tidak menawarkan hapus/pindah.
    pub protected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnreadableDto {
    pub path: String,
    pub reason: String,
}

/// `items` paling banyak [`crate::commands::MAKS_ITEM_TAMPILAN`]; `total` = jumlah sebenarnya (R-4).
#[derive(Debug, Clone, Serialize)]
pub struct UnreadableListDto {
    pub total: usize,
    pub items: Vec<UnreadableDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChildrenViewDto {
    pub root: String,
    /// Versi pohon. Berubah tiap pohon root ini diganti; `node` hanya berlaku bersama versinya.
    pub versi: u64,
    /// Dari akar sampai folder ini: `[id, nama]`.
    pub crumbs: Vec<(u32, String)>,
    pub node: u32,
    pub total: u64,
    /// Jumlah path tidak terbaca di bawah folder ini (R-4).
    pub unreadable: u32,
    pub node_unreadable: bool,
    /// Sebab salah satu yang tidak terbaca di folder ini atau di bawahnya, mis. "Akses ditolak".
    pub sebab_tak_terbaca: Option<String>,
    /// Petak treemap: anak >= 0,5% menurut ukuran, lalu "Lainnya"; item 0 B tidak disertakan (R-7).
    pub peta: Vec<ChildDto>,
    /// Satu halaman tabel berisi semua anak (R-10), mulai dari `offset`.
    pub items: Vec<ChildDto>,
    pub offset: usize,
    pub items_total: usize,
    /// Posisi `pilih` yang diminta, bila masih ada.
    pub pilih: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BigFileDto {
    pub root: String,
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub kind: String,
    pub mtime: Option<i64>,
    pub protected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopFilesDto {
    /// Jumlah semua file yang lolos filter (bukan hanya yang dikirim).
    pub total: u64,
    pub items: Vec<BigFileDto>,
}

// --- duplikat --------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct DupFileDto {
    pub path: String,
    pub size: u64,
    pub mtime: Option<i64>,
    pub created: Option<i64>,
    pub protected: bool,
}

/// Salinan yang disarankan tiap aturan (R-17), sebagai path.
#[derive(Debug, Clone, Serialize)]
pub struct SaranSimpanDto {
    pub terlama: String,
    pub terbaru: String,
    pub path_terpendek: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DupGroupDto {
    /// Hash penuh (hex), pengenal grup.
    pub id: String,
    pub size: u64,
    pub savings: u64,
    pub files_total: usize,
    /// Paling banyak [`MAKS_FILE_PER_GRUP`] salinan pertama menurut path.
    pub files: Vec<DupFileDto>,
    pub keep: SaranSimpanDto,
}

pub const MAKS_FILE_PER_GRUP: usize = 500;

#[derive(Debug, Clone, Serialize)]
pub struct DupPageDto {
    pub total: usize,
    pub total_savings: u64,
    /// Pencarian masih berjalan: daftar belum final dan urutannya bisa berubah.
    pub berjalan: bool,
    /// Id pekerjaan yang berjalan, supaya layar yang dimuat ulang bisa mengikuti event-nya lagi.
    pub id: Option<u64>,
    /// Pekerjaan yang berjalan sedang dijeda.
    pub dijeda: bool,
    pub groups: Vec<DupGroupDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PilihanDuplikat {
    /// `id` grup.
    pub group: String,
    /// Path salinan yang disimpan; semua salinan lain dikirim ke Recycle Bin.
    pub keep: String,
}

// --- cari ------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum KindDto {
    #[default]
    Semua,
    File,
    Folder,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SearchOptsDto {
    pub fuzzy: bool,
    pub archives: bool,
    pub drives: Option<Vec<String>>,
    pub kind: KindDto,
}

#[derive(Debug, Clone, Serialize)]
pub struct HitDto {
    pub root: String,
    pub id: u32,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// `nama` | `mirip` | `arsip`
    pub group: String,
    pub score: f32,
    pub archive_hits: u32,
    pub archive_note: Option<String>,
    pub relevant: bool,
    /// Area terlindungi (R-12): `plan_move` dan `move_items` menolaknya, jadi UI tidak boleh menawarkannya.
    pub protected: bool,
    /// Folder yang isinya tidak bisa dibaca: ukurannya tidak diketahui (R-4, R-U5).
    pub unreadable: bool,
    /// Ukurannya hanya mencakup bagian yang terbaca (R-4).
    pub tidak_lengkap: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PerKelompokDto {
    pub nama: usize,
    pub mirip: usize,
    pub arsip: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResultDto {
    /// Naik tiap pencarian: hasil dengan id lebih kecil dari yang sudah tampil adalah hasil lama.
    pub id: u64,
    /// Sama untuk semua halaman dari satu pencarian; berbeda berarti daftarnya dihitung ulang.
    pub hasil: u64,
    pub total: usize,
    pub per_kelompok: PerKelompokDto,
    pub offset: usize,
    pub hits: Vec<HitDto>,
}

// --- operasi berkas -------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "jenis", rename_all = "lowercase")]
pub enum DestDto {
    /// Folder yang sudah ada.
    Ada { path: String },
    /// Folder baru `nama` di dalam `induk`.
    Baru { induk: String, nama: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct OpItemDto {
    pub from: String,
    /// Tujuan, atau id Recycle Bin untuk entri Recycle.
    pub to: Option<String>,
    pub size: u64,
    pub ok: bool,
    pub error: Option<String>,
    pub dipulihkan: Option<String>,
}

impl From<&OpItem> for OpItemDto {
    fn from(i: &OpItem) -> OpItemDto {
        OpItemDto {
            from: teks(&i.from),
            to: i.to.as_deref().map(teks),
            size: i.size,
            ok: i.ok,
            error: i.error.clone(),
            dipulihkan: i.dipulihkan.as_deref().map(teks),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SkipDto {
    pub path: String,
    /// `hilang` | `berubah` | `terlindungi` | `dipakai` | `terlalu_besar` | `gagal`
    pub kode: String,
    pub pesan: String,
}

impl SkipDto {
    pub fn dari(p: &Path, r: &SkipReason) -> SkipDto {
        SkipDto { path: teks(p), kode: r.kode().to_string(), pesan: r.to_string() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RenamedDto {
    pub asal: String,
    pub pulih: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpReportDto {
    pub op_id: u64,
    pub done: Vec<OpItemDto>,
    pub skipped: Vec<SkipDto>,
    pub bytes: u64,
    pub renamed: Vec<RenamedDto>,
    pub journal_error: Option<String>,
    pub dibatalkan: bool,
    /// Akar pindaian yang angkanya tidak lagi bisa dipercaya dan perlu dipindai ulang.
    pub perlu_pindai_ulang: Vec<String>,
    /// Pohon pindaian bersarang yang dibuang karena seluruh isinya hilang; UI menghapusnya dari daftar pindaian.
    pub pohon_dibuang: Vec<String>,
}

impl OpReportDto {
    pub fn dari(r: &OpReport, perlu: Vec<String>, dibuang: Vec<String>) -> OpReportDto {
        OpReportDto {
            op_id: r.op_id,
            done: r.done.iter().map(OpItemDto::from).collect(),
            skipped: r.skipped.iter().map(|(p, s)| SkipDto::dari(p, s)).collect(),
            bytes: r.bytes,
            renamed: r.renamed.iter().map(|(a, b)| RenamedDto { asal: teks(a), pulih: teks(b) }).collect(),
            journal_error: r.journal_error.clone(),
            dibatalkan: r.dibatalkan,
            perlu_pindai_ulang: perlu,
            pohon_dibuang: dibuang,
        }
    }
}

/// `freed` null = ruang kosong tidak bisa diukur (R-U5), bukan 0.
#[derive(Debug, Clone, Serialize)]
pub struct FreedDto {
    pub freed: Option<u64>,
    pub bytes: Option<u64>,
    pub peringatan: Option<String>,
}

// --- riwayat ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct HistoryRowDto {
    pub id: u64,
    pub time: i64,
    /// `recycle` | `karantina` | `pindah`
    pub jenis: String,
    /// Folder tujuan (pindah) atau akar karantina.
    pub tujuan: Option<String>,
    /// `berjalan` | `selesai` | `tidak_selesai` | `diurungkan` | `tidak_bisa_diurungkan`
    pub status: String,
    pub alasan: Option<String>,
    pub size: u64,
    pub item_total: usize,
    pub item_ok: usize,
    pub bisa_diurungkan: bool,
    /// Entri karantina yang masih bisa dikosongkan (R-31).
    pub bisa_dikosongkan: bool,
    /// Beberapa item pertama, untuk ringkasan satu baris.
    pub sampel: Vec<OpItemDto>,
}

pub const ITEM_SAMPEL: usize = 5;

impl HistoryRowDto {
    pub fn dari(e: &OpEntry) -> HistoryRowDto {
        let (jenis, tujuan) = match &e.kind {
            OpKind::Recycle => ("recycle", None),
            OpKind::Karantina { root } => ("karantina", Some(teks(root))),
            OpKind::Move { dest } => ("pindah", Some(teks(dest))),
        };
        let (status, alasan) = match &e.status {
            OpStatus::Berjalan => ("berjalan", None),
            OpStatus::Selesai => ("selesai", None),
            OpStatus::TidakSelesai => ("tidak_selesai", None),
            OpStatus::Diurungkan => ("diurungkan", None),
            OpStatus::TidakBisaDiurungkan { alasan } => ("tidak_bisa_diurungkan", Some(alasan.clone())),
        };
        let aktif = matches!(e.status, OpStatus::Selesai | OpStatus::TidakSelesai);
        HistoryRowDto {
            id: e.id,
            time: e.time,
            jenis: jenis.to_string(),
            tujuan,
            status: status.to_string(),
            alasan,
            size: e.size,
            item_total: e.items.len(),
            item_ok: e.items.iter().filter(|i| i.ok).count(),
            bisa_diurungkan: aktif,
            bisa_dikosongkan: aktif && jenis == "karantina",
            sampel: e.items.iter().take(ITEM_SAMPEL).map(OpItemDto::from).collect(),
        }
    }
}

/// Kumpulan item yang dipakai pengosongan dan urungkan sebuah entri.
#[derive(Debug, Clone, Serialize)]
pub struct IsiDto {
    pub jumlah: usize,
    pub bytes: u64,
    pub berkas: usize,
    pub sampel: Vec<OpItemDto>,
    pub sidik: String,
    pub tak_terbaca: Vec<String>,
    pub ditambah: usize,
    pub hilang: usize,
    pub ubah_di: Option<String>,
    pub ukuran_beda: bool,
}

impl From<IsiOperasi> for IsiDto {
    fn from(x: IsiOperasi) -> IsiDto {
        let teks = |p: &std::path::PathBuf| p.to_string_lossy().into_owned();
        IsiDto {
            jumlah: x.jumlah,
            bytes: x.bytes,
            berkas: x.berkas,
            sampel: x.sampel.iter().map(OpItemDto::from).collect(),
            sidik: x.sidik,
            tak_terbaca: x.tak_terbaca.iter().map(teks).collect(),
            ditambah: x.ditambah,
            hilang: x.hilang,
            ubah_di: x.ubah_di.as_ref().map(teks),
            ukuran_beda: x.ukuran_beda,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryPageDto {
    pub total: usize,
    pub items: Vec<HistoryRowDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemsPageDto {
    pub total: usize,
    pub items: Vec<OpItemDto>,
}

// --- pratinjau dan status --------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PreviewResultDto {
    pub preview: lega_core::preview::Preview,
    /// Ukuran dan waktu dari pohon pindaian (R-36: metadata di samping keterangan).
    pub ukuran: u64,
    pub mtime: Option<i64>,
    pub jenis: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusDto {
    pub versi: String,
    pub riwayat_tersedia: bool,
    pub riwayat_pesan: Option<String>,
}

pub fn path_buf(s: &str) -> PathBuf {
    PathBuf::from(s)
}
