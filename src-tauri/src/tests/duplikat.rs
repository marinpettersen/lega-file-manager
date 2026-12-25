//! Duplikat lewat perintah (R-13 sampai R-17, AC-9, AC-10). File nyata hanya di folder sementara test;
//! penghapusan lewat `Berkas` palsu.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lega_core::OpItem;
use lega_core::ops::SkipReason;

use super::palsu::*;
use crate::commands as c;
use crate::dto::{DupGroupDto, PilihanDuplikat};
use crate::state::Terpilih;
use lega_core::scan::{HARDLINK_MIN, IdentitasFile};

fn s(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Tiga salinan identik (a, b, c) dan satu file lain berukuran sama tetapi isinya beda.
fn siapkan_tiga_salinan(env: &Lingkungan) -> (PathBuf, PathBuf, PathBuf) {
    let isi = vec![7u8; 3000];
    let a = env.file_isi("satu/a.bin", &isi);
    let b = env.file_isi("dua/b.bin", &isi);
    let cc = env.file_isi("tiga/c.bin", &isi);
    env.file_isi("empat/beda.bin", &vec![8u8; 3000]);
    env.pindai_tmp();
    (a, b, cc)
}

fn jalankan_dupes(env: &Lingkungan) -> Vec<DupGroupDto> {
    let n_sebelum = env.em.ambil("dupes://done").len();
    c::start_dupes(&env.st, Some(1)).unwrap();
    let d = env.em.tunggu_n("dupes://done", n_sebelum + 1).remove(n_sebelum);
    assert_eq!(d["ok"], true, "{d}");
    c::dup_groups(&env.st, 0, 100).groups
}

#[test]
fn r14_ac8_grup_hanya_untuk_isi_sama_dan_urut_penghematan_terbesar_lewat_perintah() {
    let env = Lingkungan::baru();
    siapkan_tiga_salinan(&env);
    env.file_isi("besar/x1.bin", &vec![1u8; 9000]);
    env.file_isi("besar/x2.bin", &vec![1u8; 9000]);
    env.pindai_tmp();
    let g = jalankan_dupes(&env);
    assert_eq!(g.len(), 2, "file beda isi walau ukuran sama tidak ikut");
    assert_eq!((g[0].size, g[0].savings), (9000, 9000));
    assert_eq!((g[1].size, g[1].savings), (3000, 6000), "urut menurut penghematan: ukuran x (salinan - 1)");
    assert!(g.iter().all(|x| x.files.iter().all(|f| !f.path.contains("beda.bin"))));
}

#[test]
fn r15_ac10_duplikat_dapat_dijeda_dan_dilanjutkan_lewat_perintah() {
    let env = Lingkungan::baru();
    siapkan_tiga_salinan(&env);
    // Perlambat pembacaan hash supaya jeda pasti tiba sebelum pekerjaan selesai (tanpa balapan).
    env.st.uji_vertraging_dup_ms.store(80, std::sync::atomic::Ordering::Relaxed);
    let st = env.st.clone();
    let sudah = std::sync::atomic::AtomicBool::new(false);
    env.em.pada("dupes://progress", move |_| {
        // Jeda hanya pada progres pertama; sesudah dilanjutkan, progres berikutnya tidak menjeda lagi.
        if !sudah.swap(true, std::sync::atomic::Ordering::SeqCst) {
            c::pause_dupes(&st, true);
        }
    });
    c::start_dupes(&env.st, Some(1)).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(env.em.ambil("dupes://done").is_empty(), "selagi dijeda, pencarian tidak boleh selesai");
    c::pause_dupes(&env.st, false);
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["ok"], true);
    assert_eq!(c::dup_groups(&env.st, 0, 10).total, 1);
}

