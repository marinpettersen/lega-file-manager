//! Pencari duplikat (R-13 sampai R-17, AC-8 sampai AC-10). Fixture sintetis di folder sementara.

mod common;

use common::Fixture;
use lega_core::dupes::{Cancelled, DupCtl, DupFile, DupGroup, DupProgress, KeepRule, find_duplicates, pick_keep, removal_targets};
use lega_core::ops::{OpError, SkipReason, restat};
use lega_core::tree::{NodeId, Tree};
use lega_core::{ProtectCtx, scan};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const MIB: usize = 1 << 20;
const KIB: usize = 1 << 10;

/// Drive sistem palsu `Q:`: folder sementara tidak terlindungi.
fn ctx_bebas() -> ProtectCtx {
    ProtectCtx::new(Path::new("Q:\\"), Path::new("Q:\\Windows"), Path::new("Q:\\Users\\uji"), Path::new("Q:\\Users"))
}

/// Konteks yang menganggap `root` sebagai folder Windows: isinya terlindungi.
fn ctx_terlindungi(root: &Path) -> ProtectCtx {
    let mut drive = PathBuf::new();
    for c in root.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => drive.push(c.as_os_str()),
            _ => break,
        }
    }
    // Profil = profil yang memuat folder sementara (bila di bawah `Users`), supaya file uji
    // di luar `root` tidak ikut terlindungi sebagai profil pengguna lain.
    let normal: Vec<_> = root.strip_prefix(&drive).unwrap().components().collect();
    let profil = match normal.as_slice() {
        [users, nama, ..] if users.as_os_str().eq_ignore_ascii_case("users") => drive.join("Users").join(nama.as_os_str()),
        _ => drive.join("Users").join("uji"),
    };
    let ctx = ProtectCtx::new(&drive, root, &profil, &drive.join("Users"));
    assert!(lega_core::is_protected(&root.join("x.bin"), &ctx), "root harus terlindungi");
    ctx
}

/// Isi deterministik berbeda per `seed` (xorshift), `len` byte.
fn isi(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn tulis(fx: &Fixture, rel: &str, data: &[u8]) -> PathBuf {
    let p = fx.p(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, data).unwrap();
    p
}

fn pindai(fx: &Fixture) -> Tree {
    scan::scan(fx.path(), &|_| {}, &AtomicBool::new(false)).expect("pindai")
}

fn cari(t: &Tree, min: u64, ctx: &ProtectCtx) -> Vec<DupGroup> {
    find_duplicates(&[t], min, ctx, &DupCtl::default(), &|_| {}, &|_| {}).expect("cari")
}

fn nama(g: &DupGroup) -> Vec<String> {
    g.files.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

fn id_dari(t: &Tree, path: &Path) -> NodeId {
    (0..t.nodes.len() as u32).map(NodeId).find(|&i| t.path_of(i) == path).expect("node")
}

// ------------------------------------------------------------------ R-13, R-14

#[test]
fn r14_ac8_beda_di_tengah_bukan_duplikat() {
    let fx = Fixture::new();
    let a = isi(1, 3 * MIB);
    let mut b = a.clone();
    // Awal (64 KiB pertama) dan akhir (64 KiB terakhir) sama; hanya satu byte di tengah beda.
    b[MIB + 12_345] ^= 0xFF;
    assert_eq!(a[..64 * KIB], b[..64 * KIB]);
    assert_eq!(a[a.len() - 64 * KIB..], b[b.len() - 64 * KIB..]);
    tulis(&fx, "a/besar.bin", &a);
    tulis(&fx, "b/besar.bin", &b);
    let t = pindai(&fx);
    assert!(cari(&t, 1 << 20, &ctx_bebas()).is_empty());

    // Kontrol: salinan sungguhan dari a terdeteksi, jadi hasil kosong tadi bukan kebetulan.
    tulis(&fx, "c/besar.bin", &a);
    let t = pindai(&fx);
    let g = cari(&t, 1 << 20, &ctx_bebas());
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].files.len(), 2);
}

