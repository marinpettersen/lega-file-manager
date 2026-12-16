//! Penelusuran spec: setiap R-x, R-Ux, dan AC-x di SPEC.md harus punya test yang
//! menyebut ID-nya di nama test, atau masuk `PENDING` beserta alasannya.
//!
//! Pemetaan ID ke token: huruf kecil, tanda minus dibuang (`R-14` -> `r14`,
//! `AC-8` -> `ac8`, `R-U2` -> `ru2`, `R-28a` -> `r28a`). Token dicocokkan pada batas
//! kata/garis bawah, jadi `r1` tidak cocok dengan `r12`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// (id, alasan). Hapus entri begitu ID-nya punya test.
const PENDING: &[(&str, &str)] = &[
    ("R-18", "belum dibangun"),
    ("R-8", "navigasi UI (drill-down, Backspace) diverifikasi di Tugas 16"),
    ("R-U8", "proses per tugas UI: hasil ui-ux-pro-max, unslop, NN/g, dan Laws of UX dicatat di DEV-LOG (entri Tugas 15 sudah ada); tidak bisa diuji otomatis"),
];

/// (id, apa yang masih belum, tugas). ID di sini **sudah punya test** untuk bagian backend-nya (dan tidak
/// boleh juga ada di `PENDING`), tetapi sebagian pekerjaannya ada di UI. Daftar ini dicetak oleh test
/// `spec_trace_sebagian_dicetak_dan_valid` agar tetap terlihat. Hapus entri bila bagian itu selesai.
const SEBAGIAN: &[(&str, &str, &str)] = &[
    ("R-1", "sisi kiri menampilkan huruf, label, total, dan ruang kosong per drive (teruji); jenis dan filesystem baru di tooltip kartu; pembaruan lewat `drives://changed` belum diuji dari ujung ke ujung", "Tugas 16"),
    ("R-5", "layar Memindai (jumlah file, byte, waktu, path berjalan, Meter tidak menentu untuk folder, Batalkan dan Esc); komponen Meter dan useShortcut sudah ada", "Tugas 17"),
    ("R-28", "ConfirmDialog menampilkan paling banyak 5 path dan \"dan N lainnya\" (teruji); jumlah file dan total ukuran di ringkasan disusun oleh layar yang memanggilnya", "Tugas 16 sampai 18"),
    ("R-31", "dialog permanen untuk Recycle Bin dari sisi kiri teruji (ringkasan, ukuran, jumlah, \"Tidak tersedia\"); \"Kosongkan karantina\" dari Riwayat belum ada", "Tugas 19"),
    ("R-31a", "ukuran dan jumlah item Recycle Bin per drive dan tombol Kosongkan di sisi kiri teruji; tombol di kepala Riwayat belum ada", "Tugas 19"),
    ("R-30", "toast \"N GB dipindahkan ke Recycle Bin\" dengan tombol Urungkan, dan angka Peta Disk yang bergerak di layar (backend memperbarui pohon tanpa pindai ulang dan melaporkan root yang perlu dipindai ulang)", "Tugas 16 dan 18"),
    ("R-35", "pintasan Ctrl+Z dan konfirmasi singkat (backend: `undo(None)` memilih entri terbaru yang masih bisa diurungkan)", "Tugas 18"),
    ("R-38", "tombol Buka dan Buka di Explorer di UI; membuka Windows sungguhan hanya dicek manual (test memakai perekam `shell::rekaman`)", "Tugas 16 sampai 19"),
    ("R-U5", "\"Tidak tersedia\" sudah teruji di format, sisi kiri, dan pemberitahuan Riwayat; layar Peta Disk, File Besar, Duplikat, Rapikan, dan Riwayat harus memakai bytesOrNA/countOrNA/relTimeOrNA", "Tugas 16 sampai 19"),
    ("R-U7", "komponen VirtualList teruji untuk 100 ribu baris; layar tabel, hasil, dan grup harus memakainya", "Tugas 16 sampai 19"),
    ("R-U4", "merah penuh hanya di tombol dialog sudah teruji (ru4_r29); warna penuh hanya di treemap dan angka dibebaskan, serta aksen hanya untuk aksi utama, diperiksa saat treemap dan layar dibangun", "Tugas 16 sampai 19"),
    ("R-29", "tombol merah penuh hanya di dialog sudah teruji; tombol hapus garis merah di bilah aksi dan Del yang membuka dialog ada di layar", "Tugas 16 sampai 18"),
    ("R-U6", "penjaga pintasan tunggal (useShortcut) dan Enter/Esc di dialog teruji; Backspace naik folder, Del, dan Ctrl+Z dipasang di layar", "Tugas 16 sampai 18"),
    ("AC-17b", "teks toast \"dipindahkan ke Recycle Bin\" dan \"dibebaskan\" di UI (backend mengembalikan selisih ruang kosong yang diukur, atau null)", "Tugas 18"),
    ("R-36", "UI menampilkan metadata (ukuran, tanggal, jenis; sudah dikirim `preview` dari pohon pindai) di samping keterangan `Meta`", "UI Duplikat/Rapikan"),
    ("R-37", "foto diperkecil saat ditampilkan, penampil PDF WebView2, pemutar HTML5 video/audio, tampilan thumbnail dan daftar arsip (perintah sudah mengizinkan file aset satu per satu dan CSP-nya sudah ada)", "UI Duplikat/Rapikan"),
    ("AC-20", "sorotan kata kunci digambar di panel pratinjau memakai `ranges` (backend sudah mengembalikan posisinya)", "UI Rapikan/Duplikat"),
];