#[test]
fn r15_ac10_pembatalan_membuang_grup_yang_sudah_dialirkan() {
    let env = Lingkungan::baru();
    siapkan_tiga_salinan(&env);
    let st = env.st.clone();
    env.em.pada("dupes://group", move |_| {
        c::cancel_dupes(&st);
    });
    let id = c::start_dupes(&env.st, Some(1)).unwrap().id;
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["id"], id);
    assert_eq!(d["ok"], false);
    assert_eq!(d["dibatalkan"], true);
    assert!(!env.em.ambil("dupes://group").is_empty(), "grup sempat dialirkan sebelum dibatalkan");
    let hal = c::dup_groups(&env.st, 0, 10);
    assert_eq!(hal.total, 0, "grup yang sudah dialirkan dibuang bila dibatalkan");
    assert!(c::start_dupes(&env.st, Some(1)).is_ok(), "slot bebas lagi");
}

#[test]
fn hanya_satu_pencarian_duplikat_berjalan() {
    let env = Lingkungan::baru();
    siapkan_tiga_salinan(&env);
    let g = Gerbang::baru();
    let g2 = g.clone();
    env.em.pada("dupes://progress", move |_| g2.tahan());
    c::start_dupes(&env.st, Some(1)).unwrap();
    g.tunggu_sampai();
    assert_eq!(c::start_dupes(&env.st, Some(1)).unwrap_err().kode, "duplikat_berjalan");
    g.buka();
    env.em.tunggu("dupes://done");
}

#[test]
fn start_duplikat_tanpa_pindaian_ditolak() {
    let env = Lingkungan::baru();
    assert_eq!(c::start_dupes(&env.st, None).unwrap_err().kode, "tidak_ada_pindaian");
}

#[test]
fn r17_delete_duplicates_menyimpan_tepat_satu_salinan_dan_memperbarui_grup() {
    let env = Lingkungan::baru();
    let (a, b, cc) = siapkan_tiga_salinan(&env);
    let g = jalankan_dupes(&env);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].files.len(), 3);
    let id = g[0].id.clone();
    // c gagal (dipakai aplikasi lain): grup tersisa b dan c.
    let cc2 = cc.clone();
    *env.berkas.recycle_fn.lock().unwrap() = Some(Arc::new(move |t| {
        let mut rep = semua_berhasil(&[]);
        for x in t {
            if x.path == cc2 {
                rep.skipped.push((x.path.clone(), SkipReason::SedangDipakai("kode 32".into())));
            } else {
                rep.done.push(OpItem { from: x.path.clone(), to: None, size: x.size, ok: true, error: None, dipulihkan: None });
                rep.bytes += x.size;
            }
        }
        Ok(rep)
    }));
    let r = c::delete_duplicates(&env.st, &[PilihanDuplikat { group: id.clone(), keep: s(&b).to_uppercase() }]).unwrap();
    assert_eq!(r.done.len(), 1);
    let t = env.berkas.target_terakhir.lock().unwrap().clone();
    let mut dihapus: Vec<PathBuf> = t.iter().map(|x| x.path.clone()).collect();
    dihapus.sort();
    let mut harap = vec![a.clone(), cc.clone()];
    harap.sort();
    assert_eq!(dihapus, harap, "semua kecuali salinan yang dipilih (huruf besar-kecil tidak dipersoalkan)");
    assert!(t.iter().all(|x| x.size == 3000));

    let hal = c::dup_groups(&env.st, 0, 10);
    assert_eq!(hal.total, 1, "grup tetap ada dengan dua salinan");
    assert_eq!(hal.groups[0].files.len(), 2);
    assert_eq!(hal.groups[0].savings, 3000);
    assert!(hal.groups[0].files.iter().all(|f| f.path != s(&a)));

    // Sisakan satu: grup hilang dari daftar.
    *env.berkas.recycle_fn.lock().unwrap() = None;
    c::delete_duplicates(&env.st, &[PilihanDuplikat { group: id, keep: s(&b) }]).unwrap();
    assert_eq!(c::dup_groups(&env.st, 0, 10).total, 0);
}