#[test]
fn r13_r14_ac8_duplikat_terdeteksi() {
    let fx = Fixture::new();
    let data = isi(2, 2 * MIB);
    for rel in ["x/a.bin", "y/b.bin", "z/c.bin"] {
        tulis(&fx, rel, &data);
    }
    let kecil = isi(3, 500 * KIB);
    tulis(&fx, "x/kecil1.bin", &kecil);
    tulis(&fx, "y/kecil2.bin", &kecil);
    let t = pindai(&fx);

    let streamed = AtomicUsize::new(0);
    let akhir = Mutex::new(DupProgress::default());
    let g = find_duplicates(
        &[&t],
        1 << 20,
        &ctx_bebas(),
        &DupCtl::default(),
        &|p| *akhir.lock().unwrap() = *p,
        &|_| {
            streamed.fetch_add(1, Ordering::SeqCst);
        },
    )
    .unwrap();
    assert_eq!(g.len(), 1, "pasangan 500 KB di bawah ambang tidak ikut");
    assert_eq!(nama(&g[0]), ["a.bin", "b.bin", "c.bin"]);
    assert_eq!(g[0].size, 2 * MIB as u64);
    assert_eq!(g[0].savings, 4 * MIB as u64);
    assert_eq!(g[0].hash, *blake3::hash(&data).as_bytes(), "hash grup = blake3 seluruh isi");
    assert!(g[0].files.iter().all(|f| f.path.is_file() && f.size == 2 * MIB as u64));
    assert_eq!(streamed.load(Ordering::SeqCst), 1, "on_group dipanggil sekali per grup");
    let p = *akhir.lock().unwrap();
    assert_eq!(p.skipped, 0);
    assert!(p.total > 0 && p.done >= p.total, "progres akhir lengkap: {p:?}");

    // Ambang diturunkan: pasangan 500 KB ikut sebagai grup kedua.
    assert_eq!(cari(&t, 100 * KIB as u64, &ctx_bebas()).len(), 2);
}

#[test]
fn r13_ambang_ukuran_termasuk_batas() {
    let fx = Fixture::new();
    let d = isi(4, MIB);
    tulis(&fx, "a.bin", &d);
    tulis(&fx, "b.bin", &d);
    let k = isi(5, MIB - 1);
    tulis(&fx, "k1.bin", &k);
    tulis(&fx, "k2.bin", &k);
    let t = pindai(&fx);
    let g = cari(&t, MIB as u64, &ctx_bebas());
    assert_eq!(g.len(), 1, "tepat 1 MiB ikut, 1 MiB - 1 tidak");
    assert_eq!(nama(&g[0]), ["a.bin", "b.bin"]);
}

#[test]
fn r14_file_kecil_dihash_seluruhnya() {
    // <= 128 KiB: hash parsial memakai seluruh isi, jadi beda di mana pun terdeteksi.
    let fx = Fixture::new();
    let a = isi(6, 100 * KIB);
    let mut b = a.clone();
    b[50 * KIB] ^= 1; // di tengah, di luar 64 KiB pertama dan terakhir
    tulis(&fx, "a.bin", &a);
    tulis(&fx, "b.bin", &b);
    tulis(&fx, "c.bin", &a);
    tulis(&fx, "d.bin", &b);
    let t = pindai(&fx);
    let g = cari(&t, 1, &ctx_bebas());
    assert_eq!(g.len(), 2);
    let mut n: Vec<_> = g.iter().map(nama).collect();
    n.sort();
    assert_eq!(n, [["a.bin", "c.bin"], ["b.bin", "d.bin"]]);
}

#[test]
fn r13_file_terhapus_dari_pohon_dan_path_ganda_tidak_ikut() {
    let fx = Fixture::new();
    let d = isi(7, 2 * MIB);
    let a = tulis(&fx, "a.bin", &d);
    tulis(&fx, "b.bin", &d);
    let c = tulis(&fx, "c.bin", &d);
    let mut t = pindai(&fx);
    assert_eq!(cari(&t, 1 << 20, &ctx_bebas())[0].files.len(), 3);

    // Pohon yang sama dua kali: file yang sama bukan duplikat dirinya sendiri.
    let g = find_duplicates(&[&t, &t], 1 << 20, &ctx_bebas(), &DupCtl::default(), &|_| {}, &|_| {}).unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].files.len(), 3, "path ganda dihitung sekali");

    let (ia, ic) = (id_dari(&t, &a), id_dari(&t, &c));
    t.apply_removed(&[ia, ic]);
    assert!(cari(&t, 1 << 20, &ctx_bebas()).is_empty(), "sisa satu file: bukan grup");
}

#[test]
fn r13_terlindungi_dikecualikan() {
    let fx = Fixture::new();
    let d = isi(8, 2 * MIB);
    tulis(&fx, "sistem/a.bin", &d);
    tulis(&fx, "sistem/b.bin", &d);
    tulis(&fx, "bebas/c.bin", &d);
    tulis(&fx, "bebas/d.bin", &d);
    let t = pindai(&fx);
    let ctx = ctx_terlindungi(&fx.p("sistem"));
    assert!(!lega_core::is_protected(&fx.p("bebas/c.bin"), &ctx), "file di luar root tidak terlindungi");
    let g = cari(&t, 1 << 20, &ctx);
    assert_eq!(g.len(), 1);
    assert_eq!(nama(&g[0]), ["c.bin", "d.bin"]);

    // Hanya satu salinan di luar area terlindungi: tidak ada grup.
    fs::remove_file(fx.p("bebas/d.bin")).unwrap();
    let t = pindai(&fx);
    assert!(cari(&t, 1 << 20, &ctx).is_empty());
}

