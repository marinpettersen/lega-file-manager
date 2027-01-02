//! Shell Windows: thumbnail, buka dengan aplikasi bawaan, tampilkan di Explorer (R-37, R-38).
//!
//! Pemanggilan ke Shell dibuat setipis mungkin dan berjalan di thread STA sendiri (COM apartment-threaded,
//! seperti `ops/delete.rs`), karena thread pemanggil (pool Tauri) mungkin sudah memakai apartment lain.
//! Tidak ada yang menampilkan UI Lega sendiri. Fungsi murni (`untuk_shell`, `bgra_ke_png`,
//! `galat_shellexecute`) dipisah agar bisa diuji tanpa menyentuh Shell.

use std::fmt;
use std::io::Write;
use std::path::Path;

use serde::Serialize;

use crate::scan::{atribut, hanya_online};

/// Sisi terpanjang thumbnail yang diizinkan (piksel).
const MAKS_PX: u32 = 1024;

// ---------------------------------------------------------------------------------------------
// Fungsi murni
// ---------------------------------------------------------------------------------------------

/// Path untuk Shell: awalan `\\?\` (dan `\\?\UNC\`) dibuang karena API Shell tidak memahaminya.
pub fn untuk_shell(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(biasa) = s.strip_prefix(r"\\?\") {
        biasa.to_string()
    } else {
        s.into_owned()
    }
}

fn ekstensi_kecil(p: &Path) -> String {
    let nama = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let nama = nama.trim_end_matches([' ', '.']);
    nama.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

/// Jenis pintasan dan sejenisnya: Shell menyelesaikan targetnya saat membuat thumbnail, dan itu bisa
/// menghubungi server lain (membocorkan kredensial Windows). Tidak pernah dibuatkan thumbnail.
const JENIS_PINTASAN: &[&str] = &[
    "lnk", "url", "scf", "library-ms", "searchconnector-ms", "search-ms", "website", "appref-ms", "desklink", "mydocs", "zfsendtotarget", "glk", "pif",
    "theme", "themepack", "settingcontent-ms", "xnk", "shb", "shs", "application", "gadget",
];

/// `true` bila nama/path ini jenis pintasan yang tidak boleh dibuatkan thumbnail Shell.
pub fn tanpa_thumbnail(nama: impl AsRef<Path>) -> bool {
    JENIS_PINTASAN.contains(&ekstensi_kecil(nama.as_ref()).as_str())
}

/// Daftar izin: hanya jenis yang dikenal tidak menjalankan kode yang dibuka tanpa konfirmasi. Yang lain
/// (jenis tak dikenal, tanpa ekstensi, makro, dan sumber/skrip yang bisa dijalankan Windows) perlu konfirmasi.
const JENIS_AMAN: &[&str] = &[
    // gambar
    "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "heif", "tif", "tiff", "ico",
    // audio dan video
    "mp3", "wav", "flac", "aac", "ogg", "opus", "m4a", "wma", "aiff", "mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "mpg", "mpeg", "3gp", "flv",
    // teks dan data non-skrip
    "txt", "md", "csv", "tsv", "json", "xml", "log", "yaml", "yml", "ini", "cfg", "conf", "toml", "nfo",
    // dokumen
    "pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "doc", "xls", "ppt", "html", "htm",
    // arsip
    "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst",
];

/// `true` bila path memuat nama aliran data (`:` setelah huruf drive atau awalan `\\?\`).
fn ada_aliran(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    let sisa = if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' { &s[2..] } else { s };
    sisa.contains(':')
}

/// `true` bila membuka file ini dengan aplikasi bawaan perlu konfirmasi pengguna: semua yang tidak ada
/// di daftar izin [`JENIS_AMAN`], dan path berisi aliran data (`:`).
pub fn perlu_konfirmasi(path: impl AsRef<Path>) -> bool {
    let p = path.as_ref();
    ada_aliran(p) || !JENIS_AMAN.contains(&ekstensi_kecil(p).as_str())
}

/// Penjaga untuk semua pintu publik (perintah Tauri tidak boleh melewatinya): hanya path file biasa
/// (`preview::jalur_biasa`). `file_saja`: wajib file biasa, bukan folder dan bukan tautan (R-2).
/// `boleh_online`: file hanya-online lolos (hanya untuk `open_default`, tempat pengguna sengaja membuka).
fn cek_jalur(path: &Path, file_saja: bool, boleh_online: bool) -> Result<(), String> {
    if !crate::preview::jalur_biasa(path) {
        return Err("Jalur ini bukan file biasa, jadi tidak dibuka".to_string());
    }
    let md = std::fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { "File atau foldernya tidak ditemukan".to_string() } else { "File tidak bisa dibaca".to_string() }
    })?;
    if file_saja {
        if md.file_type().is_symlink() {
            return Err("Tautan tidak dibuka".to_string());
        }
        if !md.is_file() {
            return Err("Ini bukan file biasa".to_string());
        }
    }
    if !boleh_online && hanya_online(atribut(&md)) {
        return Err("File hanya tersimpan online".to_string());
    }
    Ok(())
}

