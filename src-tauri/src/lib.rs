#[tauri::command]
fn versi_inti() -> String {
    lega_core::versi().to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![versi_inti])
        .run(tauri::generate_context!())
        .expect("Lega gagal dijalankan");
}