#[test]
fn r13_r14_determinisme_dua_kali() {
    let fx = Fixture::new();
    for (seed, ukuran, n) in [(10u64, 2usize, 3usize), (11, 3, 2), (12, 2, 2), (13, 5, 2)] {
        let d = isi(seed, ukuran * MIB);
        for i in 0..n {
            tulis(&fx, &format!("f{}/s{seed}_{i}.bin", (seed + i as u64) % 3), &d);
        }
    }
    let t = pindai(&fx);
    let a = cari(&t, 1 << 20, &ctx_bebas());
    let b = cari(&t, 1 << 20, &ctx_bebas());
    assert_eq!(a, b);
    assert_eq!(a.len(), 4);
    for g in &a {
        let mut urut = g.files.clone();
        urut.sort_by(|x, y| x.path.cmp(&y.path));
        assert_eq!(g.files, urut, "file dalam grup terurut menurut path");
    }
}

// ------------------------------------------------------------------ R-16

#[test]
fn r16_ac9_urut_hemat() {
    let fx = Fixture::new();
    // A: 3 x 2 MiB = hemat 4 MiB. B: 2 x 5 MiB = hemat 5 MiB. C: 2 x 3 MiB = hemat 3 MiB.
    // D: 2 x 4 MiB = hemat 4 MiB (seri dengan A: ukuran lebih besar menang).
    for (seed, ukuran, n, dir) in [(20u64, 2usize, 3usize, "a"), (21, 5, 2, "b"), (22, 3, 2, "c"), (23, 4, 2, "d")] {
        let d = isi(seed, ukuran * MIB);
        for i in 0..n {
            tulis(&fx, &format!("{dir}/{i}.bin"), &d);
        }
    }
    let t = pindai(&fx);
    let g = cari(&t, 1 << 20, &ctx_bebas());
    let hemat: Vec<u64> = g.iter().map(|g| g.savings / MIB as u64).collect();
    assert_eq!(hemat, [5, 4, 4, 3]);
    let ukuran: Vec<u64> = g.iter().map(|g| g.size / MIB as u64).collect();
    assert_eq!(ukuran, [5, 4, 2, 3], "seri penghematan: ukuran terbesar dulu");
    for gr in &g {
        assert_eq!(gr.savings, gr.size * (gr.files.len() as u64 - 1));
    }
}

// ------------------------------------------------------------------ R-17

fn df(path: &str, created: i64, mtime: i64) -> DupFile {
    DupFile { id: NodeId(0), tree_idx: 0, path: PathBuf::from(path), size: 10, mtime, created }
}

fn grup(files: Vec<DupFile>) -> DupGroup {
    let n = files.len() as u64;
    DupGroup { hash: [0; 32], size: 10, savings: 10 * (n - 1), files }
}

#[test]
fn r17_aturan_simpan() {
    let g = grup(vec![df("D:\\a\\1.bin", 300, 900), df("D:\\a\\2.bin", 100, 500), df("D:\\a\\3.bin", 200, 700)]);
    assert_eq!(pick_keep(&g, KeepRule::Terlama), 1, "created paling awal");
    assert_eq!(pick_keep(&g, KeepRule::Terbaru), 0, "mtime paling akhir");

    // Terlama bukan menurut mtime: created menang walau mtime berkata lain.
    let g = grup(vec![df("D:\\x\\1", 100, 900), df("D:\\x\\2", 200, 100)]);
    assert_eq!(pick_keep(&g, KeepRule::Terlama), 0);

    // created tidak diketahui: jatuh ke mtime.
    let u = i64::MIN;
    let g = grup(vec![df("D:\\x\\1", 400, 400), df("D:\\x\\2", u, 150), df("D:\\x\\3", 300, 300)]);
    assert_eq!(pick_keep(&g, KeepRule::Terlama), 1);
    // Keduanya tidak diketahui: tidak pernah dipilih mengalahkan yang diketahui.
    let g = grup(vec![df("D:\\x\\1", u, u), df("D:\\x\\2", 300, 300)]);
    assert_eq!(pick_keep(&g, KeepRule::Terlama), 1);
    assert_eq!(pick_keep(&g, KeepRule::Terbaru), 1);

    // Path terpendek (jumlah karakter), seri menurut urutan path.
    let g = grup(vec![df("D:\\panjang\\sekali\\f.bin", 1, 1), df("D:\\b\\f.bin", 1, 1), df("D:\\a\\f.bin", 1, 1)]);
    assert_eq!(pick_keep(&g, KeepRule::PathTerpendek), 2, "seri panjang: yang lebih dulu menurut path");

    // Seri penuh (waktu sama) jatuh ke file pertama menurut path.
    let g = grup(vec![df("D:\\a\\1", 5, 5), df("D:\\b\\1", 5, 5), df("D:\\c\\1", 5, 5)]);
    assert_eq!(pick_keep(&g, KeepRule::Terlama), 0);
    assert_eq!(pick_keep(&g, KeepRule::Terbaru), 0);
    // Urutan di vektor dibalik: tetap yang pertama menurut path, bukan menurut indeks.
    let g = grup(vec![df("D:\\c\\1", 5, 5), df("D:\\a\\1", 5, 5), df("D:\\b\\1", 5, 5)]);
    assert_eq!(pick_keep(&g, KeepRule::Terlama), 1);
}