#[test]
fn r17_ac9_delete_duplicates_menolak_permintaan_yang_menghapus_semua_salinan() {
    let env = Lingkungan::baru();
    let (a, b, _cc) = siapkan_tiga_salinan(&env);
    let g = jalankan_dupes(&env);
    let id = g[0].id.clone();
    let pilih = |keep: String| PilihanDuplikat { group: id.clone(), keep };

    // keep di luar grup
    let e = c::delete_duplicates(&env.st, &[pilih(s(&env.p("empat/beda.bin")))]).unwrap_err();
    assert_eq!(e.kode, "salinan_tidak_dikenal");
    let e = c::delete_duplicates(&env.st, &[pilih(String::new())]).unwrap_err();
    assert_eq!(e.kode, "salinan_tidak_dikenal");
    // grup yang sama dua kali dengan keep berbeda = tiap salinan akan jadi korban
    let e = c::delete_duplicates(&env.st, &[pilih(s(&a)), pilih(s(&b))]).unwrap_err();
    assert_eq!(e.kode, "grup_ganda");
    // grup tidak ada
    let e = c::delete_duplicates(&env.st, &[PilihanDuplikat { group: "ab".repeat(32), keep: s(&a) }]).unwrap_err();
    assert_eq!(e.kode, "grup_tidak_ada");
    // tanpa pilihan
    assert_eq!(c::delete_duplicates(&env.st, &[]).unwrap_err().kode, "tidak_ada_pilihan");
    // salinan yang disimpan berubah sejak dipindai: core menolak (R-17), perintah meneruskan galatnya
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&a, vec![1u8; 10]).unwrap();
    let e = c::delete_duplicates(&env.st, &[pilih(s(&a))]).unwrap_err();
    assert_eq!(e.kode, "tidak_berlaku");
    assert!(env.berkas.semua().is_empty(), "tidak ada yang sampai ke lega-core: {:?}", env.berkas.semua());
}

#[test]
fn r17_delete_items_dan_karantina_menolak_bila_semua_salinan_satu_grup_ikut_dipilih() {
    let env = Lingkungan::baru();
    let (a, b, cc) = siapkan_tiga_salinan(&env);
    jalankan_dupes(&env);
    let e = c::delete_items(&env.st, &[s(&a), s(&b), s(&cc)]).unwrap_err();
    assert_eq!(e.kode, "salinan_semua");
    let e = c::quarantine_items(&env.st, &[s(&a), s(&b), s(&cc)]).unwrap_err();
    assert_eq!(e.kode, "salinan_semua");
    assert!(env.berkas.semua().is_empty());
    // Sebagian saja boleh.
    assert!(c::delete_items(&env.st, &[s(&a), s(&b)]).is_ok());
}

#[test]
fn ru7_grup_duplikat_dibatasi_per_halaman_dengan_total() {
    let env = Lingkungan::baru();
    for i in 0..5u8 {
        let isi = vec![i + 1; 2000 + i as usize * 100];
        env.file_isi(&format!("a{i}/x.bin"), &isi);
        env.file_isi(&format!("b{i}/x.bin"), &isi);
    }
    env.pindai_tmp();
    let g = jalankan_dupes(&env);
    assert_eq!(g.len(), 5);
    let h1 = c::dup_groups(&env.st, 0, 2);
    assert_eq!(h1.total, 5);
    assert_eq!(h1.groups.len(), 2);
    let h2 = c::dup_groups(&env.st, 4, 2);
    assert_eq!(h2.groups.len(), 1);
    assert_eq!(h1.total_savings, g.iter().map(|x| x.savings).sum::<u64>());
    assert!(h1.groups[0].savings >= h1.groups[1].savings);
    // Batas atas halaman.
    assert!(c::dup_groups(&env.st, 0, 100_000).groups.len() <= 200);
}

#[test]
fn r17_pilihan_otomatis_terlama_terbaru_dan_path_terpendek_dihitung_backend() {
    let env = Lingkungan::baru();
    let (_a, _b, _cc) = siapkan_tiga_salinan(&env);
    let g = jalankan_dupes(&env);
    let k = &g[0].keep;
    for p in [&k.terlama, &k.terbaru, &k.path_terpendek] {
        assert!(g[0].files.iter().any(|f| &f.path == p), "pilihan otomatis harus salah satu salinan: {p}");
    }
    let terpendek = g[0].files.iter().min_by_key(|f| f.path.chars().count()).unwrap();
    assert_eq!(k.path_terpendek.chars().count(), terpendek.path.chars().count());
}

