//! Pembungkus `#[tauri::command]`: hanya menerjemahkan argumen, memindahkan kerja disk/Shell ke `spawn_blocking`,
//! dan meneruskan hasil. Semua logika ada di `commands.rs`. Nama argumen memakai snake_case persis seperti di
//! tanda tangan (`rename_all = "snake_case"`), supaya sama dengan yang dicatat di DEV-LOG.

use std::sync::Arc;

use lega_core::ops::delete::BinDiharapkan;
use lega_core::ops::movefs::MovePlan;
use tauri::{AppHandle, State};

use crate::commands as c;
use crate::dto::*;
use crate::error::AppError;
use crate::state::AppState;

type S<'a> = State<'a, Arc<AppState>>;

/// Jalankan `f` di thread blocking: tidak ada kerja disk atau Shell di thread async.
async fn blok<T: Send + 'static>(f: impl FnOnce() -> Result<T, AppError> + Send + 'static) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|_| AppError::new("gagal", "Perintah berhenti tak terduga. Coba lagi."))?
}

// --- drive dan pindai ---

#[tauri::command(rename_all = "snake_case")]
pub async fn list_drives(st: S<'_>) -> Result<Vec<crate::drives::DriveDto>, AppError> {
    let st = st.inner().clone();
    blok(move || c::list_drives(&st)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn refresh_drives(st: S<'_>, drive: Option<String>) -> Result<Vec<crate::drives::DriveDto>, AppError> {
    let st = st.inner().clone();
    blok(move || c::refresh_drives(&st, drive.as_deref())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn start_scan(st: S<'_>, path: String) -> Result<IdDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::start_scan(&st, &path)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_scan(st: S<'_>) -> bool {
    c::cancel_scan(st.inner())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_scans(st: S<'_>) -> Vec<ScanInfoDto> {
    c::list_scans(st.inner())
}

// --- Peta Disk, File Besar ---

#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
pub async fn view_children(st: S<'_>, root: String, node: Option<u32>, versi: Option<u64>, sort: String, desc: bool, offset: Option<usize>, limit: Option<usize>, pilih: Option<String>) -> Result<ChildrenViewDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::view_children(&st, &root, node, versi, &sort, desc, offset.unwrap_or(0), limit, pilih.as_deref())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn unreadable_list(st: S<'_>, root: String, node: Option<u32>, versi: Option<u64>) -> Result<UnreadableListDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::unreadable_list(&st, &root, node, versi)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn top_files(st: S<'_>, min_size: u64, kind: Option<String>, limit: Option<usize>) -> Result<TopFilesDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::top_files(&st, min_size, kind.as_deref(), limit)).await
}

// --- duplikat ---

#[tauri::command(rename_all = "snake_case")]
pub async fn start_dupes(st: S<'_>, min_size: Option<u64>) -> Result<IdDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::start_dupes(&st, min_size)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn pause_dupes(st: S<'_>, paused: bool) -> bool {
    c::pause_dupes(st.inner(), paused)
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_dupes(st: S<'_>) -> bool {
    c::cancel_dupes(st.inner())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn dup_groups(st: S<'_>, offset: Option<usize>, limit: Option<usize>) -> Result<DupPageDto, AppError> {
    let st = st.inner().clone();
    blok(move || Ok(c::dup_groups(&st, offset.unwrap_or(0), limit.unwrap_or(50)))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_duplicates(st: S<'_>, selections: Vec<PilihanDuplikat>) -> Result<OpReportDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::delete_duplicates(&st, &selections)).await
}

// --- Rapikan ---

#[tauri::command(rename_all = "snake_case")]
pub async fn search(st: S<'_>, kw: String, opts: SearchOptsDto, offset: Option<usize>, limit: Option<usize>) -> Result<SearchResultDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::search(&st, &kw, opts, offset, limit)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn start_archive_search(st: S<'_>, kw: String, opts: SearchOptsDto) -> Result<IdDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::start_archive_search(&st, &kw, opts)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_archive_search(st: S<'_>) -> bool {
    c::cancel_archive_search(st.inner())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn plan_move(st: S<'_>, paths: Vec<String>, dest: DestDto) -> Result<MovePlan, AppError> {
    let st = st.inner().clone();
    blok(move || c::plan_move(&st, &paths, dest)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn move_items(st: S<'_>, paths: Vec<String>, dest: DestDto) -> Result<OpReportDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::move_items(&st, &paths, dest)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_move(st: S<'_>) -> bool {
    c::cancel_move(st.inner())
}

#[tauri::command(rename_all = "snake_case")]
pub fn recent_destinations(st: S<'_>) -> Vec<String> {
    c::recent_destinations(st.inner())
}

/// Dialog pilih folder Windows (R-2, R-23). `null` = dibatalkan.
#[tauri::command(rename_all = "snake_case")]
pub async fn pick_folder(app: AppHandle, judul: Option<String>) -> Result<Option<String>, AppError> {
    blok(move || {
        use tauri_plugin_dialog::DialogExt;
        let mut dialog = app.dialog().file();
        if let Some(j) = judul {
            dialog = dialog.set_title(j);
        }
        Ok(dialog.blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
    })
    .await
}

// --- hapus dan riwayat ---

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_items(st: S<'_>, paths: Vec<String>) -> Result<OpReportDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::delete_items(&st, &paths)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn quarantine_items(st: S<'_>, paths: Vec<String>) -> Result<OpReportDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::quarantine_items(&st, &paths)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn empty_recycle_bin(st: S<'_>, drive: String, volume: Option<String>, bytes: Option<u64>, items: Option<u64>) -> Result<FreedDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::empty_recycle_bin(&st, &drive, &BinDiharapkan { volume, bytes, items })).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn empty_quarantine(st: S<'_>, op_id: u64, sidik: String) -> Result<FreedDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::empty_quarantine(&st, op_id, &sidik)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn operation_contents(st: S<'_>, op_id: u64, token: u64) -> Result<IsiDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::operation_contents(&st, op_id, token)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_operation_contents(st: S<'_>, token: u64) {
    c::cancel_operation_contents(st.inner(), token);
}

#[tauri::command(rename_all = "snake_case")]
pub async fn history(st: S<'_>, offset: Option<usize>, limit: Option<usize>) -> Result<HistoryPageDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::history(&st, offset.unwrap_or(0), limit.unwrap_or(100))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn history_items(st: S<'_>, op_id: u64, offset: Option<usize>, limit: Option<usize>) -> Result<ItemsPageDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::history_items(&st, op_id, offset.unwrap_or(0), limit.unwrap_or(100))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn undo(st: S<'_>, op_id: Option<u64>) -> Result<OpReportDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::undo(&st, op_id)).await
}

// --- pratinjau dan Shell ---

#[tauri::command(rename_all = "snake_case")]
pub async fn preview(st: S<'_>, path: String, kw: Option<String>, entry: Option<String>) -> Result<PreviewResultDto, AppError> {
    let st = st.inner().clone();
    blok(move || c::preview(&st, &path, kw.as_deref(), entry.as_deref())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_path(st: S<'_>, path: String, konfirmasi: Option<bool>) -> Result<(), AppError> {
    let st = st.inner().clone();
    blok(move || c::open_path(&st, &path, konfirmasi.unwrap_or(false))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reveal_path(st: S<'_>, path: String) -> Result<(), AppError> {
    let st = st.inner().clone();
    blok(move || c::reveal_path(&st, &path)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn app_status(st: S<'_>) -> StatusDto {
    c::app_status(st.inner())
}