/// Pemeriksaan yang sama dengan Buka dan Pratinjau, untuk pembacaan isi file lewat jalur lain (mis. skema URI shell):
/// path biasa, file biasa (bukan folder), bukan tautan, dan bukan file yang hanya tersimpan online (membacanya akan
/// mengunduh). `Err` = teks Indonesia.
pub fn jalur_aman_baca(path: &Path) -> Result<(), String> {
    cek_jalur(path, true, false)
}

/// Kegagalan `open_default`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "note")]
pub enum BukaGalat {
    /// File yang bisa menjalankan kode dan belum dikonfirmasi pengguna.
    PerluKonfirmasi(String),
    Gagal(String),
}

impl fmt::Display for BukaGalat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BukaGalat::PerluKonfirmasi(t) | BukaGalat::Gagal(t) => f.write_str(t),
        }
    }
}

impl std::error::Error for BukaGalat {}

/// Teks galat berbahasa Indonesia untuk kode kembali `ShellExecuteW` (nilai <= 32 = gagal).
pub fn galat_shellexecute(kode: isize) -> String {
    match kode {
        0 => "Windows kehabisan memori untuk membuka file ini",
        2 | 3 => "File atau foldernya tidak ditemukan",
        5 => "Akses ke file ini ditolak",
        8 => "Windows kehabisan memori untuk membuka file ini",
        26 => "File sedang dipakai program lain",
        27..=30 => "Aplikasi bawaan untuk file ini tidak bisa dijalankan",
        31 => "Belum ada aplikasi yang dipasang untuk membuka jenis file ini",
        32 => "Aplikasi bawaan untuk file ini tidak bisa dimuat",
        _ => "Windows tidak bisa membuka file ini",
    }
    .to_string()
}

