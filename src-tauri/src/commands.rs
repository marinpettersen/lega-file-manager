//! Logika perintah: fungsi biasa di atas `AppState`. Pembungkus `#[tauri::command]` ada di `bridge.rs` dan hanya
//! menerjemahkan argumen, memindahkan kerja disk ke `spawn_blocking`, dan meneruskan hasilnya.
//!
//! Batas data ke frontend (R-U7): tidak ada perintah yang mengirim seluruh pohon.
//! - `view_children`: tabel per halaman (bawaan [`HALAMAN_ANAK`], paling banyak [`MAKS_ITEM_TAMPILAN`]) berisi semua
//!   anak; petak treemap paling banyak 201 (R-7 menggabung anak < 0,5%).
//! - `top_files`: paling banyak 500 (R-11), `total` = semua yang lolos filter.
//! - `search`: halaman `offset`/`limit` (bawaan 500, paling banyak 2000), `total` dan hitungan per kelompok.
//! - `dup_groups`: halaman `offset`/`limit` (paling banyak 200 grup), tiap grup paling banyak 500 salinan.
//! - `history`: halaman `offset`/`limit` (paling banyak 500), tiap entri membawa 5 item contoh; sisanya lewat
//!   `history_items`.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use lega_core::archive::TGZ_LIMIT_BAWAAN;
use lega_core::dupes::MIN_SIZE_BAWAAN;
use lega_core::ops::{OpError, Target};
use lega_core::ops::delete::{BinDiharapkan, cek_isi_bin, cek_sidik, isi_operasi, periksa_karantina};
use lega_core::ops::movefs::Dest;
use lega_core::scan::{HARDLINK_MIN, IdentitasFile};
use lega_core::search::{Hit, KindFilter, MatchGroup, SearchOpts};
use lega_core::shell::{self, BukaGalat};
use lega_core::{Cancelled, DupCtl, DupGroup, FileKind, KeepRule, OpKind, OpStatus, ProtectCtx, ScanError, SortKey, Tree, find_duplicates, is_protected, pick_keep, removal_targets};
use serde_json::json;

use crate::dto::*;
use crate::error::AppError;
use crate::events::*;
use crate::jalur::{self, di_bawah_atau_sama};
use crate::state::{AppState, HasilTerap, JobArsip, JobDup, JobPindai, Terpilih, tercakup};

pub const MAKS_ITEM_TAMPILAN: usize = 1000;
pub const HALAMAN_ANAK: usize = 200;
pub const BATAS_TOP_FILES: usize = 500;
pub const HIT_BAWAAN: usize = 500;
pub const HIT_MAKS: usize = 2000;
pub const GRUP_MAKS: usize = 200;
pub const RIWAYAT_MAKS: usize = 500;
const BATCH_HIT_ARSIP: usize = 200;

type St = Arc<AppState>;

fn sekarang() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

// ---------------------------------------------------------------------------------------------
// Drive
// ---------------------------------------------------------------------------------------------

/// Daftar drive dari hasil polling terakhir (R-1). Tidak menunggu drive yang lambat.
pub fn list_drives(st: &St) -> Result<Vec<crate::drives::DriveDto>, AppError> {
    st.drives.daftar_atau_tunggu()
}

/// Baca ulang sekarang (menunggu sebentar); bila ada drive yang lambat, mengembalikan hasil terakhir.
pub fn refresh_drives(st: &St, drive: Option<&str>) -> Result<Vec<crate::drives::DriveDto>, AppError> {
    match drive.and_then(|d| d.chars().next()) {
        Some(c) => st.drives.segarkan_drive(c),
        None => st.drives.segarkan(),
    }
}

// ---------------------------------------------------------------------------------------------
// Pindai (R-2, R-5, R-6)
// ---------------------------------------------------------------------------------------------

/// Mulai pindaian di latar. Hanya satu pindaian sekali jalan. Hasil lama untuk root yang sama diganti hanya bila
/// pindaian baru berhasil; dibatalkan atau gagal = hasil lama tetap (R-6).
pub fn start_scan(st: &St, path: &str) -> Result<IdDto, AppError> {
    let root = jalur::dari_frontend(path)?;
    let id = st.id_baru();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut g = st.kunci();
        if g.pindai.is_some() {
            return Err(AppError::new("pindai_berjalan", "Pemindaian lain sedang berjalan. Tunggu sampai selesai atau batalkan dulu."));
        }
        g.pindai = Some(JobPindai { id, cancel: cancel.clone() });
    }
    let epoch = st.epoch_sekarang();
    let sibuk_awal = st.operasi_sibuk();
    let st2 = st.clone();
    let mulai = std::thread::Builder::new().name("lega-pindai".into()).spawn(move || jalankan_pindai(&st2, id, &root, &cancel, epoch, sibuk_awal));
    if mulai.is_err() {
        st.kunci().pindai = None;
        return Err(AppError::new("gagal", "Pemindaian tidak bisa dimulai. Coba lagi."));
    }
    Ok(IdDto { id })
}

fn jalankan_pindai(st: &St, id: u64, root: &Path, cancel: &AtomicBool, epoch: u64, sibuk_awal: bool) {
    let gerbang = GerbangProgres::standar();
    let em = st.em.clone();
    let hasil = catch_unwind(AssertUnwindSafe(|| {
        lega_core::scan(
            root,
            &|p| {
                if gerbang.boleh() {
                    em.emit(
                        SCAN_PROGRESS,
                        json!({ "id": id, "files": p.files, "bytes": p.bytes, "current": teks(&p.current), "elapsed_ms": p.elapsed_ms }),
                    );
                }
            },
            cancel,
        )
    }));
    let (ok, dibatalkan, pesan, files, bytes) = match hasil {
        Ok(Ok(tree)) => {
            let (files, bytes) = (tree.node(tree.root).files, tree.node(tree.root).size);
            // Operasi berkas yang berjalan selama pindaian membuat hasilnya mungkin sudah usang.
            let usang = sibuk_awal || st.epoch_sekarang() != epoch || st.operasi_sibuk();
            st.pasang_pohon_dengan(tree, usang);
            (true, false, None, Some(files), Some(bytes))
        }
        Ok(Err(ScanError::Cancelled)) => (false, true, Some("Pemindaian dibatalkan".to_string()), None, None),
        Ok(Err(e)) => (false, false, Some(e.to_string()), None, None),
        Err(_) => (false, false, Some("Pemindaian berhenti tak terduga. Hasil lama tetap dipakai.".to_string()), None, None),
    };
    // Slot dilepas SEBELUM `done` dipancarkan: penerima `done` boleh langsung memulai pindaian baru.
    {
        let mut g = st.kunci();
        if g.pindai.as_ref().is_some_and(|j| j.id == id) {
            g.pindai = None;
        }
    }
    em.emit(SCAN_DONE, json!({ "id": id, "ok": ok, "dibatalkan": dibatalkan, "pesan": pesan, "root": teks(root), "files": files, "bytes": bytes }));
}