#[test]
fn salinan_yang_dihapus_selagi_pencarian_masih_berjalan_tidak_muncul_di_hasil_akhir() {
    let env = Lingkungan::baru();
    let (a, b, _cc) = siapkan_tiga_salinan(&env);
    let g = Gerbang::baru();
    let g2 = g.clone();
    // Tahan pencarian di progres pertama, sesudah kandidat dikumpulkan; grup pasti baru muncul sesudahnya.
    env.em.pada("dupes://progress", move |_| g2.tahan());
    let id = c::start_dupes(&env.st, Some(1)).unwrap().id;
    g.tunggu_sampai();
    // Hapus a lewat perintah file biasa (bukan lewat grup, karena grup belum ada).
    c::delete_items(&env.st, &[s(&a)]).unwrap();
    g.buka();
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["id"], id);
    assert_eq!(d["ok"], true, "{d}");
    let hasil = c::dup_groups(&env.st, 0, 10);
    assert_eq!(hasil.total, 1, "sisa dua salinan (b dan c) tetap satu grup");
    assert_eq!(hasil.groups[0].files.len(), 2);
    for grup in &hasil.groups {
        assert!(grup.files.iter().all(|f| f.path != s(&a)), "a sudah dihapus dan tidak boleh muncul");
        assert!(grup.files.len() >= 2);
    }
    let _ = b;
}

#[test]
fn r30_menghapus_folder_membuang_semua_anggota_grup_di_bawahnya_dan_menghitung_ulang_penghematan() {
    let env = Lingkungan::baru();
    let (a, _b, _cc) = siapkan_tiga_salinan(&env);
    let g = jalankan_dupes(&env);
    assert_eq!(g[0].files.len(), 3);
    let folder = a.parent().unwrap().to_path_buf(); // "satu": memuat a.bin
    c::delete_items(&env.st, &[s(&folder)]).unwrap();
    let hal = c::dup_groups(&env.st, 0, 10);
    assert_eq!(hal.total, 1);
    assert_eq!(hal.groups[0].files.len(), 2, "a.bin berada di bawah folder yang dihapus");
    assert!(hal.groups[0].files.iter().all(|f| !f.path.contains("satu")));
    assert_eq!(hal.groups[0].savings, 3000);
    // Folder kedua juga hilang: tinggal satu salinan, grup lenyap.
    c::delete_items(&env.st, &[s(&env.p("dua"))]).unwrap();
    assert_eq!(c::dup_groups(&env.st, 0, 10).total, 0);
}

#[test]
fn salinan_di_bawah_folder_yang_dihapus_selagi_pencarian_berjalan_tidak_muncul_di_hasil_akhir() {
    let env = Lingkungan::baru();
    let (a, _b, _cc) = siapkan_tiga_salinan(&env);
    let g = Gerbang::baru();
    let g2 = g.clone();
    env.em.pada("dupes://progress", move |_| g2.tahan());
    c::start_dupes(&env.st, Some(1)).unwrap();
    g.tunggu_sampai();
    c::delete_items(&env.st, &[s(a.parent().unwrap())]).unwrap();
    g.buka();
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["ok"], true, "{d}");
    let hasil = c::dup_groups(&env.st, 0, 10);
    assert_eq!(hasil.total, 1);
    assert!(hasil.groups[0].files.iter().all(|f| !f.path.contains("satu")));
}

