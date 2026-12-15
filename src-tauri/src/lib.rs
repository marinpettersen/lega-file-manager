#[tauri::command]
fn versi_inti() -> String {
    lega_core::versi().to_string()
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
        .invoke_handler(tauri::generate_handler![versi_inti])
        .run(tauri::generate_context!())
        .expect("Lega gagal dijalankan");
}

#[cfg(test)]
mod tests {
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