#[test]
fn r17_ac9_semua_salinan_ditolak() {
    let g = grup(vec![df("D:\\a", 1, 1), df("D:\\b", 2, 2), df("D:\\c", 3, 3)]);
    // keep di luar jangkauan = tidak ada yang disimpan = semua salinan terhapus: ditolak.
    assert!(matches!(removal_targets(&g, 3), Err(OpError::TidakBerlaku(_))));
    assert!(matches!(removal_targets(&g, usize::MAX), Err(OpError::TidakBerlaku(_))));
    // Grup satu file atau kosong: ditolak.
    assert!(removal_targets(&grup(vec![df("D:\\a", 1, 1)]), 0).is_err());
    let kosong = DupGroup { hash: [0; 32], size: 0, savings: 0, files: vec![] };
    assert!(removal_targets(&kosong, 0).is_err());
    // Untuk setiap keep yang sah (file nyata): persis n-1 target, salinan yang disimpan tidak ikut.
    let (_fx, t) = tiga_salinan();
    let nyata = cari(&t, 1 << 20, &ctx_bebas()).remove(0);
    for keep in 0..3 {
        let tg = removal_targets(&nyata, keep).unwrap();
        assert_eq!(tg.len(), 2);
        assert!(tg.iter().all(|x| x.path != nyata.files[keep].path));
    }
    // Entri dengan path sama dengan yang disimpan tidak pernah ikut jadi target.
    let kembar = |i: usize| DupFile { path: PathBuf::from(nyata.files[i].path.to_string_lossy().to_uppercase()), ..nyata.files[i].clone() };
    let mut g2 = nyata.clone();
    g2.files = vec![nyata.files[0].clone(), kembar(0)];
    assert!(removal_targets(&g2, 0).is_err(), "satu-satunya 'salinan lain' adalah file yang sama");
    let mut g3 = nyata.clone();
    g3.files = vec![nyata.files[0].clone(), kembar(0), nyata.files[1].clone()];
    let tg = removal_targets(&g3, 0).unwrap();
    assert_eq!(tg.len(), 1);
    assert_eq!(tg[0].path, nyata.files[1].path);
}

fn tiga_salinan() -> (Fixture, Tree) {
    let fx = Fixture::new();
    let d = isi(70, 2 * MIB);
    for rel in ["a.bin", "b.bin", "c.bin"] {
        tulis(&fx, rel, &d);
    }
    let t = pindai(&fx);
    (fx, t)
}

#[test]
fn r17_salinan_disimpan_dicek_ulang() {
    // Salinan yang disimpan hilang: menghapus dua lainnya akan menghapus semua salinan. Ditolak.
    let (fx, t) = tiga_salinan();
    let g = cari(&t, 1 << 20, &ctx_bebas()).remove(0);
    fs::remove_file(fx.p("a.bin")).unwrap();
    assert!(matches!(removal_targets(&g, 0), Err(OpError::TidakBerlaku(m)) if m.contains("pindai ulang")));
    // Menyimpan salinan lain yang masih utuh tetap boleh.
    assert_eq!(removal_targets(&g, 1).unwrap().len(), 2);

    // Berubah ukuran.
    let (fx, t) = tiga_salinan();
    let g = cari(&t, 1 << 20, &ctx_bebas()).remove(0);
    fs::write(fx.p("a.bin"), isi(71, MIB)).unwrap();
    assert!(removal_targets(&g, 0).is_err());

    // Ukuran sama, hanya waktu ubah yang berbeda.
    let (fx, t) = tiga_salinan();
    let g = cari(&t, 1 << 20, &ctx_bebas()).remove(0);
    let f = fs::OpenOptions::new().write(true).open(fx.p("a.bin")).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(3600)).unwrap();
    drop(f);
    assert!(removal_targets(&g, 0).is_err());

    // Diganti folder bernama sama.
    let (fx, t) = tiga_salinan();
    let g = cari(&t, 1 << 20, &ctx_bebas()).remove(0);
    fs::remove_file(fx.p("a.bin")).unwrap();
    fs::create_dir(fx.p("a.bin")).unwrap();
    assert!(removal_targets(&g, 0).is_err());
}