#[test]
fn grup_yang_dialirkan_menghormati_salinan_yang_sudah_dihapus_sebelum_disimpan_atau_dipancarkan() {
    let env = Lingkungan::baru();
    let (a, _b, _cc) = siapkan_tiga_salinan(&env);
    // Hash diperlambat supaya progres pertama (sekitar 20 ms) pasti datang sebelum ada grup yang dialirkan.
    env.st.uji_vertraging_dup_ms.store(100, std::sync::atomic::Ordering::Relaxed);
    let g = Gerbang::baru();
    let g2 = g.clone();
    env.em.pada("dupes://progress", move |_| g2.tahan());
    c::start_dupes(&env.st, Some(1)).unwrap();
    g.tunggu_sampai();
    c::delete_items(&env.st, &[s(&a)]).unwrap();
    g.buka();
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["ok"], true, "{d}");
    let grup = env.em.ambil("dupes://group");
    assert!(!grup.is_empty(), "grup sempat dialirkan");
    for ev in &grup {
        let files = ev["group"]["files"].as_array().unwrap();
        assert!(files.iter().all(|f| f["path"].as_str().unwrap() != s(&a)), "a sudah dihapus: {ev}");
        assert!(files.len() >= 2);
        assert_eq!(ev["group"]["savings"], 3000);
    }
}

#[test]
fn r17_delete_items_menolak_bila_alias_fisik_semua_salinan_ikut_dipilih() {
    let env = Lingkungan::baru();
    let isi = vec![5u8; 3000];
    let a = env.file_isi("satu/a.bin", &isi);
    let b = env.file_isi("dua/b.bin", &isi);
    let cc = env.file_isi("tiga/c.bin", &isi);
    std::fs::create_dir_all(env.p("zz")).unwrap();
    let alias = env.p("zz/alias.bin");
    std::fs::hard_link(&a, &alias).unwrap();
    env.pindai_tmp();
    let g = jalankan_dupes(&env);
    assert_eq!(g[0].files.len(), 3, "hardlink hanya satu entri");
    // b, c, dan ALIAS dari a: path a sendiri tidak dipilih, tetapi file fisiknya iya.
    let e = c::delete_items(&env.st, &[s(&b), s(&cc), s(&alias)]).unwrap_err();
    assert_eq!(e.kode, "salinan_semua");
    let e = c::quarantine_items(&env.st, &[s(&b), s(&cc), s(&alias)]).unwrap_err();
    assert_eq!(e.kode, "salinan_semua");
    assert!(env.berkas.semua().is_empty());
    assert!(c::delete_items(&env.st, &[s(&b), s(&alias)]).is_ok(), "c tetap tersisa");
}

fn grup_palsu(i: usize, ukuran: u64, jumlah: usize) -> lega_core::DupGroup {
    let files: Vec<lega_core::DupFile> = (0..jumlah)
        .map(|j| lega_core::DupFile { id: lega_core::NodeId(0), tree_idx: 0, path: format!("Q:\\g{i}\\f{j}.bin").into(), size: ukuran, mtime: 0, created: 0 })
        .collect();
    lega_core::DupGroup { hash: [i as u8; 32], size: ukuran, savings: ukuran * (jumlah as u64 - 1), files }
}

fn target_palsu(p: &str, ukuran: u64) -> Terpilih {
    Terpilih { path: p.into(), size: ukuran, mtime: 0, is_dir: false, name: String::new(), link: false }
}

fn folder_palsu(p: &str, ukuran: u64) -> Terpilih {
    Terpilih { is_dir: true, ..target_palsu(p, ukuran) }
}

type BarisId = (&'static str, Option<(u32, u64)>, u64);

/// Pembaca identitas dari peta `(path, identitas, panjang di disk)`; yang tidak ada di peta tidak bisa dibuka.
fn pembaca_rinci(peta: Vec<BarisId>) -> crate::commands::PembacaId {
    Arc::new(move |p: &std::path::Path| {
        peta.iter().find(|(k, ..)| std::path::Path::new(k) == p).map_or(IdentitasFile::default(), |(_, id, n)| IdentitasFile { id: *id, panjang: Some(*n) })
    })
}

type CatatanId = Arc<std::sync::Mutex<Vec<PathBuf>>>;

fn pembaca_id(peta: &'static [(&'static str, (u32, u64))]) -> (crate::commands::PembacaId, CatatanId) {
    let catatan: CatatanId = Arc::default();
    let c2 = catatan.clone();
    let f: crate::commands::PembacaId = Arc::new(move |p: &std::path::Path| {
        c2.lock().unwrap().push(p.to_path_buf());
        peta.iter().find(|(k, _)| std::path::Path::new(k) == p).map_or(IdentitasFile::default(), |(_, v)| IdentitasFile { id: Some(*v), panjang: Some(1007) })
    });
    (f, catatan)
}

