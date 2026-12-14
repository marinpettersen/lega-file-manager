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
    ("AC-1", "belum dibangun"),
    ("AC-10", "belum dibangun"),
    ("AC-11", "belum dibangun"),
    ("AC-12", "belum dibangun"),
    ("AC-13", "belum dibangun"),
    ("AC-14", "belum dibangun"),
    ("AC-15", "belum dibangun"),
    ("AC-16", "belum dibangun"),
    ("AC-17", "belum dibangun"),
    ("AC-17a", "belum dibangun"),
    ("AC-17b", "belum dibangun"),
    ("AC-18", "belum dibangun"),
    ("AC-19", "belum dibangun"),
    ("AC-2", "belum dibangun"),
    ("AC-20", "belum dibangun"),
    ("AC-21", "belum dibangun"),
    ("AC-22", "belum dibangun"),
    ("AC-3", "belum dibangun"),
    ("AC-4", "belum dibangun"),
    ("AC-5", "belum dibangun"),
    ("AC-6", "belum dibangun"),
    ("AC-7", "belum dibangun"),
    ("AC-8", "belum dibangun"),
    ("AC-9", "belum dibangun"),
    ("R-1", "belum dibangun"),
    ("R-10", "belum dibangun"),
    ("R-11", "belum dibangun"),
    ("R-12", "belum dibangun"),
    ("R-13", "belum dibangun"),
    ("R-14", "belum dibangun"),
    ("R-15", "belum dibangun"),
    ("R-16", "belum dibangun"),
    ("R-17", "belum dibangun"),
    ("R-18", "belum dibangun"),
    ("R-19", "belum dibangun"),
    ("R-2", "belum dibangun"),
    ("R-20", "belum dibangun"),
    ("R-21", "belum dibangun"),
    ("R-22", "belum dibangun"),
    ("R-23", "belum dibangun"),
    ("R-24", "belum dibangun"),
    ("R-25", "belum dibangun"),
    ("R-26", "belum dibangun"),
    ("R-27", "belum dibangun"),
    ("R-28", "belum dibangun"),
    ("R-28a", "belum dibangun"),
    ("R-29", "belum dibangun"),
    ("R-3", "belum dibangun"),
    ("R-30", "belum dibangun"),
    ("R-31", "belum dibangun"),
    ("R-31a", "belum dibangun"),
    ("R-32", "belum dibangun"),
    ("R-33", "belum dibangun"),
    ("R-34", "belum dibangun"),
    ("R-35", "belum dibangun"),
    ("R-36", "belum dibangun"),
    ("R-37", "belum dibangun"),
    ("R-38", "belum dibangun"),
    ("R-4", "belum dibangun"),
    ("R-5", "belum dibangun"),
    ("R-6", "belum dibangun"),
    ("R-7", "belum dibangun"),
    ("R-8", "belum dibangun"),
    ("R-9", "belum dibangun"),
    ("R-U1", "belum dibangun"),
    ("R-U2", "belum dibangun"),
    ("R-U3", "belum dibangun"),
    ("R-U4", "belum dibangun"),
    ("R-U5", "belum dibangun"),
    ("R-U6", "belum dibangun"),
    ("R-U7", "belum dibangun"),
    ("R-U8", "belum dibangun"),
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
    let dirs: [(PathBuf, &[&str]); 2] = [
        (Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"), &["rs"]),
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
