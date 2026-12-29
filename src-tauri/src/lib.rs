pub mod bridge;
pub mod commands;
pub mod drives;
pub mod dto;
pub mod error;
pub mod events;
pub mod fileops;
pub mod jalur;
pub mod state;
pub mod sistem;
pub mod skema;
pub mod terakhir;
mod urutan;
mod cache_cari;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::Manager;

use crate::drives::SumberNyata;
use crate::events::PemancarTauri;
use crate::fileops::BerkasNyata;
use crate::state::{AppState, GalatJurnal, Konfigurasi, buka_jurnal};

/// Folder data aplikasi: `%LOCALAPPDATA%\Lega` (riwayat dan "terakhir dipakai").
fn folder_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(|v| PathBuf::from(v).join("Lega"))
}

/// Keputusan murni: aplikasi tidak boleh berjalan bila lega-core dikompilasi dengan `test-hooks`
/// (mis. lewat `cargo build --workspace --all-targets`, yang menyatukan fitur dev-dependency). Dalam mode itu
/// "Buka", "Buka di Explorer", dan thumbnail hanya dicatat dan tidak melakukan apa-apa.
pub fn periksa_mode(mode_uji: bool) -> Result<(), String> {
    if mode_uji {
        Err("Lega dibangun dengan perekam uji (fitur test-hooks pada lega-core), jadi tombol Buka dan Buka di Explorer tidak akan bekerja. \
             Bangun ulang dengan `cargo build -p lega` atau `npm run tauri build`, bukan `--workspace --all-targets`."
            .to_string())
    } else {
        Ok(())
    }
}

/// Hentikan proses dengan pesan yang terlihat (kotak pesan di Windows, plus stderr).
fn berhenti_dengan(pesan: &str) -> ! {
    eprintln!("{pesan}");
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows::core::PCWSTR;
        let teks: Vec<u16> = pesan.encode_utf16().chain([0]).collect();
        let judul: Vec<u16> = "Lega tidak bisa dijalankan".encode_utf16().chain([0]).collect();
        // SAFETY: kedua string berakhir NUL dan hidup selama pemanggilan.
        unsafe { MessageBoxW(None, PCWSTR(teks.as_ptr()), PCWSTR(judul.as_ptr()), MB_OK | MB_ICONERROR) };
    }
    std::process::exit(1)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(pesan) = periksa_mode(lega_core::MODE_UJI) {
        berhenti_dengan(&pesan);
    }
    tauri::Builder::default()
        // Wajib pertama: instance kedua menyerahkan diri ke instance pertama, yang menampilkan jendelanya.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        // Foto, PDF, dan media: satu file per permintaan, diperiksa ulang tiap kali (lihat `skema`).
        .register_asynchronous_uri_scheme_protocol(skema::NAMA_SKEMA, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let uri_path = request.uri().path().to_string();
            let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
            tauri::async_runtime::spawn_blocking(move || {
                // Selalu menjawab: panik dan kegagalan membangun respons menjadi 500.
                let r = skema::jawab_aman(|| match app.try_state::<Arc<AppState>>() {
                    Some(st) => skema::layani(&st, &uri_path, range.as_deref()),
                    None => skema::belum_siap(),
                });
                responder.respond(skema::ke_http(r));
            });
        })
        .setup(|app| {
            let data_dir = folder_data();
            let jurnal = match data_dir.as_deref().map(buka_jurnal) {
                Some(Ok(j)) => Ok(j),
                // Cadangan bila plugin instance tunggal tidak menangkapnya: dua Lega tidak boleh menulis riwayat yang sama.
                Some(Err(GalatJurnal::SudahTerbuka)) => berhenti_dengan(&GalatJurnal::SudahTerbuka.pesan()),
                Some(Err(GalatJurnal::Lain(pesan))) => Err(pesan),
                None => Err("Folder data Lega (%LOCALAPPDATA%) tidak ditemukan".to_string()),
            };
            let registri = crate::drives::RegistriBaca::baru();
            let st = AppState::baru(Konfigurasi {
                data_dir: data_dir.unwrap_or_else(|| std::env::temp_dir().join("Lega")),
                protect: lega_core::ProtectCtx::from_env(),
                journal: jurnal,
                berkas: Arc::new(BerkasNyata::baru(registri.clone())),
                em: Arc::new(PemancarTauri(app.handle().clone())),
                sumber_drive: Arc::new(SumberNyata),
                registri,
            });
            st.drives.mulai_polling();
            app.manage(st);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bridge::list_drives,
            bridge::refresh_drives,
            bridge::start_scan,
            bridge::cancel_scan,
            bridge::list_scans,
            bridge::view_children,
            bridge::unreadable_list,
            bridge::top_files,
            bridge::start_dupes,
            bridge::pause_dupes,
            bridge::cancel_dupes,
            bridge::dup_groups,
            bridge::delete_duplicates,
            bridge::search,
            bridge::start_archive_search,
            bridge::cancel_archive_search,
            bridge::plan_move,
            bridge::move_items,
            bridge::cancel_move,
            bridge::recent_destinations,
            bridge::pick_folder,
            bridge::delete_items,
            bridge::quarantine_items,
            bridge::empty_recycle_bin,
            bridge::empty_quarantine,
            bridge::operation_contents,
            bridge::cancel_operation_contents,
            bridge::history,
            bridge::history_items,
            bridge::undo,
            bridge::preview,
            bridge::open_path,
            bridge::reveal_path,
            bridge::app_status,
        ])
        .run(tauri::generate_context!())
        .expect("Lega gagal dijalankan");
}

#[cfg(test)]
mod tes_mode {
    use super::periksa_mode;

    #[test]
    fn mode_uji_ditolak_dengan_pesan_jelas() {
        let e = periksa_mode(true).unwrap_err();
        assert!(e.contains("perekam uji") && e.contains("test-hooks"), "{e}");
    }

    #[test]
    fn mode_normal_diterima() {
        assert_eq!(periksa_mode(false), Ok(()));
    }

    #[test]
    fn test_perintah_mendapat_perekam_bukan_shell_sungguhan() {
        // Dev-dependency `test-hooks`: di test src-tauri, lega-core selalu dalam mode uji.
        const { assert!(lega_core::MODE_UJI) };
    }
}
