//! Pratinjau, lingkup aset, serta Buka dan Buka di Explorer (R-36, R-37, R-38, AC-20).
//! Shell nyata tidak pernah dipanggil: lega-core dikompilasi dengan `test-hooks`, jadi langkah akhirnya
//! hanya tercatat di `shell::rekaman()`.

use std::path::{Path, PathBuf};

use lega_core::preview::Preview;
use lega_core::shell::{self, Peluncuran};
use lega_core::{OpItem, OpKind, OpStatus};

use super::palsu::*;
use crate::aset::{BATAS_FILE_ASET, GerbangAset, ScopeAset, keputusan_aset};
use crate::commands as c;

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0];

fn tercatat(kata: &str) -> Vec<Peluncuran> {
    shell::rekaman()
        .into_iter()
        .filter(|p| match p {
            Peluncuran::Buka(x) | Peluncuran::Tampilkan(x) | Peluncuran::Thumbnail(x) => x.contains(kata),
        })
        .collect()
}

#[test]
fn r36_pratinjau_menolak_path_yang_tidak_ada_di_pohon() {
    let env = Lingkungan::baru();
    env.file("a.txt", 5);
    env.pindai_tmp();
    let luar = env.file("luar.txt", 5); // ada di disk, tetapi dibuat sesudah pindai
    let e = c::preview(&env.st, &s(&luar), None, None).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dipindai");
    let e = c::preview(&env.st, "C:\\Windows\\System32\\drivers\\etc\\hosts", None, None).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dipindai");
}

#[test]
fn ac20_r36_pratinjau_teks_membawa_sorotan_dan_metadata_dari_pohon() {
    let env = Lingkungan::baru();
    let f = env.file_isi("catatan.txt", b"halo Zeta dan zeta lagi");
    env.pindai_tmp();
    let r = c::preview(&env.st, &s(&f), Some("zeta"), None).unwrap();
    match &r.preview {
        Preview::Teks { hits, ranges, .. } => {
            assert_eq!(*hits, 2);
            assert_eq!(ranges.len(), 2);
        }
        lain => panic!("harusnya teks: {lain:?}"),
    }
    assert_eq!(r.ukuran, 23);
    assert!(r.mtime.is_some());
    assert_eq!(r.jenis, "teks");
    assert!(env.scope.diizinkan.lock().unwrap().is_empty(), "teks tidak butuh akses aset");
}

#[test]
fn r37_lingkup_aset_kosong_di_awal_dan_hanya_file_gambar_yang_sudah_divalidasi_pratinjau() {
    let env = Lingkungan::baru();
    let gambar = env.file_isi("foto.png", PNG);
    let teks = env.file_isi("catatan.txt", b"halo");
    env.pindai_tmp();
    assert!(env.scope.diizinkan.lock().unwrap().is_empty(), "lingkup aset dimulai kosong");
    // Path yang belum dipratinjau tidak pernah diizinkan, termasuk lewat open/reveal/dan pratinjau yang ditolak.
    let _ = c::preview(&env.st, "C:\\x\\foto.png", None, None);
    assert!(env.scope.diizinkan.lock().unwrap().is_empty());

    c::preview(&env.st, &s(&teks), None, None).unwrap();
    assert!(env.scope.diizinkan.lock().unwrap().is_empty());
    let r = c::preview(&env.st, &s(&gambar), None, None).unwrap();
    assert!(matches!(r.preview, Preview::Gambar { .. }), "{:?}", r.preview);
    assert_eq!(*env.scope.diizinkan.lock().unwrap(), vec![gambar.clone()], "tepat satu file, bukan folder dan bukan pola");
    // Pratinjau ulang file yang sama tidak menambah entri.
    c::preview(&env.st, &s(&gambar), None, None).unwrap();
    assert_eq!(env.scope.diizinkan.lock().unwrap().len(), 1);
}

#[test]
fn keputusan_aset_hanya_untuk_jenis_berpath_dan_hanya_file_biasa() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("a.png");
    std::fs::write(&f, PNG).unwrap();
    let folder = tmp.path().join("map");
    std::fs::create_dir(&folder).unwrap();
    let gambar = |p: &Path| Preview::Gambar { path: p.to_path_buf(), exif: None };
    assert_eq!(keputusan_aset(&gambar(&f)), Some(f.clone()));
    assert_eq!(keputusan_aset(&Preview::Pdf { path: f.clone() }), Some(f.clone()));
    assert_eq!(keputusan_aset(&Preview::Media { path: f.clone() }), Some(f.clone()));
    assert_eq!(keputusan_aset(&gambar(&folder)), None, "folder tidak pernah diizinkan");
    assert_eq!(keputusan_aset(&gambar(&tmp.path().join("tidak_ada.png"))), None);
    assert_eq!(keputusan_aset(&gambar(Path::new("relatif.png"))), None);
    assert_eq!(keputusan_aset(&Preview::Meta { note: "x".into() }), None);
    assert_eq!(keputusan_aset(&Preview::Teks { content: String::new(), truncated: false, hits: 0, ranges: vec![] }), None);
    assert_eq!(keputusan_aset(&Preview::Thumbnail { png: vec![1] }), None);
    // Pola glob dan wildcard tidak pernah lolos sebagai path.
    for pola in ["C:\\x\\*.png", "C:\\x\\**", "C:\\*"] {
        assert_eq!(keputusan_aset(&gambar(Path::new(pola))), None, "{pola}");
    }
}