pub fn cancel_scan(st: &St) -> bool {
    match &st.kunci().pindai {
        Some(j) => {
            j.cancel.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

pub fn list_scans(st: &St) -> Vec<ScanInfoDto> {
    let g = st.kunci();
    g.slots
        .iter()
        .map(|s| ScanInfoDto {
            root: teks(&s.tree.root_path),
            versi: s.seq,
            files: s.tree.node(s.tree.root).files,
            bytes: s.tree.node(s.tree.root).size,
            perlu_pindai_ulang: s.perlu_pindai_ulang,
            terluar: !g.slots.iter().any(|o| jalur::di_bawah_ketat(&s.key, &o.key)),
            tidak_terbaca: s.tree.unreadable.len(),
            waktu: s.waktu,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Peta Disk dan File Besar (R-7, R-10, R-11)
// ---------------------------------------------------------------------------------------------

fn urutan(s: &str) -> Result<SortKey, AppError> {
    match s {
        "size" => Ok(SortKey::Size),
        "name" => Ok(SortKey::Name),
        "files" => Ok(SortKey::Files),
        "mtime" => Ok(SortKey::Mtime),
        _ => Err(AppError::new("urutan_tidak_dikenal", format!("Urutan tidak dikenal: {s}"))),
    }
}

/// Satu folder Peta Disk: petak treemap dan satu halaman tabel. `node` hanya diterima bersama `versi` pohon yang
/// memberikannya, jadi id dari pohon yang sudah diganti tidak pernah menunjuk folder lain. `pilih` = nama item yang
/// dicari; bila ada, halaman yang dikembalikan adalah yang memuatnya.
#[allow(clippy::too_many_arguments)]
pub fn view_children(st: &St, root: &str, node: Option<u32>, versi: Option<u64>, sort: &str, desc: bool, offset: usize, limit: Option<usize>, pilih: Option<&str>) -> Result<ChildrenViewDto, AppError> {
    let kunci_urut = urutan(sort)?;
    let (tree, versi_kini) = st.pohon_berversi(root)?;
    let id = folder_di_pohon(&tree, node, versi, versi_kini)?;
    let mut crumbs: Vec<(u32, String)> = Vec::new();
    let mut cur = id;
    loop {
        let nama = if cur == tree.root { teks(&tree.root_path) } else { tree.node(cur).name.to_string() };
        crumbs.push((cur.0, nama));
        match tree.node(cur).parent {
            Some(p) if cur != tree.root => cur = p,
            _ => break,
        }
    }
    crumbs.reverse();
    let kunci_node = jalur::kunci(&tree.path_of(id));
    let mut di_sini = tree.unreadable.iter().filter(|u| di_bawah_atau_sama(&jalur::kunci(&u.path), &kunci_node));
    let pertama = di_sini.next();
    let sebab_tak_terbaca = pertama.map(|u| u.reason.clone());
    let tidak_terbaca = pertama.map_or(0, |_| 1 + di_sini.count() as u32);

    let tersimpan = st.urutan.ambil(&tree, id, kunci_urut, desc);
    let urut = &tersimpan.anak;
    let items_total = urut.len();
    let limit = limit.unwrap_or(HALAMAN_ANAK).clamp(1, MAKS_ITEM_TAMPILAN);
    let pilih = pilih.and_then(|n| urut.iter().position(|&c| &*tree.node(c).name == n));
    let offset = pilih.map_or(offset, |i| i / limit * limit).min(items_total);
    let total = tree.node(id).size;

    let baris = |c: lega_core::NodeId, indeks: usize| {
        let n = tree.node(c);
        let path = tree.path_of(c);
        let sama_sekali = tidak_terbaca_sama_sekali(&tree, c);
        let alasan = sama_sekali.then(|| {
            let k = jalur::kunci(&path);
            tree.unreadable.iter().find(|u| jalur::kunci(&u.path) == k).map(|u| u.reason.clone())
        });
        ChildDto {
            id: Some(c.0),
            name: n.name.to_string(),
            is_dir: n.is_dir,
            size: n.size,
            files: n.files,
            mtime: waktu(n.mtime),
            category: kategori(n.category),
            share: if total == 0 { 0.0 } else { (n.size as f64 / total as f64) as f32 },
            other_count: 0,
            link: n.link,
            unreadable: sama_sekali,
            tidak_lengkap: !sama_sekali && tree.tak_lengkap(c),
            alasan: alasan.flatten(),
            indeks: Some(indeks),
            protected: is_protected(&path, &st.protect),
        }
    };

    let items = urut.iter().enumerate().skip(offset).take(limit).map(|(i, &c)| baris(c, i)).collect();
    // Treemap selalu menurut ukuran; jumlah petaknya terbatas (tiap anak yang tidak digabung >= 0,5%).
    let peta = tersimpan
        .peta
        .iter()
        .cloned()
        .map(|(v, posisi)| match v.id {
            Some(c) => ChildDto { other_count: v.other_count, ..baris(c, posisi.expect("petak beranak punya posisi")) },
            None => ChildDto {
                id: None,
                name: v.name,
                is_dir: false,
                size: v.size,
                files: v.files,
                mtime: waktu(v.mtime),
                category: kategori(v.category),
                share: v.share,
                other_count: v.other_count,
                link: false,
                unreadable: false,
                tidak_lengkap: v.tak_lengkap,
                alasan: None,
                indeks: None,
                protected: false,
            },
        })
        .collect();

    Ok(ChildrenViewDto {
        root: teks(&tree.root_path),
        versi: versi_kini,
        crumbs,
        node: id.0,
        total,
        unreadable: tidak_terbaca,
        node_unreadable: tidak_terbaca_sama_sekali(&tree, id),
        sebab_tak_terbaca,
        peta,
        items,
        offset,
        items_total,
        pilih,
    })
}

fn kategori(c: lega_core::Category) -> String {
    serde_json::to_value(c).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// Folder yang isinya gagal dibaca dan tidak ada satu pun yang tercatat.
fn tidak_terbaca_sama_sekali(tree: &Tree, id: lega_core::NodeId) -> bool {
    tree.node(id).unreadable && tree.children(id).is_empty()
}

/// Folder dan file yang tidak bisa dibaca di bawah `node` (R-4), dengan alasannya. Cakupannya sama dengan hitungan
/// `unreadable` pada `view_children`.
pub fn unreadable_list(st: &St, root: &str, node: Option<u32>, versi: Option<u64>) -> Result<UnreadableListDto, AppError> {
    let (tree, versi_kini) = st.pohon_berversi(root)?;
    let id = folder_di_pohon(&tree, node, versi, versi_kini)?;
    let kunci_node = jalur::kunci(&tree.path_of(id));
    let mut total = 0;
    let mut items = Vec::new();
    for u in tree.unreadable.iter().filter(|u| di_bawah_atau_sama(&jalur::kunci(&u.path), &kunci_node)) {
        total += 1;
        if items.len() < MAKS_ITEM_TAMPILAN {
            items.push(UnreadableDto { path: teks(&u.path), reason: u.reason.clone() });
        }
    }
    Ok(UnreadableListDto { total, items })
}

/// Tautan tidak pernah bisa dibuka (R-2).
fn folder_di_pohon(tree: &Tree, node: Option<u32>, versi: Option<u64>, versi_kini: u64) -> Result<lega_core::NodeId, AppError> {
    let Some(n) = node else { return Ok(tree.root) };
    if versi != Some(versi_kini) {
        return Err(AppError::new("pohon_berganti", "Hasil pindaian sudah diganti. Folder dibuka lagi dari awal."));
    }
    let id = lega_core::NodeId(n);
    if (n as usize) >= tree.nodes.len() || tree.is_removed(id) || !tree.node(id).is_dir || tree.node(id).link {
        return Err(AppError::new("node_tidak_ada", "Folder ini sudah tidak ada di hasil pindaian."));
    }
    Ok(id)
}

fn jenis_file(s: Option<&str>) -> Result<Option<FileKind>, AppError> {
    let Some(s) = s else { return Ok(None) };
    let k: String = s.chars().filter(|c| !matches!(c, '_' | ' ' | '-')).collect::<String>().to_lowercase();
    Ok(Some(match k.as_str() {
        "" | "semua" => return Ok(None),
        "video" => FileKind::Video,
        "arsip" => FileKind::Arsip,
        "imagedisk" => FileKind::ImageDisk,
        "installer" => FileKind::Installer,
        "gambar" => FileKind::Gambar,
        "dokumen" => FileKind::Dokumen,
        "teks" => FileKind::Teks,
        "audio" => FileKind::Audio,
        "lainnya" => FileKind::Lainnya,
        _ => return Err(AppError::new("jenis_tidak_dikenal", format!("Jenis file tidak dikenal: {s}"))),
    }))
}

/// File terbesar dari semua pohon terluar (R-11). `limit` bawaan dan batas atas 500.
pub fn top_files(st: &St, min_size: u64, kind: Option<&str>, limit: Option<usize>) -> Result<TopFilesDto, AppError> {
    let kind = jenis_file(kind)?;
    let pohon = st.pohon_terluar();
    let refs: Vec<&Tree> = pohon.iter().map(|(_, t)| &**t).collect();
    let n = limit.unwrap_or(BATAS_TOP_FILES).min(BATAS_TOP_FILES);
    let items = lega_core::top_files(&refs, n, min_size, kind, &st.protect)
        .into_iter()
        .map(|b| BigFileDto {
            root: pohon[b.tree_idx].0.clone(),
            id: b.id.0,
            path: teks(&b.path),
            size: b.size,
            kind: serde_json::to_value(b.kind).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
            mtime: waktu(b.mtime),
            protected: b.protected,
        })
        .collect();
    let mut total = 0u64;
    for t in &refs {
        for (i, n) in t.nodes.iter().enumerate() {
            if n.is_dir || n.link || n.size < min_size || t.is_removed(lega_core::NodeId(i as u32)) {
                continue;
            }
            if kind.is_some_and(|k| lega_core::file_kind_of(&n.name) != k) {
                continue;
            }
            total += 1;
        }
    }
    Ok(TopFilesDto { total, items })
}

// ---------------------------------------------------------------------------------------------
// Duplikat (R-13 sampai R-17)
// ---------------------------------------------------------------------------------------------

fn hex(h: &[u8; 32]) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

fn dto_grup(st: &AppState, g: &DupGroup) -> DupGroupDto {
    let nama = |i: usize| g.files.get(i).map(|f| teks(&f.path)).unwrap_or_default();
    DupGroupDto {
        id: hex(&g.hash),
        size: g.size,
        savings: g.savings,
        files_total: g.files.len(),
        files: g
            .files
            .iter()
            .take(MAKS_FILE_PER_GRUP)
            .map(|f| DupFileDto { path: teks(&f.path), size: f.size, mtime: waktu(f.mtime), created: waktu(f.created), protected: is_protected(&f.path, &st.protect) })
            .collect(),
        keep: SaranSimpanDto {
            terlama: nama(pick_keep(g, KeepRule::Terlama)),
            terbaru: nama(pick_keep(g, KeepRule::Terbaru)),
            path_terpendek: nama(pick_keep(g, KeepRule::PathTerpendek)),
        },
    }
}

/// Mulai pencarian duplikat di latar (hanya pohon terluar). Hasil sebelumnya dikosongkan.
pub fn start_dupes(st: &St, min_size: Option<u64>) -> Result<IdDto, AppError> {
    let id = st.id_baru();
    let ctl = Arc::new(DupCtl::default());
    #[cfg(test)]
    ctl.vertraging_ms.store(st.uji_vertraging_dup_ms.load(Ordering::Relaxed), Ordering::Relaxed);
    // Snapshot pohon dan pendaftaran pekerjaan dalam SATU kunci: penghapusan yang masuk sebelum ini sudah tercermin di
    // pohon, yang sesudahnya tercatat di `dihapus` (tidak ada celah di antaranya).
    let pohon = {
        let mut g = st.kunci();
        if g.dup.job.is_some() {
            return Err(AppError::new("duplikat_berjalan", "Pencarian duplikat sedang berjalan. Tunggu sampai selesai atau batalkan dulu."));
        }
        let pohon = g.terluar();
        if pohon.is_empty() {
            return Err(AppError::new("tidak_ada_pindaian", "Belum ada hasil pindaian. Pindai drive atau folder dulu."));
        }
        let gen_mulai = g.tree_gen;
        g.dup.job = Some(JobDup { id, ctl: ctl.clone(), gen_mulai });
        g.dup.mengalir.clear();
        g.dup.akhir.clear();
        g.dup.dihapus.clear();
        pohon
    };
    let min = min_size.unwrap_or(MIN_SIZE_BAWAAN).max(1);
    let st2 = st.clone();
    let mulai = std::thread::Builder::new().name("lega-duplikat".into()).spawn(move || jalankan_dupes(&st2, id, &pohon, min, &ctl));
    if mulai.is_err() {
        st.kunci().dup.job = None;
        return Err(AppError::new("gagal", "Pencarian duplikat tidak bisa dimulai. Coba lagi."));
    }
    Ok(IdDto { id })
}

fn jalankan_dupes(st: &St, id: u64, pohon: &[(String, Arc<Tree>)], min: u64, ctl: &DupCtl) {
    let refs: Vec<&Tree> = pohon.iter().map(|(_, t)| &**t).collect();
    let gerbang = GerbangProgres::standar();
    let em = st.em.clone();
    // Progres terakhir sering tertahan gerbang, jadi jumlah yang dilewati dicatat di sini dan ikut di `done`.
    let dilewati = AtomicU64::new(0);
    let hasil = catch_unwind(AssertUnwindSafe(|| {
        find_duplicates(
            &refs,
            min,
            &st.protect,
            ctl,
            &|p| {
                dilewati.store(p.skipped, Ordering::Relaxed);
                if gerbang.boleh() {
                    let mut v = serde_json::to_value(p).unwrap_or_else(|_| json!({}));
                    v["id"] = json!(id);
                    em.emit(DUPES_PROGRESS, v);
                }
            },
            &|g| {
                // Anggota yang sudah dihapus selagi pencarian berjalan tidak boleh disimpan atau dipancarkan.
                let g = {
                    let mut k = st.kunci();
                    let mut g = g.clone();
                    if !k.dup.dihapus.is_empty() {
                        g.files.retain(|f| !tercakup(&jalur::kunci(&f.path), &k.dup.dihapus));
                        g.savings = g.size.saturating_mul(g.files.len().saturating_sub(1) as u64);
                    }
                    if g.files.len() < 2 {
                        return;
                    }
                    k.dup.mengalir.push(g.clone());
                    g
                };
                em.emit(DUPES_GROUP, json!({ "id": id, "group": dto_grup(st, &g) }));
            },
        )
    }));
    let (ok, dibatalkan, basi, jumlah, pesan) = {
        let mut g = st.kunci();
        let gen_mulai = g.dup.job.as_ref().map_or(0, |j| j.gen_mulai);
        let basi = g.tree_gen != gen_mulai;
        let r = match hasil {
            Ok(Ok(mut akhir)) if !basi => {
                // Salinan yang dihapus selagi pencarian berjalan tidak boleh muncul lagi.
                let dihapus = std::mem::take(&mut g.dup.dihapus);
                for gr in &mut akhir {
                    gr.files.retain(|f| !tercakup(&jalur::kunci(&f.path), &dihapus));
                    gr.savings = gr.size.saturating_mul(gr.files.len().saturating_sub(1) as u64);
                }
                akhir.retain(|gr| gr.files.len() >= 2);
                let n = akhir.len();
                g.dup.akhir = akhir;
                (true, false, false, n, None)
            }
            Ok(Ok(_)) => (false, false, true, 0, Some("Hasil pindaian berubah selama pencarian. Cari duplikat lagi.".to_string())),
            Ok(Err(Cancelled)) => (false, true, false, 0, Some("Pencarian duplikat dibatalkan".to_string())),
            Err(_) => (false, false, false, 0, Some("Pencarian duplikat berhenti tak terduga".to_string())),
        };
        // Grup yang dialirkan sebelum pembatalan dibuang (find_duplicates mewajibkannya).
        g.dup.mengalir.clear();
        g.dup.dihapus.clear();
        if g.dup.job.as_ref().is_some_and(|j| j.id == id) {
            g.dup.job = None;
        }
        r
    };
    let skipped = ok.then(|| dilewati.load(Ordering::Relaxed));
    em.emit(DUPES_DONE, json!({ "id": id, "ok": ok, "dibatalkan": dibatalkan, "basi": basi, "groups": jumlah, "skipped": skipped, "pesan": pesan }));
}

pub fn pause_dupes(st: &St, paused: bool) -> bool {
    match &st.kunci().dup.job {
        Some(j) => {
            j.ctl.paused.store(paused, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

pub fn cancel_dupes(st: &St) -> bool {
    match &st.kunci().dup.job {
        Some(j) => {
            j.ctl.cancel.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// Halaman grup duplikat, terurut penghematan terbesar (R-16). Selagi pencarian berjalan, yang tampil hanya grup
/// yang sudah pasti (R-15) dan urutannya bisa berubah.
pub fn dup_groups(st: &St, offset: usize, limit: usize) -> DupPageDto {
    let (mut grup, pekerjaan) = {
        let g = st.kunci();
        let pekerjaan = g.dup.job.as_ref().map(|j| (j.id, j.ctl.paused.load(Ordering::SeqCst)));
        (if pekerjaan.is_some() { g.dup.mengalir.clone() } else { g.dup.akhir.clone() }, pekerjaan)
    };
    grup.sort_by(|a, b| b.savings.cmp(&a.savings).then(b.size.cmp(&a.size)).then_with(|| a.files.first().map(|f| &f.path).cmp(&b.files.first().map(|f| &f.path))));
    let limit = limit.clamp(1, GRUP_MAKS);
    DupPageDto {
        total: grup.len(),
        total_savings: grup.iter().map(|g| g.savings).sum(),
        berjalan: pekerjaan.is_some(),
        id: pekerjaan.map(|(id, _)| id),
        dijeda: pekerjaan.is_some_and(|(_, d)| d),
        groups: grup.iter().skip(offset).take(limit).map(|g| dto_grup(st, g)).collect(),
    }
}

/// Buang duplikat dengan menyimpan tepat satu salinan per grup (R-17). Lewat `removal_targets` di lega-core; layar
/// Duplikat wajib memakai ini, bukan `delete_items`.
pub fn delete_duplicates(st: &St, pilihan: &[PilihanDuplikat]) -> Result<OpReportDto, AppError> {
    let j = st.jurnal()?.clone();
    let _kunci = st.ambil_kunci_operasi()?;
    if pilihan.is_empty() {
        return Err(AppError::new("tidak_ada_pilihan", "Pilih salinan yang disimpan dulu."));
    }
    let grup = st.semua_grup();
    let mut terlihat: HashSet<&str> = HashSet::new();
    let mut targets: Vec<Target> = Vec::new();
    let mut simpan: Vec<Vec<String>> = Vec::new();
    for p in pilihan {
        if !terlihat.insert(p.group.as_str()) {
            return Err(AppError::new("grup_ganda", "Satu grup tidak boleh muncul dua kali dalam satu permintaan."));
        }
        let Some(g) = grup.iter().find(|g| hex(&g.hash) == p.group) else {
            return Err(AppError::new("grup_tidak_ada", "Grup duplikat ini sudah tidak ada. Muat ulang daftar."));
        };
        let k = jalur::dari_frontend(&p.keep).map(|x| jalur::kunci(&x)).ok();
        let Some(idx) = k.as_ref().and_then(|k| g.files.iter().position(|f| &jalur::kunci(&f.path) == k)) else {
            return Err(AppError::new("salinan_tidak_dikenal", "Salinan yang disimpan bukan bagian dari grup ini."));
        };
        simpan.push(jalur::kunci(&g.files[idx].path));
        targets.extend(removal_targets(g, idx)?);
    }
    // Pagar terakhir R-17: salinan yang disimpan tidak boleh ikut jadi target.
    let kunci_target: HashSet<Vec<String>> = targets.iter().map(|t| jalur::kunci(&t.path)).collect();
    if simpan.iter().any(|k| kunci_target.contains(k)) {
        return Err(AppError::new("salinan_semua", "Salinan yang disimpan tidak boleh ikut dihapus."));
    }
    let refs: Vec<&Path> = targets.iter().map(|t| t.path.as_path()).collect();
    st.tolak_terlindungi(&refs)?;
    _kunci.mulai_ubah(targets.iter().map(|t| t.path.clone()).collect());
    let rep = st.berkas.recycle(targets, &st.protect, &j)?;
    Ok(selesai_operasi(st, &rep, &[], false))
}

/// Pembaca identitas fisik file (diganti di test).
pub type PembacaId = Arc<dyn Fn(&Path) -> IdentitasFile + Send + Sync>;

/// Batas waktu pemeriksaan identitas fisik di `tolak_semua_salinan`.
pub const BATAS_PERIKSA_ID: std::time::Duration = std::time::Duration::from_secs(5);

/// R-17: permintaan hapus yang memuat semua salinan satu grup ditolak (untuk `delete_items` dan karantina).
fn tolak_semua_salinan(st: &AppState, targets: &[Terpilih]) -> Result<(), AppError> {
    periksa_semua_salinan(&st.semua_grup(), targets, Arc::new(lega_core::scan::rincian_file), BATAS_PERIKSA_ID)
}

/// Target yang bisa jadi alias fisik sebuah salinan.
struct Kandidat {
    path: PathBuf,
    /// Tercatat 0 B di pohon: nama kedua sebuah hardlink, atau file yang memang kosong (dibedakan dari panjangnya di disk).
    nol: bool,
}

/// Satu grup yang belum diputuskan: file grup yang belum cocok menurut path, dan target lain yang bisa jadi alias-nya.
struct Belum {
    file: Vec<PathBuf>,
    kandidat: Vec<Kandidat>,
}

/// R-17: tolak bila permintaan akan menghapus SEMUA salinan satu grup, juga lewat alias fisik (hardlink, `subst`, junction).
///
/// Disaring di memori dulu, grup yang tidak mungkin tertutup dilewati tanpa menyentuh disk:
/// - Kandidat alias hanya file biasa: folder dan tautan tidak pernah jadi alias sebuah salinan (menghapus tautan tidak
///   menghapus targetnya). Ukurannya harus sama dengan grup, atau 0 B bila grup >= [`HARDLINK_MIN`]: pemindai mencatat nama
///   kedua hardlink sebagai 0 B hanya mulai ukuran itu (R-3).
/// - Salinan di dalam folder yang ikut dipilih dihitung tertutup bila ada salinan lain yang dipilih langsung. Memilih
///   folder saja tetap boleh walau memuat semua salinan (menghapus folder dari Peta Disk).
///
/// Identitas hanya dibaca untuk yang belum diputuskan, dengan batas waktu. Identitas tak terbaca atau waktu habis =
/// ditolak (gagal tertutup), kecuali file 0 B yang di disk memang kosong: itu bukan salinan apa pun.
pub fn periksa_semua_salinan(grup: &[lega_core::DupGroup], targets: &[Terpilih], baca_id: PembacaId, batas: std::time::Duration) -> Result<(), AppError> {
    let dipilih: HashSet<Vec<String>> = targets.iter().map(|t| jalur::kunci(&t.path)).collect();
    let folder: HashSet<Vec<String>> = targets.iter().filter(|t| t.is_dir && !t.link).map(|t| jalur::kunci(&t.path)).collect();
    let berkas: Vec<&Terpilih> = targets.iter().filter(|t| !t.is_dir && !t.link).collect();
    let mut per_ukuran: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    for t in &berkas {
        *per_ukuran.entry(t.size).or_default() += 1;
    }
    let jumlah = |n: u64| per_ukuran.get(&n).copied().unwrap_or(0);
    let tolak = || AppError::new("salinan_semua", "Pilihan ini akan menghapus semua salinan dari satu grup duplikat. Sisakan satu salinan, atau pakai layar Duplikat.");
    let mut perlu_id: Vec<Belum> = Vec::new();
    for g in grup {
        let sama = jumlah(g.size);
        let nol_bisa = g.size >= HARDLINK_MIN;
        let cukup = sama + if nol_bisa { jumlah(0) } else { 0 } >= g.files.len();
        if g.files.len() < 2 || !(cukup || sama > 0 && !folder.is_empty()) {
            continue;
        }
        let kunci_grup: Vec<(Vec<String>, &PathBuf)> = g.files.iter().map(|f| (jalur::kunci(&f.path), &f.path)).collect();
        let ada_langsung = kunci_grup.iter().any(|(k, _)| dipilih.contains(k));
        let file: Vec<PathBuf> = kunci_grup
            .iter()
            .filter(|(k, _)| !dipilih.contains(k) && !(ada_langsung && tercakup(k, &folder)))
            .map(|(_, p)| (*p).clone())
            .collect();
        if file.is_empty() {
            return Err(tolak());
        }
        let kandidat: Vec<Kandidat> = berkas
            .iter()
            .filter(|t| t.size == g.size || (nol_bisa && t.size == 0))
            .filter(|t| {
                let k = jalur::kunci(&t.path);
                !kunci_grup.iter().any(|(x, _)| *x == k)
            })
            .map(|t| Kandidat { path: t.path.clone(), nol: t.size == 0 })
            .collect();
        // Setiap file yang belum cocok butuh satu target lain sebagai alias-nya.
        if kandidat.len() >= file.len() {
            perlu_id.push(Belum { file, kandidat });
        }
    }
    if perlu_id.is_empty() {
        return Ok(());
    }
    // Pembacaan identitas di thread terpisah dengan batas waktu: disk atau jaringan yang macet tidak menahan kunci operasi.
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("lega-periksa-id".into()).spawn(move || {
        let _ = tx.send(identitas_menutup(&perlu_id, &*baca_id));
    });
    match rx.recv_timeout(batas) {
        Ok(Ok(true)) => Err(tolak()),
        Ok(Ok(false)) => Ok(()),
        Ok(Err(pesan)) => Err(AppError::new("salinan_tak_terperiksa", pesan)),
        Err(_) => Err(AppError::new("salinan_tak_terperiksa", "Pemeriksaan salinan duplikat terlalu lama (drive tidak menjawab), jadi tidak ada yang dihapus. Coba lagi.")),
    }
}

/// `Ok(true)` bila ada grup yang semua file belum-cocok-menurut-path-nya ternyata alias fisik dari targetnya.
fn identitas_menutup(perlu: &[Belum], baca_id: &dyn Fn(&Path) -> IdentitasFile) -> Result<bool, String> {
    let gagal = |p: &Path| format!("Identitas {} tidak bisa dibaca, jadi tidak bisa dipastikan bahwa satu salinan tersisa. Tidak ada yang dihapus.", p.display());
    let mut cache: std::collections::HashMap<PathBuf, IdentitasFile> = std::collections::HashMap::new();
    let mut baca = |p: &PathBuf| *cache.entry(p.clone()).or_insert_with(|| baca_id(p));
    for b in perlu {
        let mut ids: HashSet<(u32, u64)> = HashSet::new();
        for t in &b.kandidat {
            let i = baca(&t.path);
            if t.nol && i.panjang == Some(0) {
                continue; // memang file kosong, bukan nama kedua
            }
            ids.insert(i.id.ok_or_else(|| gagal(&t.path))?);
        }
        if ids.is_empty() {
            continue;
        }
        let mut semua = true;
        for f in &b.file {
            if !ids.contains(&baca(f).id.ok_or_else(|| gagal(f))?) {
                semua = false;
                break;
            }
        }
        if semua {
            return Ok(true);
        }
    }
    Ok(false)
}

// ---------------------------------------------------------------------------------------------
// Cari (R-19 sampai R-22)
// ---------------------------------------------------------------------------------------------

fn opsi_inti(o: &SearchOptsDto) -> SearchOpts {
    SearchOpts {
        fuzzy: o.fuzzy,
        archives: o.archives,
        drives: o.drives.as_ref().map(|d| d.iter().map(PathBuf::from).collect()),
        kind: match o.kind {
            KindDto::Semua => KindFilter::Semua,
            KindDto::File => KindFilter::File,
            KindDto::Folder => KindFilter::Folder,
        },
    }
}

fn dto_hit(roots: &[(String, Arc<Tree>)], h: &Hit, ctx: &ProtectCtx) -> HitDto {
    HitDto {
        protected: is_protected(&h.path, ctx),
        unreadable: roots[h.tree_idx].1.node(h.id).unreadable,
        tidak_lengkap: roots[h.tree_idx].1.tak_lengkap(h.id),
        root: roots[h.tree_idx].0.clone(),
        id: h.id.0,
        path: teks(&h.path),
        is_dir: h.is_dir,
        size: h.size,
        group: match h.group {
            MatchGroup::Nama => "nama",
            MatchGroup::Mirip => "mirip",
            MatchGroup::Arsip => "arsip",
        }
        .to_string(),
        score: h.score,
        archive_hits: h.archive_hits,
        archive_note: h.archive_note.clone(),
        relevant: h.relevant,
    }
}

/// Cari nama (kelompok 1 dan 2). Hasil dihalaman; `id` naik tiap panggilan supaya hasil lama bisa dibedakan, `hasil` sama
/// untuk halaman yang berasal dari satu pencarian. Pencarian berikutnya membatalkan yang masih berjalan ("digantikan").
pub fn search(st: &St, kw: &str, opts: SearchOptsDto, offset: Option<usize>, limit: Option<usize>) -> Result<SearchResultDto, AppError> {
    let id = st.id_baru();
    let pohon = st.pohon_terluar();
    let (nomor, hasil) = st
        .cari
        .ambil(&pohon, kw, &opsi_inti(&opts))
        .ok_or_else(|| AppError::new("digantikan", "Pencarian digantikan oleh pencarian baru"))?;
    let [nama, mirip] = hasil.per_kelompok;
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(HIT_BAWAAN).clamp(1, HIT_MAKS);
    let refs: Vec<&Tree> = pohon.iter().map(|(_, t)| &**t).collect();
    Ok(SearchResultDto {
        id,
        hasil: nomor,
        total: hasil.len(),
        per_kelompok: PerKelompokDto { nama, mirip, arsip: 0 },
        offset,
        hits: hasil.halaman(&refs, offset, limit).iter().map(|h| dto_hit(&pohon, h, &st.protect)).collect(),
    })
}

/// Periksa isi arsip di latar (kelompok 3, R-21). Pencarian baru membatalkan yang lama; semua event membawa `id`.
pub fn start_archive_search(st: &St, kw: &str, opts: SearchOptsDto) -> Result<IdDto, AppError> {
    let pohon = st.pohon_terluar();
    if pohon.is_empty() {
        return Err(AppError::new("tidak_ada_pindaian", "Belum ada hasil pindaian. Pindai drive atau folder dulu."));
    }
    if !opts.archives {
        return Err(AppError::new("opsi_arsip_mati", "Nyalakan opsi periksa isi arsip dulu."));
    }
    let id = st.id_baru();
    let cancel = Arc::new(AtomicBool::new(false));
    let digantikan = Arc::new(AtomicBool::new(false));
    {
        let mut g = st.kunci();
        if let Some(lama) = g.arsip.take() {
            lama.digantikan.store(true, Ordering::SeqCst);
            lama.cancel.store(true, Ordering::SeqCst);
        }
        g.arsip = Some(JobArsip { id, cancel: cancel.clone(), digantikan: digantikan.clone() });
    }
    let (st2, kw, o) = (st.clone(), kw.to_string(), opsi_inti(&opts));
    let mulai = std::thread::Builder::new().name("lega-arsip".into()).spawn(move || jalankan_arsip(&st2, id, &pohon, &kw, &o, &cancel, &digantikan));
    if mulai.is_err() {
        let mut g = st.kunci();
        if g.arsip.as_ref().is_some_and(|j| j.id == id) {
            g.arsip = None;
        }
        return Err(AppError::new("gagal", "Pencarian arsip tidak bisa dimulai. Coba lagi."));
    }
    Ok(IdDto { id })
}

fn jalankan_arsip(st: &St, id: u64, pohon: &[(String, Arc<Tree>)], kw: &str, o: &SearchOpts, cancel: &AtomicBool, digantikan: &AtomicBool) {
    let refs: Vec<&Tree> = pohon.iter().map(|(_, t)| &**t).collect();
    let gerbang = GerbangProgres::standar();
    let em = st.em.clone();
    let hasil = catch_unwind(AssertUnwindSafe(|| {
        lega_core::archive::search_archives(
            &refs,
            kw,
            o,
            TGZ_LIMIT_BAWAAN,
            &|selesai, total| {
                if gerbang.boleh() {
                    em.emit(ARCHIVE_PROGRESS, json!({ "id": id, "selesai": selesai, "total": total }));
                }
            },
            cancel,
        )
    }));
    let dibatalkan = cancel.load(Ordering::SeqCst);
    {
        let mut g = st.kunci();
        if g.arsip.as_ref().is_some_and(|j| j.id == id) {
            g.arsip = None;
        }
    }
    match hasil {
        // Dibatalkan pengguna: hit yang sudah ketemu tetap dikirim, ditandai tidak lengkap. Pencarian yang digantikan
        // oleh yang baru tidak mengirim apa pun (hasilnya sudah tidak relevan).
        Ok(hits) if !digantikan.load(Ordering::SeqCst) => {
            for batch in hits.chunks(BATCH_HIT_ARSIP) {
                let v: Vec<HitDto> = batch.iter().map(|h| dto_hit(pohon, h, &st.protect)).collect();
                em.emit(ARCHIVE_HIT, json!({ "id": id, "hits": v }));
            }
            let pesan = dibatalkan.then_some("Pencarian arsip dibatalkan; hasilnya belum lengkap");
            em.emit(ARCHIVE_DONE, json!({ "id": id, "ok": !dibatalkan, "dibatalkan": dibatalkan, "tidak_lengkap": dibatalkan, "total": hits.len(), "pesan": pesan }));
        }
        Ok(_) => em.emit(ARCHIVE_DONE, json!({ "id": id, "ok": false, "dibatalkan": true, "tidak_lengkap": true, "total": 0, "pesan": "Pencarian arsip digantikan oleh pencarian baru" })),
        Err(_) => em.emit(ARCHIVE_DONE, json!({ "id": id, "ok": false, "dibatalkan": false, "tidak_lengkap": true, "total": 0, "pesan": "Pencarian arsip berhenti tak terduga" })),
    }
}

pub fn cancel_archive_search(st: &St) -> bool {
    match &st.kunci().arsip {
        Some(j) => {
            j.cancel.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Operasi berkas (R-23 sampai R-35)
// ---------------------------------------------------------------------------------------------

fn tujuan_inti(d: DestDto) -> Result<Dest, AppError> {
    Ok(match d {
        DestDto::Ada { path } => Dest::Existing(jalur::dari_frontend(&path)?),
        DestDto::Baru { induk, nama } => Dest::New { parent: jalur::dari_frontend(&induk)?, name: nama },
    })
}

/// Hasil operasi: pohon diperbarui, drive dibaca ulang di latar, laporan ke frontend.
fn selesai_operasi(st: &AppState, rep: &lega_core::ops::OpReport, tandai: &[PathBuf], urungkan: bool) -> OpReportDto {
    let HasilTerap { perlu, dibuang } = st.terapkan_laporan(rep, tandai, urungkan);
    st.drives.poll_sekali();
    OpReportDto::dari(rep, perlu, dibuang)
}

/// Rencana pindah untuk dialog (R-26). Hanya membaca.
pub fn plan_move(st: &St, paths: &[String], dest: DestDto) -> Result<lega_core::ops::movefs::MovePlan, AppError> {
    let targets = st.resolve_targets(paths)?;
    let refs: Vec<&Path> = targets.iter().map(|t| t.path.as_path()).collect();
    st.tolak_terlindungi(&refs)?;
    let d = tujuan_inti(dest)?;
    st.tolak_terlindungi(&[d.dir().as_path()])?;
    Ok(lega_core::ops::movefs::plan_move(&targets, &d, &st.protect))
}

/// Pindahkan item (R-23 sampai R-27). Bisa dibatalkan lewat [`cancel_move`]; progres lewat `move://progress`.
pub fn move_items(st: &St, paths: &[String], dest: DestDto) -> Result<OpReportDto, AppError> {
    let j = st.jurnal()?.clone();
    let _kunci = st.ambil_kunci_operasi()?;
    let targets = st.resolve_targets(paths)?;
    let refs: Vec<&Path> = targets.iter().map(|t| t.path.as_path()).collect();
    st.tolak_terlindungi(&refs)?;
    let d = tujuan_inti(dest)?;
    let dir = d.dir();
    st.tolak_terlindungi(&[dir.as_path()])?;
    let batal = Arc::new(AtomicBool::new(false));
    st.pasang_bendera_batal_pindah(batal.clone());
    let gerbang = GerbangProgres::standar();
    let em = st.em.clone();
    _kunci.mulai_ubah(targets.iter().map(|t| t.path.clone()).chain(std::iter::once(dir.clone())).collect());
    let item = std::cell::Cell::new((0u64, 0u64));
    let rep = st.berkas.move_items(
        targets,
        &d,
        &st.protect,
        &j,
        // `selesai` dan `total` dalam byte; `item_*` menghitung item.
        &|selesai, total| {
            // Panggilan akhir (selesai == total) selalu dikirim supaya UI tidak berhenti di 90%.
            if selesai >= total || gerbang.boleh() {
                let (item_selesai, item_total) = item.get();
                em.emit(MOVE_PROGRESS, json!({ "selesai": selesai, "total": total, "item_selesai": item_selesai, "item_total": item_total }));
            }
        },
        &|selesai, total| item.set((selesai, total)),
        &batal,
    )?;
    let ada_pindah = !rep.done.is_empty();
    if ada_pindah {
        st.terakhir.tambah(&teks(&dir));
    }
    // Tujuan kini berisi item baru yang tidak ada di pohon manapun yang memuatnya.
    let tandai: Vec<PathBuf> = if ada_pindah { vec![dir] } else { Vec::new() };
    Ok(selesai_operasi(st, &rep, &tandai, false))
}

pub fn cancel_move(st: &St) -> bool {
    match &st.kunci().batal_pindah {
        Some(b) => {
            b.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

fn hapus_umum(st: &St, paths: &[String], karantina: bool) -> Result<OpReportDto, AppError> {
    let j = st.jurnal()?.clone();
    let _kunci = st.ambil_kunci_operasi()?;
    let terpilih = st.selesaikan(paths)?;
    let refs: Vec<&Path> = terpilih.iter().map(|t| t.path.as_path()).collect();
    st.tolak_terlindungi(&refs)?;
    tolak_semua_salinan(st, &terpilih)?;
    let targets: Vec<Target> = terpilih.into_iter().map(Target::from).collect();
    _kunci.mulai_ubah(targets.iter().map(|t| t.path.clone()).collect());
    let rep = if karantina { st.berkas.quarantine(targets, &st.protect, &j, sekarang())? } else { st.berkas.recycle(targets, &st.protect, &j)? };
    // Karantina menaruh item di `.lega-karantina` pada root drive: pohon pindaian drive itu tidak memuatnya.
    let tandai: Vec<PathBuf> = if karantina { rep.done.iter().filter_map(|i| crate::sistem::akar_drive(&i.from)).collect() } else { Vec::new() };
    Ok(selesai_operasi(st, &rep, &tandai, false))
}

/// Hapus ke Recycle Bin (R-28). Path terlindungi menolak seluruh permintaan (R-12).
pub fn delete_items(st: &St, paths: &[String]) -> Result<OpReportDto, AppError> {
    hapus_umum(st, paths, false)
}

/// Karantina (R-32): untuk drive tanpa Recycle Bin atau file yang terlalu besar untuknya (R-28a).
pub fn quarantine_items(st: &St, paths: &[String]) -> Result<OpReportDto, AppError> {
    hapus_umum(st, paths, true)
}

/// Kosongkan seluruh Recycle Bin satu drive (R-31a, permanen; dialog konfirmasi ada di UI).
/// `harap` = yang disebut dialog; bin dibaca ulang dan ditolak bila berbeda, sebelum apa pun dihapus. Jendela yang
/// tersisa: antara pembacaan ini dan `SHEmptyRecycleBinW`.
pub fn empty_recycle_bin(st: &St, drive: &str, harap: &BinDiharapkan) -> Result<FreedDto, AppError> {
    let root = jalur::root_drive(drive).ok_or_else(|| AppError::path_tidak_valid("pilih root drive, misalnya D:\\"))?;
    let j = st.jurnal()?.clone();
    let _kunci = st.ambil_kunci_operasi()?;
    let info = st.berkas.info_drive(&root)?;
    cek_isi_bin(info.as_ref(), harap)?;
    let h = st.berkas.empty_recycle(&root, &j)?;
    st.drives.poll_sekali();
    Ok(FreedDto { freed: h.freed, bytes: h.bytes, peringatan: h.peringatan })
}

/// Kosongkan karantina satu operasi (R-31, permanen; dialog konfirmasi ada di UI).
/// `sidik` = kumpulan item yang disebut dialog ([`operation_contents`]); bila sudah berubah, ditolak.
pub fn empty_quarantine(st: &St, op_id: u64, sidik: &str) -> Result<FreedDto, AppError> {
    let j = st.jurnal()?.clone();
    let _kunci = st.ambil_kunci_operasi()?;
    // Isi nyatanya dibaca di bawah kunci operasi, dibandingkan dengan yang disebut dialog, dan hanya itu yang dihapus.
    let periksa = periksa_karantina(op_id, &j, &AtomicBool::new(false))?.ok_or_else(|| AppError::new("dibatalkan", "Pemeriksaan karantina dibatalkan"))?;
    cek_sidik(periksa.isi(), sidik)?;
    if let Some(OpKind::Karantina { root }) = j.get(op_id).ok().flatten().map(|e| e.kind) {
        _kunci.mulai_ubah(vec![root]);
    }
    let h = st.berkas.empty_quarantine(&periksa, &st.protect, &j);
    // Juga sesudah gagal sebagian: sebagian sudah terhapus (R-30).
    if matches!(h, Ok(_) | Err(OpError::SebagianGagal { .. }))
        && let Some(OpKind::Karantina { root }) = j.get(op_id).ok().flatten().map(|e| e.kind)
    {
        st.tandai_perlu_pindai(&[root]);
    }
    let h = h?;
    st.drives.poll_sekali();
    Ok(FreedDto { freed: h.freed, bytes: h.bytes, peringatan: h.peringatan })
}

pub fn history(st: &St, offset: usize, limit: usize) -> Result<HistoryPageDto, AppError> {
    let j = st.jurnal()?;
    let semua = j.list().map_err(|e| AppError::new("riwayat_tidak_terbaca", format!("Riwayat tidak terbaca ({})", e.raw_os_error().map_or("kode tidak diketahui".into(), |c| format!("kode {c}")))))?;
    let limit = limit.clamp(1, RIWAYAT_MAKS);
    Ok(HistoryPageDto { total: semua.len(), items: semua.iter().skip(offset).take(limit).map(HistoryRowDto::dari).collect() })
}

/// Jumlah, ukuran, sampel, dan sidik item yang akan terkena bila entri ini dikosongkan atau diurungkan sekarang.
/// Sumber angka dialog konfirmasinya. Karantina ditelusuri dari disk, jadi bisa lama: [`cancel_operation_contents`]
/// dengan `token` yang sama menghentikannya.
pub fn operation_contents(st: &St, op_id: u64, token: u64) -> Result<IsiDto, AppError> {
    let batal = bendera_isi(st, token);
    let hasil = st.jurnal().and_then(|j| Ok(isi_operasi(op_id, j, &batal)?));
    st.batal_isi.lock().unwrap_or_else(|p| p.into_inner()).remove(&token);
    hasil?.map(IsiDto::from).ok_or_else(|| AppError::new("dibatalkan", "Penghitungan dibatalkan"))
}

/// Boleh datang sebelum penelusurannya mulai: benderanya sudah terpasang saat dimulai.
pub fn cancel_operation_contents(st: &St, token: u64) {
    bendera_isi(st, token).store(true, Ordering::Relaxed);
}

fn bendera_isi(st: &St, token: u64) -> Arc<AtomicBool> {
    st.batal_isi.lock().unwrap_or_else(|p| p.into_inner()).entry(token).or_default().clone()
}

pub fn history_items(st: &St, op_id: u64, offset: usize, limit: usize) -> Result<ItemsPageDto, AppError> {
    let j = st.jurnal()?;
    let e = j
        .get(op_id)
        .map_err(|_| AppError::new("riwayat_tidak_terbaca", "Riwayat tidak terbaca"))?
        .ok_or_else(|| AppError::new("entri_tidak_ada", format!("Entri riwayat {op_id} tidak ditemukan")))?;
    let limit = limit.clamp(1, RIWAYAT_MAKS);
    Ok(ItemsPageDto { total: e.items.len(), items: e.items.iter().skip(offset).take(limit).map(OpItemDto::from).collect() })
}

/// Urungkan satu entri, atau (`None`) entri terbaru yang masih bisa diurungkan (R-35). Tidak ada Redo.
pub fn undo(st: &St, op_id: Option<u64>) -> Result<OpReportDto, AppError> {
    let j = st.jurnal()?.clone();
    let _kunci = st.ambil_kunci_operasi()?;
    let id = match op_id {
        Some(i) => i,
        None => j
            .list()
            .map_err(|_| AppError::new("riwayat_tidak_terbaca", "Riwayat tidak terbaca"))?
            .iter()
            .find(|e| matches!(e.status, OpStatus::Selesai | OpStatus::TidakSelesai))
            .map(|e| e.id)
            .ok_or_else(|| AppError::new("tidak_ada_yang_diurungkan", "Tidak ada operasi yang bisa diurungkan."))?,
    };
    if let Some(e) = j.get(id).ok().flatten() {
        _kunci.mulai_ubah(e.items.iter().flat_map(|i| std::iter::once(i.from.clone()).chain(i.to.clone())).collect());
    }
    let rep = st.berkas.undo(id, &j)?;
    // File kembali ke tempat asalnya: pohon yang memuatnya tidak lagi cocok dengan disk.
    let tandai: Vec<PathBuf> = rep.done.iter().flat_map(|i| i.to.clone().into_iter().chain(std::iter::once(i.from.clone()))).collect();
    Ok(selesai_operasi(st, &rep, &tandai, true))
}

// ---------------------------------------------------------------------------------------------
// Pratinjau dan Shell (R-36 sampai R-38)
// ---------------------------------------------------------------------------------------------

/// Pratinjau satu file yang ada di pohon pindaian. Menunggu paling lama beberapa detik: panggil dari thread pekerja.
/// Foto, PDF, dan media dikembalikan sebagai path; frontend memuatnya lewat skema `lega` (`skema.rs`), yang memeriksa
/// ulang tiap permintaan.
pub fn preview(st: &St, path: &str, kw: Option<&str>, entry: Option<&str>) -> Result<PreviewResultDto, AppError> {
    let t = st.selesaikan(&[path.to_string()])?.remove(0);
    let hasil = lega_core::preview::preview(&t.path, kw, entry);
    // Foto dan PDF dimuat utuh lewat skema `lega` (tanpa Range); di atas plafon tidak dimuat, UI cukup menampilkan keterangan.
    let hasil = match &hasil {
        lega_core::preview::Preview::Gambar { path, .. } | lega_core::preview::Preview::Pdf { path }
            if std::fs::metadata(path).is_ok_and(|m| m.len() > crate::skema::MAKS_UTUH) =>
        {
            lega_core::preview::Preview::Meta { note: format!("File ini lebih besar dari {} MB, jadi tidak ditampilkan di pratinjau. Gunakan Buka untuk melihatnya.", crate::skema::MAKS_UTUH / (1024 * 1024)) }
        }
        _ => hasil,
    };
    Ok(PreviewResultDto {
        preview: hasil,
        ukuran: t.size,
        mtime: waktu(t.mtime),
        jenis: serde_json::to_value(lega_core::file_kind_of(&t.name)).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
    })
}

/// Path yang boleh dibuka atau ditampilkan: node di pohon (juga akar pindaian) atau path yang tercatat di Riwayat
/// (supaya file yang sudah dipindah bisa ditunjukkan di tempat barunya).
pub(crate) fn izinkan_buka(st: &AppState, path: &str) -> Result<PathBuf, AppError> {
    let p = jalur::dari_frontend(path)?;
    match st.selesaikan(&[path.to_string()]) {
        Ok(mut v) => return Ok(v.remove(0).path),
        Err(e) if e.kode == "akar_pindaian" => return Ok(p),
        Err(e) if e.kode == "path_tidak_dipindai" => {}
        Err(e) => return Err(e),
    }
    let k = jalur::kunci(&p);
    if let Ok(j) = st.jurnal()
        && let Ok(entri) = j.list()
    {
        let cocok = |x: &Path| jalur::kunci(x) == k;
        for e in &entri {
            // `to` entri Recycle adalah id Recycle Bin, bukan path.
            let to_path = !matches!(e.kind, OpKind::Recycle);
            for it in &e.items {
                if cocok(&it.from) || (to_path && it.to.as_deref().is_some_and(cocok)) || it.dipulihkan.as_deref().is_some_and(cocok) {
                    return Ok(p);
                }
            }
        }
    }
    Err(AppError::new("path_tidak_dikenal", "File ini tidak ada di hasil pindaian maupun Riwayat, jadi tidak dibuka."))
}

/// Buka dengan aplikasi bawaan Windows (R-38). Jenis yang bisa menjalankan kode butuh `konfirmasi = true`
/// (galat `perlu_konfirmasi`).
pub fn open_path(st: &St, path: &str, konfirmasi: bool) -> Result<(), AppError> {
    let p = izinkan_buka(st, path)?;
    shell::open_default(&p, konfirmasi).map_err(|e| match e {
        BukaGalat::PerluKonfirmasi(t) => AppError::new("perlu_konfirmasi", t),
        BukaGalat::Gagal(t) => AppError::new("gagal_buka", t),
    })
}

/// Tampilkan terpilih di Explorer (R-38).
pub fn reveal_path(st: &St, path: &str) -> Result<(), AppError> {
    let p = izinkan_buka(st, path)?;
    shell::reveal(&p).map_err(|t| AppError::new("gagal_buka", t))
}

// ---------------------------------------------------------------------------------------------
// Lain-lain
// ---------------------------------------------------------------------------------------------

/// Tujuan "Terakhir dipakai" (R-23), paling banyak 5, terbaru di atas.
pub fn recent_destinations(st: &St) -> Vec<String> {
    st.terakhir.daftar()
}

pub fn app_status(st: &St) -> StatusDto {
    StatusDto {
        versi: lega_core::versi().to_string(),
        riwayat_tersedia: st.journal.is_ok(),
        riwayat_pesan: st.journal.as_ref().err().cloned(),
    }
}