/// Cetak PNG RGBA 8-bit dari piksel BGRA (urutan baris atas ke bawah) dengan alfa lurus. `premultiplied`
/// = nilai warna sudah dikali alfa (bitmap Shell), jadi dibagi balik. Bitmap yang alfa-nya nol di semua
/// piksel (tanpa kanal alfa) dianggap buram. `None` bila ukuran tidak cocok dengan jumlah byte.
pub fn bgra_ke_png(w: u32, h: u32, bgra: &[u8], premultiplied: bool) -> Option<Vec<u8>> {
    let n = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || bgra.len() != n {
        return None;
    }
    let tanpa_alfa = bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    let lebar_baris = w as usize * 4;
    let mut mentah = Vec::with_capacity(n + h as usize);
    for baris in bgra.chunks_exact(lebar_baris) {
        mentah.push(0); // filter: None
        for p in baris.as_chunks::<4>().0 {
            let a = if tanpa_alfa { 255 } else { p[3] };
            let un = |c: u8| -> u8 {
                if premultiplied && a != 0 && a != 255 { ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8 } else { c }
            };
            mentah.extend_from_slice(&[un(p[2]), un(p[1]), un(p[0]), a]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&mentah).ok()?;
    let idat = z.finish().ok()?;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bit, RGBA, deflate, filter 0, tanpa interlace
    potongan(&mut png, b"IHDR", &ihdr);
    potongan(&mut png, b"IDAT", &idat);
    potongan(&mut png, b"IEND", &[]);
    Some(png)
}

fn potongan(out: &mut Vec<u8>, jenis: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(jenis);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in jenis.iter().chain(data) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

// ---------------------------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------------------------

/// Thumbnail Shell paling besar `px` piksel (dibatasi 1024) sebagai PNG; `None` bila tidak ada
/// thumbnail, file tidak ada, file hanya tersimpan online (membukanya mengunduh), atau Shell gagal.
/// Tidak pernah menampilkan UI.
pub fn thumbnail(path: &Path, px: u32) -> Option<Vec<u8>> {
    cek_jalur(path, true, false).ok()?;
    if tanpa_thumbnail(path) {
        return None;
    }
    let px = px.clamp(16, MAKS_PX);
    akhir_thumbnail(untuk_shell(path), px)
}

// ---------------------------------------------------------------------------------------------
// Langkah akhir ke Shell (satu-satunya tempat yang menjalankan atau menampilkan sesuatu)
// ---------------------------------------------------------------------------------------------
//
// Dengan fitur `test-hooks` (selalu aktif untuk test `lega-core`), langkah akhir TIDAK PERNAH sampai ke
// Windows: ia hanya mencatat panggilan ke `rekaman()`. Kode peluncuran sungguhan hanya dikompilasi tanpa
// fitur itu, jadi biner test tidak bisa membuka aplikasi atau jendela Explorer, bahkan bila penjaga
// jalur di atasnya rusak atau dimutasi. Satu-satunya pengecualian adalah thumbnail untuk test `#[ignore]`
// lewat `izinkan_thumbnail_nyata` (tidak menampilkan jendela).

/// Panggilan akhir ke Shell yang dicatat (hanya `test-hooks`).
#[cfg(feature = "test-hooks")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Peluncuran {
    /// `ShellExecuteExW` "open" untuk path ini (sesudah `untuk_shell`).
    Buka(String),
    /// `SHOpenFolderAndSelectItems` untuk path ini.
    Tampilkan(String),
    /// Thumbnail Shell untuk path ini.
    Thumbnail(String),
}

#[cfg(feature = "test-hooks")]
static REKAMAN: std::sync::Mutex<Vec<Peluncuran>> = std::sync::Mutex::new(Vec::new());
#[cfg(feature = "test-hooks")]
static THUMBNAIL_NYATA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Semua panggilan akhir yang tercatat sejak proses mulai (dibagi antar test: cocokkan per path unik).
#[cfg(feature = "test-hooks")]
pub fn rekaman() -> Vec<Peluncuran> {
    REKAMAN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Izinkan thumbnail Shell sungguhan (untuk test `#[ignore]` yang memverifikasi PNG dari Shell).
#[cfg(feature = "test-hooks")]
pub fn izinkan_thumbnail_nyata(ya: bool) {
    THUMBNAIL_NYATA.store(ya, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(feature = "test-hooks")]
fn catat(p: Peluncuran) {
    REKAMAN.lock().unwrap_or_else(|e| e.into_inner()).push(p);
}

#[cfg(feature = "test-hooks")]
fn akhir_buka(w: String) -> Result<(), String> {
    catat(Peluncuran::Buka(w));
    Ok(())
}

#[cfg(feature = "test-hooks")]
fn akhir_tampilkan(w: String) -> Result<(), String> {
    catat(Peluncuran::Tampilkan(w));
    Ok(())
}

#[cfg(feature = "test-hooks")]
fn akhir_thumbnail(w: String, px: u32) -> Option<Vec<u8>> {
    catat(Peluncuran::Thumbnail(w.clone()));
    if !THUMBNAIL_NYATA.load(std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    #[cfg(windows)]
    {
        win::di_thread_sta(move || win::thumbnail_png(&w, px)).flatten()
    }
    #[cfg(not(windows))]
    {
        let _ = (w, px);
        None
    }
}

#[cfg(all(windows, not(feature = "test-hooks")))]
fn akhir_buka(w: String) -> Result<(), String> {
    win::di_thread_sta(move || win::buka(&w)).unwrap_or_else(|| Err("Windows tidak bisa membuka file ini".to_string()))
}

#[cfg(all(windows, not(feature = "test-hooks")))]
fn akhir_tampilkan(w: String) -> Result<(), String> {
    win::di_thread_sta(move || win::tampilkan(&w)).unwrap_or_else(|| Err("Explorer tidak bisa dibuka".to_string()))
}

#[cfg(all(windows, not(feature = "test-hooks")))]
fn akhir_thumbnail(w: String, px: u32) -> Option<Vec<u8>> {
    win::di_thread_sta(move || win::thumbnail_png(&w, px)).flatten()
}

#[cfg(all(not(windows), not(feature = "test-hooks")))]
fn akhir_buka(_: String) -> Result<(), String> {
    Err("Membuka file hanya tersedia di Windows".to_string())
}

#[cfg(all(not(windows), not(feature = "test-hooks")))]
fn akhir_tampilkan(_: String) -> Result<(), String> {
    Err("Membuka Explorer hanya tersedia di Windows".to_string())
}

#[cfg(all(not(windows), not(feature = "test-hooks")))]
fn akhir_thumbnail(_: String, _: u32) -> Option<Vec<u8>> {
    None
}

/// Buka file dengan aplikasi bawaan Windows (`ShellExecuteExW` "open", R-38) tanpa UI Shell dan dengan
/// `SEE_MASK_NOASYNC` (thread pemanggil berakhir segera setelahnya). File yang bisa menjalankan kode
/// (lihat [`perlu_konfirmasi`]) ditolak dengan `PerluKonfirmasi` kecuali `konfirmasi` = `true`; UI
/// menampilkan dialog dan memanggil ulang dengan `true`.
pub fn open_default(path: &Path, konfirmasi: bool) -> Result<(), BukaGalat> {
    cek_jalur(path, true, true).map_err(BukaGalat::Gagal)?;
    if !konfirmasi && perlu_konfirmasi(path) {
        return Err(BukaGalat::PerluKonfirmasi("File ini bisa menjalankan program di komputer. Konfirmasi dulu sebelum membukanya.".to_string()));
    }
    akhir_buka(untuk_shell(path)).map_err(BukaGalat::Gagal)
}

/// Tampilkan file atau folder dalam keadaan terpilih di Explorer (R-38) lewat `SHOpenFolderAndSelectItems`,
/// bukan baris perintah `explorer /select,`, jadi path berisi koma, spasi, atau tanda kutip aman.
pub fn reveal(path: &Path) -> Result<(), String> {
    cek_jalur(path, false, true)?;
    akhir_tampilkan(untuk_shell(path))
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        IShellItem, IShellItemImageFactory, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHOpenFolderAndSelectItems,
        SHParseDisplayName, SIIGBF_THUMBNAILONLY, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{Interface, PCWSTR};

    use super::{bgra_ke_png, galat_shellexecute};

    fn lebar(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Jalankan `f` di thread baru ber-COM STA; `None` bila thread panik. COM dilepas di semua jalur.
    pub fn di_thread_sta<T: Send>(f: impl FnOnce() -> T + Send) -> Option<T> {
        std::thread::scope(|s| {
            s.spawn(|| {
                struct Com(bool);
                impl Drop for Com {
                    fn drop(&mut self) {
                        if self.0 {
                            // SAFETY: mengimbangi CoInitializeEx yang sukses di thread yang sama.
                            unsafe { CoUninitialize() };
                        }
                    }
                }
                // SAFETY: inisialisasi COM thread ini; diimbangi oleh `Com::drop`.
                let _com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok());
                f()
            })
            .join()
            .ok()
        })
    }

    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            // SAFETY: handle bitmap milik kita dari GetImage, dilepas sekali.
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }

    struct Dc(HDC);
    impl Drop for Dc {
        fn drop(&mut self) {
            // SAFETY: DC layar dari GetDC(None), dilepas sekali.
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }

    pub fn thumbnail_png(path: &str, px: u32) -> Option<Vec<u8>> {
        let nama = lebar(path);
        // SAFETY: `nama` berakhir NUL dan hidup selama pemanggilan.
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(nama.as_ptr()), None::<&IBindCtx>) }.ok()?;
        let pabrik: IShellItemImageFactory = item.cast().ok()?;
        let ukuran = SIZE { cx: px as i32, cy: px as i32 };
        // SAFETY: GetImage hanya mengembalikan HBITMAP milik kita (dilepas oleh `Bitmap`); tanpa UI.
        let bmp = Bitmap(unsafe { pabrik.GetImage(ukuran, SIIGBF_THUMBNAILONLY) }.ok()?);
        let mut info = BITMAP::default();
        // SAFETY: `info` cukup besar untuk BITMAP.
        let got = unsafe { GetObjectW(HGDIOBJ(bmp.0.0), size_of::<BITMAP>() as i32, Some(&mut info as *mut BITMAP as *mut c_void)) };
        if got == 0 || info.bmWidth <= 0 || info.bmHeight <= 0 || info.bmWidth as u32 > 4096 || info.bmHeight as u32 > 4096 {
            return None;
        }
        let (w, h) = (info.bmWidth as u32, info.bmHeight as u32);
        // SAFETY: DC layar dilepas oleh `Dc`.
        let dc = Dc(unsafe { GetDC(None) });
        if dc.0.is_invalid() {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // negatif = baris atas dulu
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut piksel = vec![0u8; w as usize * h as usize * 4];
        // SAFETY: `piksel` seukuran w*h*4 sesuai `bi`; bitmap tidak sedang dipilih ke DC lain.
        let baris = unsafe { GetDIBits(dc.0, bmp.0, 0, h, Some(piksel.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS) };
        if baris == 0 {
            return None;
        }
        // Bitmap 32 bit dari Shell berisi warna ber-premultiplied-alfa.
        bgra_ke_png(w, h, &piksel, true)
    }

    #[cfg_attr(feature = "test-hooks", allow(dead_code))]
    pub fn buka(path: &str) -> Result<(), String> {
        let w = lebar(path);
        let aksi = lebar("open");
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: PCWSTR(aksi.as_ptr()),
            lpFile: PCWSTR(w.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: `info` dan string yang ditunjuknya hidup selama pemanggilan.
        match unsafe { ShellExecuteExW(&mut info) } {
            Ok(()) => Ok(()),
            Err(e) => {
                // Kode Win32 (HRESULT_FROM_WIN32) atau kode lama di hInstApp.
                let kode = (e.code().0 as u32 & 0xFFFF) as isize;
                let kode = match kode {
                    1155 => 31, // ERROR_NO_ASSOCIATION
                    k => k,
                };
                let lama = info.hInstApp.0 as isize;
                Err(galat_shellexecute(if (1..=32).contains(&lama) { lama } else { kode }))
            }
        }
    }

    struct Pidl(*mut ITEMIDLIST);
    impl Drop for Pidl {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: PIDL dari SHParseDisplayName dilepas sekali dengan CoTaskMemFree.
                unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) };
            }
        }
    }

    #[cfg_attr(feature = "test-hooks", allow(dead_code))]
    pub fn tampilkan(path: &str) -> Result<(), String> {
        let w = lebar(path);
        let mut pidl = Pidl(std::ptr::null_mut());
        // SAFETY: `w` berakhir NUL; `pidl.0` diisi Shell dan dilepas oleh `Pidl`.
        unsafe { SHParseDisplayName(PCWSTR(w.as_ptr()), None::<&IBindCtx>, &mut pidl.0, 0, None) }
            .map_err(|_| "Explorer tidak mengenali path file ini".to_string())?;
        // cidl = 0: `pidl` sendiri yang dipilih di folder induknya.
        // SAFETY: `pidl.0` valid sampai `Pidl` dilepas.
        unsafe { SHOpenFolderAndSelectItems(pidl.0, None, 0) }.map_err(|_| "Explorer tidak bisa menampilkan file ini".to_string())
    }
}