#[test]
fn rf_duplikat_berubah_sebelum_hapus() {
    let fx = Fixture::new();
    let d = isi(30, 2 * MIB);
    let a = tulis(&fx, "a.bin", &d);
    let b = tulis(&fx, "b.bin", &d);
    let c = tulis(&fx, "c.bin", &d);
    let t = pindai(&fx);
    let g = &cari(&t, 1 << 20, &ctx_bebas())[0];
    let targets = removal_targets(g, 0).unwrap();
    assert_eq!(targets.iter().map(|x| x.path.clone()).collect::<Vec<_>>(), [b.clone(), c.clone()]);
    for (x, f) in targets.iter().zip(&g.files[1..]) {
        assert_eq!((x.size, x.mtime), (f.size, f.mtime), "target membawa size dan mtime hasil pindai");
        assert_eq!(x.size, 2 * MIB as u64);
        assert_eq!(x.mtime, t.node(f.id).mtime);
    }
    // Belum berubah: lolos cek ulang.
    assert_eq!(restat(&targets[0]), Ok(()));
    // b berubah ukuran, c hilang: dilewati, bukan gagal.
    fs::write(&b, isi(31, MIB)).unwrap();
    fs::remove_file(&c).unwrap();
    assert_eq!(restat(&targets[0]), Err(SkipReason::BerubahSejakDipindai));
    assert_eq!(restat(&targets[1]), Err(SkipReason::Hilang));
    assert!(a.exists());
}

// ------------------------------------------------------------------ file tak terbaca

#[test]
fn r14_file_hilang_dan_terkunci_dilewati_tanpa_gagal() {
    let fx = Fixture::new();
    let d = isi(40, 2 * MIB);
    for rel in ["a.bin", "b.bin", "c.bin", "d.bin", "e.bin"] {
        tulis(&fx, rel, &d);
    }
    let t = pindai(&fx);
    // Sesudah pindai: satu dihapus, satu dikunci eksklusif (tanpa berbagi).
    fs::remove_file(fx.p("c.bin")).unwrap();
    #[cfg(windows)]
    let _kunci = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new().read(true).share_mode(0).open(fx.p("d.bin")).expect("kunci d.bin")
    };
    let akhir = Mutex::new(DupProgress::default());
    let g = find_duplicates(&[&t], 1 << 20, &ctx_bebas(), &DupCtl::default(), &|p| *akhir.lock().unwrap() = *p, &|_| {})
        .expect("tidak gagal");
    assert_eq!(g.len(), 1);
    #[cfg(windows)]
    {
        assert_eq!(nama(&g[0]), ["a.bin", "b.bin", "e.bin"]);
        assert_eq!(akhir.lock().unwrap().skipped, 2);
    }
    #[cfg(not(windows))]
    {
        assert_eq!(nama(&g[0]), ["a.bin", "b.bin", "d.bin", "e.bin"]);
        assert_eq!(akhir.lock().unwrap().skipped, 1);
    }
    let p = *akhir.lock().unwrap();
    assert!(p.done >= p.total, "progres tetap mencapai total walau ada yang dilewati: {p:?}");
}

#[test]
fn r14_semua_salinan_tak_terbaca_bukan_grup() {
    let fx = Fixture::new();
    let d = isi(41, 2 * MIB);
    tulis(&fx, "a.bin", &d);
    tulis(&fx, "b.bin", &d);
    let t = pindai(&fx);
    fs::remove_file(fx.p("b.bin")).unwrap();
    assert!(cari(&t, 1 << 20, &ctx_bebas()).is_empty());
}

// ------------------------------------------------------------------ R-15, AC-10

/// Fixture lambat: 3 salinan 4 MiB, tiap potongan ditunda 150 ms (>= 1 detik kerja total).
fn fixture_lambat() -> (Fixture, Tree) {
    let fx = Fixture::new();
    let d = isi(50, 4 * MIB);
    for rel in ["a.bin", "b.bin", "c.bin"] {
        tulis(&fx, rel, &d);
    }
    let t = pindai(&fx);
    (fx, t)
}