#[test]
fn r17_pemeriksaan_semua_salinan_tidak_membuka_file_untuk_grup_yang_tak_berkaitan() {
    use crate::commands::periksa_semua_salinan;
    // 300 grup berukuran berbeda-beda; yang dipilih hanya dua file berukuran 5000 dan satu berukuran 77.
    let grup: Vec<_> = (0..300).map(|i| grup_palsu(i, 1000 + i as u64, 3)).collect();
    let targets = [target_palsu("Q:\\luar\\a.bin", 5000), target_palsu("Q:\\luar\\b.bin", 5000), target_palsu("Q:\\luar\\c.bin", 77)];
    let (baca, catatan) = pembaca_id(&[]);
    assert!(periksa_semua_salinan(&grup, &targets, baca, Duration::from_secs(5)).is_ok());
    assert!(catatan.lock().unwrap().is_empty(), "tidak ada file yang dibuka: {:?}", catatan.lock().unwrap());

    // Semua salinan satu grup dipilih menurut path: ditolak tanpa membuka apa pun, juga di antara 300 grup lain.
    let mut dipilih: Vec<_> = (0..3).map(|j| target_palsu(&format!("Q:\\g42\\f{j}.bin"), 1042)).collect();
    dipilih.push(target_palsu("Q:\\luar\\z.bin", 5));
    let (baca, catatan) = pembaca_id(&[]);
    let e = periksa_semua_salinan(&grup, &dipilih, baca, Duration::from_secs(5)).unwrap_err();
    assert_eq!(e.kode, "salinan_semua");
    assert!(catatan.lock().unwrap().is_empty());
}

#[test]
fn r17_pemeriksaan_semua_salinan_membaca_identitas_hanya_untuk_yang_belum_diputuskan_dan_gagal_tertutup() {
    use crate::commands::periksa_semua_salinan;
    let grup: Vec<_> = (0..300).map(|i| grup_palsu(i, 1000 + i as u64, 3)).collect();
    // Grup 7 (ukuran 1007): f0 dan f1 dipilih menurut path, f2 hanya lewat alias `Q:\luar\alias.bin` (identitas sama).
    let targets = [target_palsu("Q:\\g7\\f0.bin", 1007), target_palsu("Q:\\g7\\f1.bin", 1007), target_palsu("Q:\\luar\\alias.bin", 1007), target_palsu("Q:\\luar\\x.bin", 9)];
    static PETA: &[(&str, (u32, u64))] = &[("Q:\\g7\\f2.bin", (1, 99)), ("Q:\\luar\\alias.bin", (1, 99))];
    let (baca, catatan) = pembaca_id(PETA);
    let e = periksa_semua_salinan(&grup, &targets, baca, Duration::from_secs(5)).unwrap_err();
    assert_eq!(e.kode, "salinan_semua");
    let dibuka = catatan.lock().unwrap().clone();
    assert!(dibuka.iter().all(|p| p.to_string_lossy() == "Q:\\g7\\f2.bin" || p.to_string_lossy() == "Q:\\luar\\alias.bin"), "hanya yang belum diputuskan: {dibuka:?}");

    // Alias menunjuk file lain: aman.
    static PETA2: &[(&str, (u32, u64))] = &[("Q:\\g7\\f2.bin", (1, 99)), ("Q:\\luar\\alias.bin", (1, 5))];
    let (baca, _) = pembaca_id(PETA2);
    assert!(periksa_semua_salinan(&grup, &targets, baca, Duration::from_secs(5)).is_ok());

    // Identitas tak terbaca: ditolak dengan pesan jelas.
    let (baca, _) = pembaca_id(&[]);
    let e = periksa_semua_salinan(&grup, &targets, baca, Duration::from_secs(5)).unwrap_err();
    assert_eq!(e.kode, "salinan_tak_terperiksa");
    assert!(e.pesan.contains("tidak bisa dibaca") && e.pesan.contains("Tidak ada yang dihapus"), "{}", e.pesan);

    // Waktu habis: ditolak.
    let g = Gerbang::baru();
    let g2 = g.clone();
    let lambat: crate::commands::PembacaId = Arc::new(move |_| {
        g2.tahan();
        IdentitasFile::default()
    });
    let t0 = Instant::now();
    let e = periksa_semua_salinan(&grup, &targets, lambat, Duration::from_millis(150)).unwrap_err();
    assert_eq!(e.kode, "salinan_tak_terperiksa");
    assert!(t0.elapsed() < Duration::from_secs(5));
    g.buka();
}