#[test]
fn gerbang_aset_membatasi_jumlah_file_per_sesi_dan_tidak_mengizinkan_dobel() {
    let tmp = tempfile::tempdir().unwrap();
    let scope = std::sync::Arc::new(ScopePalsu::default());
    let g = GerbangAset::baru(scope.clone());
    let mut dibuat: Vec<PathBuf> = Vec::new();
    for i in 0..(BATAS_FILE_ASET + 3) {
        let f = tmp.path().join(format!("f{i}.png"));
        std::fs::write(&f, PNG).unwrap();
        dibuat.push(f);
    }
    for f in &dibuat[..BATAS_FILE_ASET] {
        assert!(g.izinkan(f), "{f:?}");
        assert!(g.izinkan(f), "izin ulang tidak menambah entri");
    }
    assert_eq!(scope.diizinkan.lock().unwrap().len(), BATAS_FILE_ASET);
    assert!(!g.izinkan(&dibuat[BATAS_FILE_ASET]), "lewat batas: ditolak, tidak diam-diam diizinkan");
    assert_eq!(scope.diizinkan.lock().unwrap().len(), BATAS_FILE_ASET);
    // Contoh kegagalan scope: tidak dianggap diizinkan.
    struct Rusak;
    impl ScopeAset for Rusak {
        fn allow_file(&self, _: &Path) -> Result<(), String> {
            Err("gagal".into())
        }
    }
    let g2 = GerbangAset::baru(std::sync::Arc::new(Rusak));
    assert!(!g2.izinkan(&dibuat[0]));
}

#[test]
fn r38_buka_file_dari_pindaian_dicatat_sekali_dan_path_tak_dikenal_ditolak() {
    let env = Lingkungan::baru();
    let f = env.file_isi("buka_uji_aman_1.txt", b"x");
    env.pindai_tmp();
    c::open_path(&env.st, &s(&f), false).unwrap();
    assert_eq!(tercatat("buka_uji_aman_1").len(), 1);
    assert!(matches!(tercatat("buka_uji_aman_1")[0], Peluncuran::Buka(_)));

    let asing = env.file_isi("buka_uji_asing_2.txt", b"x"); // di disk, tidak dipindai, tidak di riwayat
    let e = c::open_path(&env.st, &s(&asing), false).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dikenal");
    let e = c::reveal_path(&env.st, &s(&asing)).unwrap_err();
    assert_eq!(e.kode, "path_tidak_dikenal");
    assert!(tercatat("buka_uji_asing_2").is_empty(), "Shell tidak boleh tersentuh untuk path yang ditolak");
    let e = c::open_path(&env.st, "relatif.txt", false).unwrap_err();
    assert_eq!(e.kode, "path_tidak_valid");
}

#[test]
fn r38_jenis_yang_bisa_menjalankan_kode_butuh_konfirmasi_dengan_kode_galat_khusus() {
    let env = Lingkungan::baru();
    let f = env.file_isi("buka_uji_skrip_3.bat", b"echo hai");
    env.pindai_tmp();
    let e = c::open_path(&env.st, &s(&f), false).unwrap_err();
    assert_eq!(e.kode, "perlu_konfirmasi");
    assert!(!e.pesan.is_empty());
    assert!(tercatat("buka_uji_skrip_3").is_empty());
    let json = serde_json::to_value(&e).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 2, "galat berbentuk {{ kode, pesan }}");
    c::open_path(&env.st, &s(&f), true).unwrap();
    assert_eq!(tercatat("buka_uji_skrip_3").len(), 1);
}

#[test]
fn r38_buka_di_explorer_menerima_path_dari_pohon_dan_dari_riwayat() {
    let env = Lingkungan::baru();
    let f = env.file_isi("tampil_uji_4.txt", b"x");
    let pindahan = env.file_isi("tujuan/tampil_uji_5.txt", b"x");
    env.pindai(&env.p("tujuan")); // pohon hanya memuat folder tujuan; file lama sudah dibuat di luar pohon
    // Riwayat: tampil_uji_4 pernah dipindah (kini tidak ada di pohon manapun).
    let j = env.st.journal.as_ref().unwrap();
    let item = OpItem { from: f.clone(), to: Some(env.p("lain/tampil_uji_6.txt")), size: 1, ok: true, error: None, dipulihkan: None };
    let id = j.begin(OpKind::Move { dest: env.p("lain") }, std::slice::from_ref(&item)).unwrap();
    j.finish(id, vec![item], OpStatus::Selesai).unwrap();
    env.file_isi("lain/tampil_uji_6.txt", b"x");

    c::reveal_path(&env.st, &s(&pindahan)).unwrap();
    assert!(matches!(tercatat("tampil_uji_5")[0], Peluncuran::Tampilkan(_)));
    // Lokasi baru file yang dipindah dikenali lewat riwayat.
    c::reveal_path(&env.st, &s(&env.p("lain/tampil_uji_6.txt"))).unwrap();
    assert_eq!(tercatat("tampil_uji_6").len(), 1);
    // Lokasi asal yang tercatat juga dikenali; file-nya ada.
    c::open_path(&env.st, &s(&f), false).unwrap();
    assert_eq!(tercatat("tampil_uji_4").len(), 1);
}