fn tunggu(syarat: impl Fn() -> bool) {
    let mulai = Instant::now();
    while !syarat() {
        assert!(mulai.elapsed() < Duration::from_secs(20), "kehabisan waktu menunggu");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn r15_ac10_jeda_lanjut_batal() {
    let (_fx, t) = fixture_lambat();
    let ctx = ctx_bebas();
    let ctl = DupCtl::default();
    ctl.vertraging_ms.store(150, Ordering::Relaxed);
    let terakhir = Mutex::new(DupProgress::default());
    let waktu: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
    thread::scope(|s| {
        let h = s.spawn(|| {
            find_duplicates(
                &[&t],
                1 << 20,
                &ctx,
                &ctl,
                &|p| {
                    *terakhir.lock().unwrap() = *p;
                    waktu.lock().unwrap().push(Instant::now());
                },
                &|_| {},
            )
        });
        tunggu(|| terakhir.lock().unwrap().done > 0);

        // Jeda: setelah potongan yang sedang jalan selesai, progres tidak maju 200 ms+ (margin lebar).
        ctl.paused.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(600));
        let a = *terakhir.lock().unwrap();
        thread::sleep(Duration::from_millis(500));
        let b = *terakhir.lock().unwrap();
        assert_eq!(a, b, "progres tidak boleh maju selama dijeda");
        assert!(!h.is_finished(), "dijeda: pencarian belum selesai");

        // Lanjut: progres maju lagi.
        ctl.paused.store(false, Ordering::SeqCst);
        tunggu(|| *terakhir.lock().unwrap() != b);

        // Batal: Err(Cancelled).
        ctl.cancel.store(true, Ordering::SeqCst);
        assert_eq!(h.join().unwrap().unwrap_err(), Cancelled);
    });
    // Throttle: antar panggilan (kecuali yang terakhir) >= ~100 ms.
    let w = waktu.lock().unwrap();
    assert!(w.len() >= 5, "ada beberapa tik progres");
    for p in w[..w.len() - 1].windows(2) {
        assert!(p[1] - p[0] >= Duration::from_millis(90), "progres lebih sering dari 100 ms: {:?}", p[1] - p[0]);
    }
}

#[test]
fn r15_ac10_jeda_lalu_lanjut_selesai_dengan_hasil_benar() {
    let (_fx, t) = fixture_lambat();
    let ctl = DupCtl::default();
    ctl.vertraging_ms.store(20, Ordering::Relaxed);
    ctl.paused.store(true, Ordering::SeqCst);
    let ctx = ctx_bebas();
    let n_grup = AtomicUsize::new(0);
    thread::scope(|s| {
        let h = s.spawn(|| {
            find_duplicates(&[&t], 1 << 20, &ctx, &ctl, &|_| {}, &|_| {
                n_grup.fetch_add(1, Ordering::SeqCst);
            })
        });
        thread::sleep(Duration::from_millis(400));
        assert!(!h.is_finished());
        assert_eq!(n_grup.load(Ordering::SeqCst), 0, "dijeda sejak awal: belum ada grup");
        ctl.paused.store(false, Ordering::SeqCst);
        let g = h.join().unwrap().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].files.len(), 3);
        assert_eq!(n_grup.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn r15_ac10_batal_saat_dijeda() {
    let (_fx, t) = fixture_lambat();
    let ctl = DupCtl::default();
    ctl.paused.store(true, Ordering::SeqCst);
    let ctx = ctx_bebas();
    thread::scope(|s| {
        let h = s.spawn(|| find_duplicates(&[&t], 1 << 20, &ctx, &ctl, &|_| {}, &|_| {}));
        thread::sleep(Duration::from_millis(300));
        assert!(!h.is_finished());
        ctl.cancel.store(true, Ordering::SeqCst);
        let mulai = Instant::now();
        assert_eq!(h.join().unwrap().unwrap_err(), Cancelled);
        assert!(mulai.elapsed() < Duration::from_secs(5), "batal harus menembus jeda");
    });
}

#[test]
fn r15_ac10_batal_sebelum_mulai() {
    let (_fx, t) = fixture_lambat();
    let ctl = DupCtl::default();
    ctl.cancel.store(true, Ordering::SeqCst);
    let r = find_duplicates(&[&t], 1 << 20, &ctx_bebas(), &ctl, &|_| {}, &|_| {});
    assert_eq!(r.unwrap_err(), Cancelled);
}

#[test]
fn r15_grup_langsung_dikirim_sebelum_selesai() {
    // Grup kecil (hash penuh cepat) dikirim lewat on_group sementara grup besar masih berjalan.
    let fx = Fixture::new();
    let kecil = isi(60, 2 * MIB);
    tulis(&fx, "k1.bin", &kecil);
    tulis(&fx, "k2.bin", &kecil);
    let besar = isi(61, 6 * MIB);
    tulis(&fx, "b1.bin", &besar);
    tulis(&fx, "b2.bin", &besar);
    let t = pindai(&fx);
    let ctl = DupCtl::default();
    ctl.vertraging_ms.store(60, Ordering::Relaxed);
    let urutan: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let g = find_duplicates(&[&t], 1 << 20, &ctx_bebas(), &ctl, &|_| {}, &|g| urutan.lock().unwrap().push(g.size)).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(*urutan.lock().unwrap(), [2 * MIB as u64, 6 * MIB as u64], "yang cepat muncul lebih dulu");
    assert_eq!(g[0].size, 6 * MIB as u64, "hasil akhir tetap terurut menurut penghematan");
}

// ------------------------------------------------------------------ putaran perbaikan 1

#[test]
fn r15_progres_kandidat_dan_pecahan_tidak_pernah_turun() {
    let (_fx, t) = fixture_lambat();
    let ctl = DupCtl::default();
    ctl.vertraging_ms.store(100, Ordering::Relaxed);
    let rekam: Mutex<Vec<DupProgress>> = Mutex::new(Vec::new());
    let g = find_duplicates(&[&t], 1 << 20, &ctx_bebas(), &ctl, &|p| rekam.lock().unwrap().push(*p), &|_| {}).unwrap();
    assert_eq!(g.len(), 1);
    let r = rekam.lock().unwrap();
    assert!(r.len() >= 5);
    for w in r.windows(2) {
        assert!(w[1].fraction >= w[0].fraction, "pecahan turun: {:?} -> {:?}", w[0], w[1]);
        assert!(w[1].files_done >= w[0].files_done && w[1].files_total >= w[0].files_total);
    }
    assert!(r.iter().all(|p| (0.0..=1.0).contains(&p.fraction) && p.files_done <= p.files_total));
    assert!(r.iter().any(|p| p.fraction > 0.0 && p.fraction < 1.0), "ada tik di tengah jalan");
    assert!(r.iter().any(|p| p.fraction >= 0.3), "tahap penuh terlihat");
    let akhir = r.last().unwrap();
    assert_eq!(akhir.fraction, 1.0);
    assert_eq!((akhir.files_done, akhir.files_total), (6, 6), "3 kandidat x 2 tahap");
}

#[test]
fn r15_pecahan_tanpa_tahap_penuh_berakhir_satu() {
    // Tidak ada yang lolos ke hash penuh (isi beda): tetap berakhir 1.0.
    let fx = Fixture::new();
    tulis(&fx, "a.bin", &isi(80, 2 * MIB));
    tulis(&fx, "b.bin", &isi(81, 2 * MIB));
    let t = pindai(&fx);
    let akhir = Mutex::new(DupProgress::default());
    let g = find_duplicates(&[&t], 1 << 20, &ctx_bebas(), &DupCtl::default(), &|p| *akhir.lock().unwrap() = *p, &|_| {}).unwrap();
    assert!(g.is_empty());
    let p = *akhir.lock().unwrap();
    assert_eq!((p.fraction, p.files_done, p.files_total), (1.0, 2, 2));
}

#[test]
fn r15_dibatalkan_pecahan_bukan_satu() {
    let (_fx, t) = fixture_lambat();
    let ctl = DupCtl::default();
    ctl.cancel.store(false, Ordering::SeqCst);
    ctl.vertraging_ms.store(100, Ordering::Relaxed);
    let akhir = Mutex::new(DupProgress::default());
    let r = thread::scope(|s| {
        let h = s.spawn(|| find_duplicates(&[&t], 1 << 20, &ctx_bebas(), &ctl, &|p| *akhir.lock().unwrap() = *p, &|_| {}));
        tunggu(|| akhir.lock().unwrap().done > 0);
        ctl.cancel.store(true, Ordering::SeqCst);
        h.join().unwrap()
    });
    assert_eq!(r.unwrap_err(), Cancelled);
    assert!(akhir.lock().unwrap().fraction < 1.0);
}

#[test]
fn r13_dua_pohon_berbeda_satu_grup() {
    let (fa, fb) = (Fixture::new(), Fixture::new());
    let d = isi(90, 2 * MIB);
    tulis(&fa, "satu/a.bin", &d);
    tulis(&fb, "dua/b.bin", &d);
    tulis(&fb, "dua/lain.bin", &isi(91, 2 * MIB));
    let (ta, tb) = (pindai(&fa), pindai(&fb));
    let g = find_duplicates(&[&ta, &tb], 1 << 20, &ctx_bebas(), &DupCtl::default(), &|_| {}, &|_| {}).unwrap();
    assert_eq!(g.len(), 1);
    let mut idx: Vec<usize> = g[0].files.iter().map(|f| f.tree_idx).collect();
    idx.sort();
    assert_eq!(idx, [0, 1]);
    for f in &g[0].files {
        let tree = [&ta, &tb][f.tree_idx];
        assert_eq!(tree.path_of(f.id), f.path, "id valid di pohon asalnya");
    }
    assert_eq!(removal_targets(&g[0], 0).unwrap().len(), 1);
}

#[test]
fn r13_min_size_nol_dijepit_file_kosong_tidak_ikut() {
    let fx = Fixture::new();
    fx.file("kosong1.bin", 0);
    fx.file("kosong2.bin", 0);
    tulis(&fx, "k1.bin", b"0123456789");
    tulis(&fx, "k2.bin", b"0123456789");
    let t = pindai(&fx);
    let g = cari(&t, 0, &ctx_bebas());
    assert_eq!(g.len(), 1);
    assert_eq!(nama(&g[0]), ["k1.bin", "k2.bin"]);
    assert_eq!(g[0].size, 10);
}

// ------------------------------------------------------------------ R-17: file fisik yang sama di dua path

#[test]
fn r17_hardlink_bukan_salinan_dan_hanya_dihitung_sekali() {
    let fx = Fixture::new();
    let d = isi(80, 3000);
    let a = tulis(&fx, "a/a.bin", &d);
    fs::create_dir_all(fx.p("b")).unwrap();
    fs::hard_link(&a, fx.p("b/tautan.bin")).unwrap();
    let t = pindai(&fx);
    assert!(cari(&t, 1, &ctx_bebas()).is_empty(), "dua nama untuk file yang sama bukan duplikat (menghapus satu tidak membebaskan apa pun)");
    tulis(&fx, "c/c.bin", &d);
    let t = pindai(&fx);
    let g = cari(&t, 1, &ctx_bebas());
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].files.len(), 2, "hardlink dan aslinya satu entri: {:?}", nama(&g[0]));
    assert_eq!(g[0].savings, 3000);
}

#[test]
fn r17_akar_junction_membuat_file_sama_muncul_dua_kali_tetapi_bukan_dua_salinan() {
    let fx = Fixture::new();
    let d = isi(81, 3000);
    let x = tulis(&fx, "asli/x.bin", &d);
    tulis(&fx, "asli/y.bin", &d);
    let j = fx.junction("tautan", "asli");
    let t1 = scan::scan(&fx.p("asli"), &|_| {}, &AtomicBool::new(false)).unwrap();
    let t2 = scan::scan(&j, &|_| {}, &AtomicBool::new(false)).unwrap();
    let g = find_duplicates(&[&t1, &t2], 1, &ctx_bebas(), &DupCtl::default(), &|_| {}, &|_| {}).unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].files.len(), 2, "x.bin lewat dua path tetap satu file: {:?}", g[0].files.iter().map(|f| f.path.clone()).collect::<Vec<_>>());

    // removal_targets: salinan yang disimpan dan target yang ternyata file yang sama ditolak.
    let md = fs::metadata(&x).unwrap();
    let mk = |p: PathBuf| DupFile { id: NodeId(0), tree_idx: 0, path: p, size: 3000, mtime: lega_core::ops::Target::from_path(&x).unwrap().mtime, created: 0 };
    let _ = md;
    let grup_palsu = grup(vec![mk(x.clone()), mk(j.join("x.bin"))]);
    assert!(matches!(removal_targets(&grup_palsu, 0), Err(OpError::TidakBerlaku(_))), "target yang file-nya sama dengan yang disimpan ditolak");
}