#[test]
fn r17_folder_dan_file_kosong_yang_tak_berkaitan_tidak_membuat_penghapusan_sah_ditolak() {
    let env = Lingkungan::baru();
    let (a, b, _cc) = siapkan_tiga_salinan(&env);
    // Folder tak berkaitan yang total isinya kebetulan sama dengan ukuran grup, dan file yang memang kosong.
    env.file("foto/x.bin", 3000);
    let kosong = env.file("kosong.txt", 0);
    env.pindai_tmp();
    jalankan_dupes(&env);
    let r = c::delete_items(&env.st, &[s(&a), s(&b), s(&env.p("foto")), s(&kosong)]);
    assert!(r.is_ok(), "c tetap tersisa: {:?}", r.err());
}

#[test]
fn r17_file_kosong_hanya_kandidat_bila_bisa_jadi_nama_kedua_hardlink() {
    use crate::commands::periksa_semua_salinan;
    let lama = Duration::from_secs(20);
    // Grup di bawah ambang dedup hardlink pemindai: nama kedua tercatat dengan ukuran aslinya, jadi 0 B pasti bukan salinan.
    let kecil = [grup_palsu(1, HARDLINK_MIN - 1, 2)];
    let t = [target_palsu("Q:\\g1\\f0.bin", HARDLINK_MIN - 1), target_palsu("Q:\\nol.txt", 0)];
    assert!(periksa_semua_salinan(&kecil, &t, pembaca_rinci(vec![]), lama).is_ok());

    let grup = [grup_palsu(2, HARDLINK_MIN, 2)];
    let t = [target_palsu("Q:\\g2\\f0.bin", HARDLINK_MIN), target_palsu("Q:\\nol.txt", 0)];
    let kode = |peta: Vec<BarisId>| periksa_semua_salinan(&grup, &t, pembaca_rinci(peta), lama).err().map(|e| e.kode);
    // Filesystem tanpa file ID (sebagian drive jaringan): file di disk memang 0 B, jadi bukan salinan.
    assert_eq!(kode(vec![("Q:\\nol.txt", None, 0), ("Q:\\g2\\f1.bin", None, HARDLINK_MIN)]), None);
    // Tercatat 0 B tetapi di disk berisi: bisa jadi nama kedua. Tanpa identitas tetap ditolak.
    assert_eq!(kode(vec![("Q:\\nol.txt", None, HARDLINK_MIN)]).as_deref(), Some("salinan_tak_terperiksa"));
    // Tidak bisa dibuka sama sekali: tidak diketahui, tetap ditolak.
    assert_eq!(kode(vec![]).as_deref(), Some("salinan_tak_terperiksa"));
    // Memang nama kedua dari salinan terakhir.
    let id = Some((1, 9));
    assert_eq!(kode(vec![("Q:\\nol.txt", id, HARDLINK_MIN), ("Q:\\g2\\f1.bin", id, HARDLINK_MIN)]).as_deref(), Some("salinan_semua"));
}

