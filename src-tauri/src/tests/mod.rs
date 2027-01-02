//! Test shell Tauri (Tugas 14). Tanpa runtime Tauri, tanpa jendela, tanpa Recycle Bin nyata, tanpa
//! `%LOCALAPPDATA%\Lega`: logika perintah diuji lewat `AppState`, pemancar palsu, dan `Berkas` palsu.
//! Test yang menyentuh disk hanya memakai folder sementara miliknya sendiri.

mod berkas;
mod cari;
mod duplikat;
mod palsu;
mod pindai;
mod pratinjau;
mod resolusi;
mod skema;
mod sistem;