#[test]
fn r17_removal_targets_menolak_bila_identitas_file_tidak_terbaca() {
    let fx = Fixture::new();
    let d = isi(82, 3000);
    let a = tulis(&fx, "a.bin", &d);
    let mtime = lega_core::ops::Target::from_path(&a).unwrap().mtime;
    let mk = |p: PathBuf| DupFile { id: NodeId(0), tree_idx: 0, path: p, size: 3000, mtime, created: 0 };
    // Target ada tetapi identitasnya tidak terbaca (folder tidak bisa dibuka sebagai file): gagal tertutup.
    let folder = fx.dir("bukan_file");
    let g = grup(vec![mk(a), mk(folder)]);
    assert!(matches!(removal_targets(&g, 0), Err(OpError::TidakBerlaku(_))));
}

#[test]
fn r17_salinan_di_karantina_tidak_dihitung_dan_tidak_boleh_jadi_yang_disimpan() {
    let fx = Fixture::new();
    let data = isi(7, 200 * KIB);
    let hidup = tulis(&fx, "foto/a.bin", &data);
    let karantina = tulis(&fx, ".Lega-Karantina/20000229-030405/foto/b.bin", &data);
    assert!(cari(&pindai(&fx), 1, &ctx_bebas()).is_empty(), "satu salinan hidup bukan duplikat");

    // Penjaga kedua: grup lama (sebelum dikarantina) tidak boleh menyimpan salinan di karantina.
    let df = |p: &Path| {
        let t = lega_core::ops::Target::from_path(p).unwrap();
        DupFile { id: NodeId(0), tree_idx: 0, path: t.path, size: t.size, mtime: t.mtime, created: 1 }
    };
    let g = grup(vec![df(&karantina), df(&hidup)]);
    assert!(matches!(removal_targets(&g, 0), Err(OpError::TidakBerlaku(m)) if m.contains("karantina")));

    // Dua salinan hidup tetap ditemukan, tanpa yang di karantina.
    tulis(&fx, "foto/c.bin", &data);
    let g = cari(&pindai(&fx), 1, &ctx_bebas());
    assert_eq!(g.len(), 1);
    assert_eq!(nama(&g[0]), ["a.bin", "c.bin"]);
}