#[test]
fn r17_salinan_terakhir_di_dalam_folder_yang_ikut_dipilih_tetap_ditolak() {
    use crate::commands::periksa_semua_salinan;
    let lama = Duration::from_secs(20);
    let (f0, f1) = (target_palsu("Q:\\g3\\f0.bin", 5000), target_palsu("Q:\\g3\\f1.bin", 5000));
    let mut g = [grup_palsu(3, 5000, 3)];
    g[0].files[2].path = "Q:\\foto\\dalam\\f2.bin".into();
    // Folder yang hanya berisi salinan terakhir (ukurannya sama dengan grup) atau berisi lebih banyak.
    for ukuran in [5000, 9000] {
        let e = periksa_semua_salinan(&g, &[f0.clone(), f1.clone(), folder_palsu("Q:\\foto", ukuran)], pembaca_rinci(vec![]), lama).unwrap_err();
        assert_eq!(e.kode, "salinan_semua", "folder {ukuran} B");
    }
    // Hanya folder yang dipilih: tetap boleh (keputusan Tugas 14, menghapus folder dari Peta Disk).
    g[0].files[0].path = "Q:\\foto\\f0.bin".into();
    g[0].files[1].path = "Q:\\foto\\f1.bin".into();
    assert!(periksa_semua_salinan(&g, &[folder_palsu("Q:\\foto", 15000)], pembaca_rinci(vec![]), lama).is_ok());
    // Juga bila file lain yang kebetulan seukuran ikut dipilih.
    let lain = target_palsu("Q:\\lain.bin", 5000);
    assert!(periksa_semua_salinan(&g, &[folder_palsu("Q:\\foto", 15000), lain], pembaca_rinci(vec![]), lama).is_ok());
}

#[test]
fn r15_ru5_done_menyebut_jumlah_file_dilewati_walau_progres_dibatasi() {
    use std::os::windows::fs::OpenOptionsExt;
    let env = Lingkungan::baru();
    let (a, _b, _cc) = siapkan_tiga_salinan(&env);
    // Dibuka tanpa berbagi: pencari tidak bisa membacanya, jadi dihitung dilewati.
    let _kunci = std::fs::OpenOptions::new().read(true).share_mode(0).open(&a).unwrap();
    c::start_dupes(&env.st, Some(1)).unwrap();
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["ok"], true, "{d}");
    assert_eq!(d["skipped"], 1, "{d}");
}

#[test]
fn r15_done_tanpa_hasil_tidak_mengaku_tahu_jumlah_dilewati() {
    let env = Lingkungan::baru();
    siapkan_tiga_salinan(&env);
    let st = env.st.clone();
    env.em.pada("dupes://group", move |_| {
        c::cancel_dupes(&st);
    });
    c::start_dupes(&env.st, Some(1)).unwrap();
    let d = env.em.tunggu("dupes://done");
    assert_eq!(d["ok"], false);
    assert!(d["skipped"].is_null() && d.as_object().unwrap().contains_key("skipped"), "{d}");
}

#[test]
fn r15_dup_groups_menyebut_pekerjaan_dan_jeda_agar_bisa_diikuti_sesudah_dimuat_ulang() {
    let env = Lingkungan::baru();
    siapkan_tiga_salinan(&env);
    let kosong = c::dup_groups(&env.st, 0, 10);
    assert_eq!((kosong.berjalan, kosong.id, kosong.dijeda), (false, None, false));
    let g = Gerbang::baru();
    let g2 = g.clone();
    env.em.pada("dupes://progress", move |_| g2.tahan());
    let id = c::start_dupes(&env.st, Some(1)).unwrap().id;
    g.tunggu_sampai();
    let jalan = c::dup_groups(&env.st, 0, 10);
    assert_eq!((jalan.berjalan, jalan.id, jalan.dijeda), (true, Some(id), false));
    c::pause_dupes(&env.st, true);
    assert!(c::dup_groups(&env.st, 0, 10).dijeda);
    c::pause_dupes(&env.st, false);
    g.buka();
    env.em.tunggu("dupes://done");
    let selesai = c::dup_groups(&env.st, 0, 10);
    assert_eq!((selesai.berjalan, selesai.id, selesai.dijeda), (false, None, false));
}