fn is_alnum(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

/// Ambil semua ID unik dari teks SPEC: `R-\d+[a-z]?`, `R-U\d+`, `AC-\d+[a-z]?`.
fn extract_ids(text: &str) -> BTreeSet<String> {
    let b = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i < b.len() {
        let boundary = i == 0 || !is_alnum(b[i - 1]);
        let prefix = if !boundary {
            0
        } else if b[i..].starts_with(b"AC-") {
            3
        } else if b[i..].starts_with(b"R-") {
            2
        } else {
            0
        };
        if prefix == 0 {
            i += 1;
            continue;
        }
        let mut j = i + prefix;
        if prefix == 2 && j < b.len() && b[j] == b'U' {
            j += 1;
        }
        let digits_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == digits_start {
            i += prefix;
            continue; // mis. "R-x" atau "AC-x"
        }
        // Akhiran huruf kecil tunggal (28a), hanya bila bukan awal kata lain.
        let is_ui = b[i + prefix] == b'U';
        if !is_ui && j < b.len() && b[j].is_ascii_lowercase() && (j + 1 >= b.len() || !is_alnum(b[j + 1])) {
            j += 1;
        }
        if j < b.len() && is_alnum(b[j]) {
            i = j;
            continue; // bukan ID utuh
        }
        out.insert(text[i..j].to_string());
        i = j;
    }
    out
}

/// "R-28a" -> "r28a", "R-U2" -> "ru2".
fn token(id: &str) -> String {
    id.to_ascii_lowercase().replace('-', "")
}

/// Apakah `token` muncul di `haystack` (sudah huruf kecil) pada batas kata/garis bawah?
fn has_token(haystack: &str, token: &str) -> bool {
    let h = haystack.as_bytes();
    let mut from = 0;
    while let Some(pos) = haystack[from..].find(token) {
        let s = from + pos;
        let e = s + token.len();
        let before_ok = s == 0 || !is_alnum(h[s - 1]);
        let after_ok = e >= h.len() || !is_alnum(h[e]);
        if before_ok && after_ok {
            return true;
        }
        from = s + 1;
    }
    false
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Isi (huruf kecil) semua file test yang dihitung sebagai bukti.
fn test_corpus() -> String {
    let mut all = String::new();
    // `src-tauri/src/tests` = test shell Tauri (Tugas 14): hanya folder test, bukan kode produksinya.
    let dirs: [(PathBuf, &[&str]); 3] = [
        (Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"), &["rs"]),
        (root().join("src-tauri/src/tests"), &["rs"]),
        (root().join("src/__tests__"), &["ts", "tsx"]),
    ];
    for (dir, exts) in dirs {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            let ext_ok = p.extension().and_then(|e| e.to_str()).is_some_and(|e| exts.contains(&e));
            if !p.is_file() || !ext_ok || p.file_name().is_some_and(|n| n == "spec_trace.rs") {
                continue;
            }
            if let Ok(s) = fs::read_to_string(&p) {
                all.push_str(&s.to_ascii_lowercase());
                all.push('\n');
            }
        }
    }
    all
}

fn spec_ids() -> BTreeSet<String> {
    let spec = fs::read_to_string(root().join("SPEC.md")).expect("SPEC.md tidak terbaca");
    extract_ids(&spec)
}

#[test]
fn spec_trace_setiap_id_punya_test_atau_pending() {
    let ids = spec_ids();
    assert!(ids.len() > 50, "SPEC.md seharusnya punya puluhan ID, terbaca {}", ids.len());
    let corpus = test_corpus();
    let pending: BTreeSet<&str> = PENDING.iter().map(|(id, _)| *id).collect();

    let hilang: Vec<&String> = ids
        .iter()
        .filter(|id| !has_token(&corpus, &token(id)) && !pending.contains(id.as_str()))
        .collect();
    assert!(
        hilang.is_empty(),
        "ID tanpa test dan tidak ada di PENDING ({}): {:?}",
        hilang.len(),
        hilang
    );
}

#[test]
fn spec_trace_pending_tidak_basi() {
    let ids = spec_ids();
    let corpus = test_corpus();
    for (id, alasan) in PENDING {
        assert!(ids.contains(*id), "PENDING menyebut {id} yang tidak ada di SPEC.md");
        assert!(!alasan.trim().is_empty(), "PENDING {id} tanpa alasan");
        assert!(
            !has_token(&corpus, &token(id)),
            "{id} sudah punya test, hapus dari PENDING"
        );
    }
}

#[test]
fn spec_trace_pengurai_mengenali_semua_bentuk_id() {
    let ids = extract_ids("**R-28a** lalu R-31a, R-U1, AC-17a, AC-17b, R-1 dan R-1 lagi; R-x dan AC-x bukan ID.");
    let want: BTreeSet<String> = ["R-28a", "R-31a", "R-U1", "AC-17a", "AC-17b", "R-1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(ids, want);
}

#[test]
fn spec_trace_token_cocok_di_batas_kata() {
    assert_eq!(token("R-28a"), "r28a");
    assert_eq!(token("R-U2"), "ru2");
    assert_eq!(token("AC-8"), "ac8");
    assert!(has_token("fn r1_pindai_drive() {}", "r1"));
    assert!(has_token("fn ac8_x() {}", "ac8"));
    assert!(!has_token("fn r12_lindungi() {}", "r1"));
    assert!(!has_token("fn r28a_tolak() {}", "r28"));
    assert!(has_token("fn r28a_tolak() {}", "r28a"));
}

#[test]
fn spec_trace_sebagian_dicetak_dan_valid() {
    use std::io::Write;
    let ids = spec_ids();
    let corpus = test_corpus();
    let pending: BTreeSet<&str> = PENDING.iter().map(|(id, _)| *id).collect();
    let mut keluar = String::from("\nSEBAGIAN (backend teruji, UI belum):\n");
    for (id, kurang, tugas) in SEBAGIAN {
        assert!(ids.contains(*id), "SEBAGIAN menyebut {id} yang tidak ada di SPEC.md");
        assert!(!kurang.trim().is_empty() && !tugas.trim().is_empty(), "SEBAGIAN {id} harus menyebut yang kurang dan tugasnya");
        assert!(has_token(&corpus, &token(id)), "{id} ada di SEBAGIAN tetapi belum punya test");
        assert!(!pending.contains(id), "{id} tidak boleh ada di PENDING dan SEBAGIAN sekaligus");
        keluar.push_str(&format!("  {id}: {kurang} [{tugas}]\n"));
    }
    // Langsung ke stderr (lewat penangkap keluaran test) supaya terlihat pada setiap run.
    let _ = std::io::stderr().write_all(keluar.as_bytes());
}
