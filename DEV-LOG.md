# DEV-LOG — Lega

Entri terbaru di atas.

## 2026-12-14 — Pemeriksaan arsip: putaran perbaikan 2 (Tugas 12)
- **Apa:**
  1. **Memori path:** satu path entri > 64 KiB = `Rusak` (di penelusur tar, jadi juga untuk `read_entry`); total byte path yang disimpan per arsip > 64 MiB (`MAKS_BYTE_PATH`) = `TerlaluBesar`, untuk zip, tar, tar.gz, dan 7z (bisa diturunkan lewat `test-hooks`: parameter `byte_path` pada `list_entries_batas` dan `search_archives_batas`). `read_entry` tidak mengumpulkan path. Catatan: zip dan 7z sudah memuat semua namanya sendiri saat header diurai; batas ini membatasi salinan yang disimpan Lega.
  2. **tar GNU sparse (typeflag `S`):** blok perluasan 512 byte di antara header dan data dilewati (byte 482 = ada perluasan, byte 504 tiap blok = masih ada lagi; `cancel` dicek tiap blok, file terpotong = `Rusak`). Ukuran terdaftar = ukuran asli (offset 483). `read_entry` entri jarang mengembalikan `ArchiveError::EntriJarang` ("Entri jarang (sparse) di arsip tar belum bisa dibaca"), tidak pernah potongan terkemas sebagai isi file.
  3. Checksum tar bertanda diterima selain yang tak bertanda. Entri terakhir yang datanya lengkap tetapi padding 512 byte-nya hilang dianggap valid (datanya terpotong tetap `Rusak`). 7z: `cancel` dicek sebelum membuka, sesudah header, dan per entri; API sevenz-rust2 tidak punya titik batal, jadi pembacaan header dan dekode blok tidak bisa dihentikan di tengah.
- **Verifikasi:** `cargo test -p lega-core`, clippy bersih, `cargo build -p lega` lulus. RED nyata: lima test baru (sparse, checksum bertanda, padding hilang, path 64 KiB, total path bawaan) ditulis dan dijalankan sebelum kode berubah, dan gagal (sparse hanya terdaftar satu entri berukuran 10, yaitu tersinkron salah; lainnya `Rusak`/`Ok` yang salah). Mutasi (dikembalikan) menggagalkan test: checksum bertanda, padding hilang, blok perluasan tidak dilewati, ukuran asli diabaikan, batas path di penelusur, pembukuan total di zip/7z/tar, penolakan baca entri jarang. Test yang bisa menggantung memakai `dengan_batas` (thread dengan batas waktu); unit test pembatalan memakai sumber tak berujung dengan `assert!` agar gagal, bukan menggantung.

## 2026-12-14 — Pemeriksaan arsip: putaran perbaikan 1 (Tugas 12)
- **Apa (SPEC menang atas keputusan awal):**
  1. **R-21 tampil dan keterangan:** arsip terlalu besar, terkunci, atau rusak selalu tampil di kelompok 3 (nama cocok atau tidak), dengan `archive_hits` nyata bila entrinya terbaca (zip terkunci). Keterangan persis SPEC: "Tidak diperiksa: terlalu besar", "Terkunci", "Rusak". Urutan: arsip Ok dulu (hit menurun, path), lalu yang tidak diperiksa (hit menurun, path).
  2. **Ambang R-21:** `tgz_limit` (2 GiB) = ukuran file tar.gz di disk, dicek dari metadata sebelum dibuka. Penjaga bom dekompresi terpisah, `BOM_DEKOMPRESI_BAWAAN` = 16 GiB (bisa diturunkan lewat `test-hooks`). `cancel` dicek di setiap `read` tar.gz, bukan hanya per entri.
  3. **Panik:** profil release `panic = "unwind"` (sebelumnya `abort`, membuat `catch_unwind` tak berguna); test membaca Cargo.toml akar dan gagal bila kembali ke abort; pengait `test-hooks` memicu panik di parser dan hasilnya `Rusak`.
  4. **Bom memori tar:** header tar kini dibaca sendiri (`tar::Header` hanya untuk satu blok): rekaman nama panjang GNU dan PAX dibatasi 1 MiB sebelum dibaca (lebih = `Rusak`), untuk daftar dan `read_entry`, tar dan tar.gz. Rekaman PAX `path`/`size` ditangani. Nama > 100 karakter (GNU dan PAX) tetap terbaca benar.
  5. **Hanya online (OneDrive):** `scan::atribut` + `hanya_online` dicek dari metadata sebelum membuka; status baru `HanyaOnline`, keterangan "Tidak diperiksa: hanya tersimpan online" (tambahan di luar tiga teks SPEC); `read_entry` mengembalikan `ArchiveError::HanyaOnline`.
  6. **R-37:** kembali ke `PENDING` (milik Tugas 13); test `r37_*` diganti nama `baca_entri_*`.
  7. Calon hanya zip, tar, tar.gz/tgz, 7z. Arsip terlindungi tidak lagi disaring: parameter `ProtectCtx` dihapus. `archive_hits` menghitung file yang cocok; folder dihitung hanya bila tidak ada file cocok (hasil tidak bergantung pada rekaman folder). File yang tidak bisa dibuka = status `TidakBisaDibuka`, keterangan "Tidak bisa dibuka" (tambahan, bukan teks SPEC). Asersi lemah diperketat (ukuran tertulis = `Rusak` persis; pembatalan di tengah entri raksasa dibuktikan unit test dengan sumber tar tak berujung).
- **Tanda tangan:** `search_archives(trees, kw, opts, tgz_limit, on_progress, cancel)`; hook uji `list_entries_batas(path, tgz_limit, maks_entri, bom, cancel)`, `read_entry_batas`, `search_archives_batas`.
- **Verifikasi:** `cargo test -p lega-core`, `cargo clippy -p lega-core --all-targets` (bersih), `cargo build -p lega` lulus. Test ditulis dulu: sebelum kode berubah, berkas test tidak terkompilasi (impor `BOM_DEKOMPRESI_BAWAAN`, `read_entry_batas`; `search_archives` salah jumlah argumen). Uji mutasi (dikembalikan), tiap-tiapnya menggagalkan test: syarat Ok-saja untuk membuang arsip, urutan Ok dulu, ambang ukuran file, batas bom, batas rekaman 1 MiB, cek hanya-online, hitung file+folder, panik diteruskan, `.rar` jadi calon, galat buka jadi Rusak, profil abort, path PAX diabaikan, pembatalan saat `read` dimatikan (unit test tidak pernah selesai, dimatikan manual). Atribut OFFLINE disetel sungguhan lewat `SetFileAttributesW` (placeholder OneDrive tidak bisa dibuat di test), plus unit test murni `periksa_awal`. Tidak ada UI di tugas ini (R-U8 tidak berlaku).

## 2026-12-14 — Pemeriksaan isi arsip (Tugas 12)
- **Apa:** `crates/lega-core/src/archive.rs` (`list_entries`, `read_entry`, `read_entry_limit`, `search_archives`, `ArchiveStatus`, `Entry`, `Listing`, `ArchiveError`, `archive_kind`) dan `tests/archive.rs` (17 test). Dependency baru: `zip` 9.9 (deflate-flate2, bzip2), `tar` 0.4, `flate2` (backend Rust), `sevenz-rust2` 0.28 (tanpa AES; dev-dependency memakai `compress` + `aes256` untuk fixture). `search::mulai_dengan` jadi `pub(crate)`.
- **Kenapa:** kelompok 3 pencarian Rapikan (arsip yang isinya mengandung kata kunci) dan pembacaan satu entri untuk pratinjau. Arsip adalah masukan tidak tepercaya, jadi ketahanan didahulukan.
- **ID spec:** R-20 (kelompok 3), R-21, AC-12, R-37 (hanya pembacaan satu entri arsip; test `r37_*` membuat ID itu keluar dari `PENDING`, sisanya milik Tugas 13), R-22 (`relevant = false`). R-36 tetap di `PENDING`.
- **Keputusan:**
  - Hanya daftar, tidak pernah ekstrak: zip dari direktori pusat (`by_index_data`, tanpa I/O per entri), 7z dari header (anggaran memori 256 MiB), tar dilewati per header dengan `seek` (entri yang isinya melewati ujung file = `Rusak`), tar.gz dialirkan lewat pembungkus penghitung byte: melewati `tgz_limit` = `TerlaluBesar`. Batas 200.000 entri; `cancel` dicek tiap entri dan tiap `read`.
  - Tidak pernah panik / `Err`: tiap arsip dalam `catch_unwind`. Galat urai = `Rusak`; zip dengan bit enkripsi di entri = `Terkunci` (entri tetap terdaftar); 7z `PasswordRequired`/coder AES (juga header terenkripsi) = `Terkunci`. Ekstensi lain (rar, xz, gz tunggal) = `TidakDidukung`.
  - `read_entry`: ukuran tertulis dicek, lalu `take(max + 1)`; 7z solid dibatasi 2 GiB data sebelum target. Path entri hanya dibandingkan sebagai teks (`\` jadi `/`).
  - `search_archives(trees, kw, opts, protect, tgz_limit, on_progress, cancel)`: tambahan `opts` (drive/jenis/`archives`), `ProtectCtx` (arsip terlindungi dilewati, R-12), `tgz_limit`; `on_progress` harus `Sync` (rayon). Calon = file `FileKind::Arsip`, termasuk format tak didukung (hanya tampil bila nama cocok, dengan catatan). `archive_hits` = entri (file dan folder) yang path-nya mengandung kata kunci ternormalisasi (substring). Arsip bukan-Ok hanya tampil bila nama file-nya cocok. Urut `archive_hits` menurun lalu path. Arsip yang namanya cocok juga ada di `search_names`; UI membuang duplikat (Tugas 19).
  - `Listing.total` = jumlah ukuran asli semua entri file.
- **Verifikasi:** `cargo test -p lega-core` lulus semua (17 test arsip), `cargo clippy --all-targets` bersih. Bukti gagal: kode ditulis sebelum test (urutan terbalik dari TDD ideal), jadi bukti lewat uji mutasi (tiap mutasi dikembalikan): perlindungan R-12 dimatikan, batas tgz dimatikan, bit enkripsi zip diabaikan, urutan hit dibalik, syarat nama untuk arsip bukan-Ok dimatikan, batas entri zip dan tar dimatikan, cek terpotong tar dimatikan, `\` tidak dinormalkan, arsip tanpa hit tidak dibuang: masing-masing menggagalkan test. Cek ukuran tertulis dan cek `take(max+1)` di `read_entry` saling menutupi; mematikan satu saja lolos, mematikan keduanya menggagalkan `r37_baca_satu_entri`. Fixture zip terenkripsi: writer zip tidak bisa menulis enkripsi lama, jadi bit 0 flag dinyalakan di header lokal dan pusat zip valid. Tidak ada test untuk panik parser (tidak ada masukan yang diketahui memicunya); `catch_unwind` hanya jaring pengaman. Checklist UI (R-U8): tidak ada UI di tugas ini.

## 2026-12-14 — Pencarian kata kunci & nama mirip (Tugas 11)
- **Apa:** `crates/lega-core/src/search.rs` (`normalize`, `name_score`, `name_score_for`, `search_names`, `Hit`, `MatchGroup`, `SearchOpts`, `KindFilter`, `relevan_awal`) dan `tests/search.rs` (15 test + P-4 `#[ignore]`). Dependency baru: `strsim` 0.11, `unicode-normalization` 0.1 (belum ada di Cargo.toml).
- **Kenapa:** Rapikan perlu menemukan semua file terkait satu kata kunci, termasuk nama yang mirip, sebelum dikumpulkan dan dipindah.
- **ID spec:** R-19, R-20, R-22, AC-11, P-4 keluar dari `PENDING`. R-18 (UI duplikat) dan R-21 (arsip, Tugas 12) tetap; kelompok `Arsip` baru berupa enum, `archive_hits` = 0 dan `archive_note` = `None`.
- **Keputusan:**
  - `normalize`: NFD, buang tanda gabung, huruf kecil (jalur cepat ASCII). Pemisah = karakter non-alfanumerik setelah normalisasi. File: ekstensi terakhir dibuang sebelum dinilai (".gitignore" tetap utuh); folder tidak.
  - Skor: substring = Nama 1,0; (a) pemisah dibuang = Mirip 0,95; (b) Jaro-Winkler maks atas token dan gabungan dua token bersebelahan, >= 0,85, dijepit 0,999. Kata kunci kosong = tanpa hasil; < 3 karakter = hanya Nama.
  - Pagar derau pada (b): hanya token/gabungan dengan panjang dalam +-max(2, panjang_kata_kunci/3). Contoh: "lap" tidak cocok dengan "laporan".
  - `search_names`: akar, node terhapus, dan tautan dilewati; filter jenis dan drive (`root_path.starts_with`); rayon `map_init` dengan buffer per thread (tanpa alokasi per node); `path_of` hanya untuk yang cocok; urut kelompok, skor menurun, path. Folder yang cocok tidak diperluas. `Hit.tree_idx` ditambahkan (NodeId hanya unik per pohon).
- **Verifikasi (putaran awal):** `cargo test -p lega-core` lulus semua, clippy bersih. P-4 (release, 1.000.004 nama, fuzzy menyala): 217 ms (batas 1 detik). Bukti gagal: test ditulis sebelum modul ada (kompilasi gagal: `lega_core::search` tidak ditemukan). Mutasi (dikembalikan), tiap-tiapnya menggagalkan test: skor (a) 1,0; pagar derau dimatikan; `relevant` selalu true; ekstensi ikut dinilai; node terhapus tidak dilewati; tautan tidak dilewati; aksen tidak dibuang. Menghapus jalur cepat ASCII tidak mengubah hasil (hanya kecepatan).
- **Putaran perbaikan 1 (SPEC menang atas keputusan awal):**
  1. R-20(b): token dipecah di batas camelCase (huruf kecil/angka lalu huruf besar; `HTMLParser` = `html`, `parser`) pada teks berhuruf asli, hanya di jalur fuzzy; `tokenize` diekspor untuk uji.
  2. R-20: skor Mirip = maks((a) 0,95, (b) JW), dijepit 0,999. Gabungan token yang persis sama dengan kata kunci dihitung 0,95 (sama dengan (a)), bukan 1,0, agar `ze-ta_rekap` tetap 95%.
  3. Pelipatan Unicode: tanda gabung dibuang hanya bila huruf dasarnya Latin/Yunani/Sirilik, lalu NFC. `하` tidak lagi cocok `학`, `が` tidak cocok `か`; `Zéta` tetap cocok `zeta`. Lebar penuh tidak disamakan dengan ASCII (tanpa NFKD); `İ` menjadi `i`, `ı` tetap berbeda.
  4. Kata kunci bertitik juga dicocokkan dengan nama lengkap (`.pdf`, `notulen.docx`).
  5. Drive dibandingkan per komponen tanpa membedakan huruf besar-kecil. P-4 diperkuat: ~5% nama beraksen/CJK, 10.000 hit tepat.
  - **Verifikasi:** mutasi (dikembalikan) menggagalkan test: camelCase mati, aturan huruf-besar-beruntun mati, (a)-lalu-berhenti, buang semua tanda gabung, tanpa NFC, kata kunci bertitik mati, drive sensitif huruf. P-4 release: lihat laporan.

## 2026-12-14 — Duplikat: putaran perbaikan 1 (Tugas 10)
- **Apa:**
  1. **R-17:** `removal_targets` mengecek ulang salinan yang disimpan (`symlink_metadata`: harus ada, file biasa, ukuran dan mtime sama dengan hasil pindai); kalau tidak, `OpError::TidakBerlaku("Salinan yang disimpan sudah berubah atau hilang; pindai ulang dulu")`. Mencegah hapus yang lain padahal semua salinan sudah tidak utuh.
  2. **R-15:** `DupProgress` kini punya `files_done`/`files_total` (satuan file-tahap, tidak pernah turun) dan `fraction` 0..=1 (tahap parsial 30%, tahap penuh 70%, tidak pernah turun, 1.0 hanya bila selesai tanpa batal). Byte lama dipertahankan. `DupProgress` tidak lagi `Eq` (ada f64).
  3. Dokumen: grup yang sudah dikirim lewat `on_group` harus dibuang pemanggil bila hasilnya `Err(Cancelled)`.
  4. Test dua pohon (`tree_idx` 0 dan 1, satu grup) dan klem `min_size = 0`.
  5. Hash berjalan di `rayon::ThreadPool` sendiri (`available_parallelism`), jadi jeda tidak menahan kolam global. Gagal membuat kolam = jatuh ke kolam global.
- **ID spec:** R-15, R-17, R-13.
- **Verifikasi:** `cargo test -p lega-core` lulus (dupes 24 test, 3 kali tanpa flaky), clippy bersih. Mutasi (dikembalikan): cek ulang keep dimatikan, `r17_salinan_disimpan_dicek_ulang` gagal; klem min dihapus, `r13_min_size_nol...` gagal; pecahan tahap-lokal tanpa penjaga monoton, `r15_progres_kandidat...` gagal; `files_total` tidak bertambah, gagal; `selesai` tidak diset, `r15_pecahan_tanpa_tahap_penuh...` gagal. Catatan: penjaga monoton di thread pemanggil (`maks`) menutupi rumus tahap-lokal; mutasi baru terdeteksi bila keduanya dimatikan, jadi penjaga itu sabuk pengaman. Kolam rayon khusus tidak punya test (perilaku internal, tidak terlihat dari luar).

## 2026-12-14 — Duplikat: pencari blake3 bertahap (Tugas 10)
- **Apa:** `crates/lega-core/src/dupes.rs` (`find_duplicates`, `DupGroup`/`DupFile`, `DupCtl`, `DupProgress`, `KeepRule`, `pick_keep`, `removal_targets`, `Cancelled`) dan `tests/dupes.rs` (18 test). Tidak ada dependency baru (blake3, rayon sudah ada).
- **Kenapa:** menemukan salinan identik tanpa pernah menyentuh data, dan memastikan backend tidak bisa menghapus semua salinan.
- **ID spec:** R-13, R-14, R-15, R-16, R-17, AC-8, AC-9, AC-10 keluar dari `PENDING`.
  - **Sisi UI R-15 masih tersisa (Tugas 17):** daftar yang tampil bertahap di layar Duplikat dan tombol Jeda/Batal di strip atas. Backend sudah menyediakan `on_group` (streaming), `on_progress`, `DupCtl.paused/cancel`.
- **Keputusan:**
  - Kandidat: bukan folder, bukan tautan, belum dihapus dari pohon, `size >= min_size` (dan > 0), bukan area terlindungi (`is_protected` pada `path_of`), minimal dua file seukuran. Path yang sama di dua pohon dihitung sekali (kunci `ops::kunci`), supaya file tidak pernah jadi "duplikat" dirinya sendiri. Hardlink: mengandalkan pemindai yang memberi ukuran 0 pada hardlink kedua dst. untuk file >= 1 MiB (didokumentasikan di modul); di bawah 1 MiB dengan `min_size` diturunkan, hardlink bisa tampil sebagai duplikat (menghapus satu nama tetap tidak merusak data).
  - Tahap: ukuran -> blake3(64 KiB awal ‖ 64 KiB akhir; file <= 128 KiB: seluruh isi, dan hash itu langsung dipakai sebagai hash penuh) -> blake3 penuh dibaca berpotongan 1 MiB. Hash paralel dengan rayon (antar file dan antar grup).
  - File tak terbuka/terbaca (terkunci, hilang, akses ditolak, lebih pendek dari hasil pindai) dibuang diam-diam, dihitung di `DupProgress.skipped`, tidak menggagalkan pencarian.
  - Progres dalam **byte pada tahap berjalan** (`done`/`total` mulai dari 0 saat tahap berganti); file yang dibuang tetap memajukan `done` sebesar rencananya agar bar bisa mencapai 100%. `on_progress` dan `on_group` selalu dipanggil dari thread pemanggil (tidak perlu `Sync`): pekerja jalan di thread terpisah dan mengirim grup lewat channel; pemanggil memproses kiriman dan memanggil progres pertama langsung, lalu paling sering tiap 100 ms, ditambah satu panggilan akhir.
  - Jeda/batal diperiksa antar file dan di dalam loop potongan (tidur 50 ms per pemeriksaan saat dijeda). Batal menembus jeda. `Cancelled` adalah tipe baru di `dupes` (pemindai punya `ScanError::Cancelled`, varian enum, jadi tidak bisa dipakai ulang langsung). Permintaan batal yang masuk sebelum fungsi kembali selalu menang, walau semua grup sudah ditemukan.
  - Urutan: file dalam grup menurut path; grup menurut penghematan menurun, lalu ukuran menurun, lalu path file pertama (deterministik). `on_group` tidak berurutan.
  - `pick_keep`: Terlama = `created` terawal (jatuh ke `mtime` bila tidak diketahui; keduanya tidak diketahui = tidak pernah mengalahkan yang diketahui); Terbaru = `mtime` terakhir (tidak diketahui kalah); PathTerpendek = karakter paling sedikit. Seri apa pun jatuh ke file pertama menurut urutan path, lalu indeks.
  - `removal_targets`: `OpError::TidakBerlaku` bila grup < 2 file atau `keep` di luar jangkauan; entri lain yang path-nya sama dengan `keep` (tanpa membedakan huruf besar/kecil) tidak ikut jadi target; target kosong = galat. Target membawa `size`/`mtime` hasil pindai, jadi `restat` (Tugas 8) melewati file yang berubah atau hilang ("Berubah sejak dipindai").
  - Penambahan di luar plan: `DupFile.tree_idx` (NodeId hanya unik per pohon), `DupProgress.skipped`, `DupCtl.vertraging_ms` (pengait uji di balik fitur `test-hooks`), `Serialize` (hash ditulis heksadesimal).
- **Verifikasi:**
  - `cargo test -p lega-core` lulus (tests/dupes.rs 18 test, diulang 4 kali tanpa flaky; `spec_trace` lulus), `cargo clippy -p lega-core --all-targets` bersih, `cargo build -p lega` lulus.
  - Test dan kode ditulis bersamaan, jadi pembuktian gagalnya lewat uji mutasi (tiap satu dikembalikan, semuanya menggagalkan test yang dituju): hash penuh dilewati (`r14_ac8_beda_di_tengah...`, `r13_r14_ac8_...`); pemeriksaan jeda dimatikan (3 test r15_ac10); cek terlindungi dimatikan; cek `keep` dimatikan; urut menaik; Terlama memakai mtime; dedup path ganda dimatikan; progres tanpa throttle; file hilang membatalkan pencarian; mtime target 0; ambang eksklusif. Mutasi "batal menang di akhir" dibuang **selamat**: pembatalan tetap tertangkap pekerja di tengah jalan, jadi cek akhir hanya sabuk pengaman (tidak bisa dibedakan dari luar).
  - Test jeda tidak bergantung kecepatan disk: pengait `vertraging_ms` memperlambat tiap potongan (150 ms, kerja total >= 1 detik), dan margin lebar (600 ms untuk mengendap, lalu 500 ms tanpa kemajuan).
  - Kunci eksklusif file (Windows, `share_mode(0)`) dipakai untuk menguji file terkunci; di non-Windows diganti ekspektasi tanpa kunci.
- **Batasan:** hardlink kecil (< 1 MiB, `min_size` diturunkan) tidak dikenali (lihat atas). Perlindungan memakai `is_protected` leksikal pada tiap kandidat; penghapusan tetap memeriksa ulang di backend (R-12) lewat operasi hapus.

## 2026-12-14 — Pindah: putaran perbaikan 1 (Tugas 9)
- **Apa:**
  1. **Hapus sumber hanya yang terverifikasi.** `sidik_pohon` kini menyimpan manifest sumber (path relatif, ukuran, hash, mtime). `hapus_sumber` mengecek ulang tiap file (`symlink_metadata`: ukuran + mtime sama dengan manifest) sebelum menghapus; folder hanya dengan `remove_dir` dari bawah ke atas. File baru atau berubah dibiarkan dan dilaporkan "Berubah selama disalin"; item tetap dihitung sudah dipindah. Pengait uji `sesudah_verifikasi`.
  2. **Perlindungan dan "di dalam item" menembus tautan.** Tujuan: bentuk leksikal + `canonicalize` tujuan (atau induk untuk folder baru). Sumber: `terlindungi_nyata` (leksikal + induk kanonik) di `saring`, jadi berlaku juga untuk hapus dan karantina. Canonicalize gagal = hanya leksikal (tidak pernah membuka perlindungan).
  3. **Item gagal tidak menyimpan `to` rencana** (`OpItem.to = None` sebelum `finish`): dulu nama rencana A bisa jadi nama tempat B mendarat, dan urungkan entri `TidakSelesai` memindahkan berkas B ke asal A.
  4. **Pengait uji di balik fitur `test-hooks`** (dev-dependency self-referensi). `rusakkan` tidak panik pada file kosong.
  5. **`MovePlan.space_ok: Option<bool>`**: `None` = ruang kosong tidak terbaca (UI "Tidak tersedia"). `move_items` menolak salinan antar drive bila `None` (rename tetap jalan, butuh 0 ruang). Cadangan: bila path > 260 karakter membuat API ruang gagal, dipakai root drive (ditemukan oleh test Unicode/path panjang).
  6. **Tautan = name-surrogate saja** (`file_type().is_symlink()`, aturan pemindai); file cloud terunduh (0x400 tanpa bit recall) disalin biasa. Placeholder hanya-online (`scan::hanya_online`: 0x400000, 0x40000, 0x1000) tidak dibaca saat pindah antar drive: dilewati "Hanya tersimpan online" dan tetap di sumber; rename satu volume tidak membaca isi, jadi ikut pindah.
  7. Kecil: nama sementara selalu berakhiran `.lega-sementara` (`.nama (2).lega-sementara`); kegagalan membuang salinan sementara masuk `skipped`; `unique_name` mengembalikan `Option` (tambahan `unique_name_folder`); `dengan_akhiran(p, n, folder)`: folder `v1.2 release (2)`; galat sisi tujuan 2/3 = "Folder tujuan tidak ditemukan"; `restat` ulang tepat sebelum tiap item; `ctx_sistem` tidak lagi bergantung pada letak TEMP; test throttle memakai penerima lambat (15 ms) sehingga tanpa throttle jaraknya ~15 ms dan test gagal.
- **Tidak dibawa saat menyalin antar volume:** aliran data alternatif (ADS), atribut selain read-only, dan waktu pembuatan (hanya isi, mtime file, read-only). Mtime folder dicoba disamakan (upaya terbaik).
- **Tertunda untuk pemilik (SPEC §13):** tautan (dan placeholder hanya-online) di dalam folder yang dipindah antar drive tetap di sumber, jadi sumber tidak sepenuhnya "hilang" seperti kata AC-13. Perlu keputusan/revisi spec; belum diubah.
- **ID spec:** R-12, R-24, R-26, R-34, AC-13, AC-15, AC-19.
- **Verifikasi:** `cargo test -p lega-core` lulus (tests/movefs.rs 32 test), `cargo clippy -p lega-core --all-targets` bersih, `cargo build -p lega` lulus. Uji mutasi (dikembalikan tiap kali), semuanya menggagalkan test yang dituju: hapus tanpa cek manifest; kanonik tujuan Existing, New dimatikan (junction ke area terlindungi / ke dalam item lolos); kanonik sumber dimatikan; `to` item gagal tidak dikosongkan; ruang `None` diloloskan; placeholder online dibaca; `restat` per item dibuang; galat tujuan dipetakan Hilang. Catatan: `canonicalize(&dir)` tambahan pada kandidat tujuan sengaja berlapis dengan cabang `Existing`/`New` (mematikan satu cabang saja tidak cukup untuk menggagalkan test; mematikan keduanya gagal). Test throttle sempat flaky (selisih mikrodetik antara `last` dan cap waktu); toleransi 10 ms ditambahkan.
- **Batasan:** hit "hydrated OneDrive file disalin biasa" tidak bisa diuji otomatis (tidak ada reparse cloud sintetis); aturannya satu baris `is_symlink()`. Pemulihan dari Recycle Bin masih memakai akhiran gaya file untuk folder (tipe item tidak diketahui).

## 2026-12-14 — Pindah: rename / salin-verifikasi-hapus, urungkan (Tugas 9)
- **Apa:** `crates/lega-core/src/ops/movefs.rs` (`Dest`, `MovePlan`, `plan_move`, `MoveOpts`, `space_ok`, `unique_name`, `move_items`, `undo_move`) dan `tests/movefs.rs` (23 test). `delete::undo_with(op_id, j, &MoveOpts)` baru; `undo` memanggilnya dan kini menangani `OpKind::Move`. Dependency baru: `blake3` 1 (sudah ada di Tech Stack). Refaktor kecil: `dengan_akhiran` dan `ada` pindah ke `ops/mod.rs` sebagai satu-satunya implementasi akhiran nama ` (2)` (dipakai `unique_name`, karantina, urungkan); `selesaikan` menerima status; helper `delete.rs` (`saring`, `hapus_pohon`, `hapus_file`, `idx_relevan`, `catat_pulih`, `Hitung`, `platform`) jadi `pub(super)`. `OpReport.dibatalkan` baru. `alasan_io`: kode 112/39 = "Ruang kosong di tujuan tidak cukup".
- **Kenapa:** pindah adalah operasi paling berisiko pada data: sumber hanya boleh hilang setelah salinan terbukti identik.
- **ID spec:** R-23, R-24, R-25, R-26, R-27, AC-13, AC-14, AC-15, AC-19 keluar dari `PENDING` (R-34 sudah keluar sejak Tugas 8; kini cabang Move-nya juga diuji).
  - **Sisi UI masih tersisa:** R-23 (dialog folder Windows, daftar "Terakhir dipakai"), R-26 (teks dialog dan tombol Pindahkan nonaktif), AC-15 (tombol nonaktif) dibangun di Tugas 18. Backend menyediakan `MovePlan.blocked/space_ok/instant/copy/est_secs`.
- **Keputusan:**
  - Urutan `move_items`: normalisasi, tujuan diperiksa (`blokir`: nama sah, induk ada, terlindungi, di dalam/sama dengan item, juga setelah menembus tautan di leluhur lewat `canonicalize`), sumber (`is_protected` + `restat`), gerbang ruang, `Journal::begin` (gagal = tidak menyentuh apa pun), folder baru dibuat (`Dest::New`) baru setelah `begin` dan dibuang lagi bila tidak ada item yang berhasil, kerjakan per item, `finish` (gagal = hasil tetap, `journal_error`). Tujuan ditolak atau ruang kurang = `OpError::TidakBerlaku`, tanpa entri riwayat.
  - Satu volume = nomor seri volume sama (`GetVolumeInformationByHandleW` pada handle yang dibuka tanpa akses; sumber dibuka sebagai tautan itu sendiri, tujuan mengikuti tautan). Seri tak terbaca dianggap beda volume (jalur salin, aman). Rename gagal dengan 17 jatuh ke salin. Rename memakai `move_no_replace` (tanpa timpa); balapan "sudah ada" dicoba nama berikutnya.
  - Antar volume: salin ke `.<nama>.lega-sementara` (potongan 1 MiB, `sync_all`, mtime dipertahankan, atribut read-only dibawa), sidik blake3 per file rekursif (struktur + ukuran + hash, dua sisi), ganti nama ke nama akhir tanpa timpa, baru hapus sumber (`hapus_sumber`, mirror `hapus_pohon` tetapi tautan dibiarkan). Hash beda atau salin gagal: hanya salinan sementara yang dibuang (`hapus_pohon`, tautan sebagai tautan), sumber tidak disentuh, item dicatat gagal.
  - **Tautan di dalam folder yang disalin antar drive:** tidak diikuti, tidak disalin, **dan tidak dihapus**: tetap di lokasi asal (folder induknya juga tinggal), dilaporkan di `skipped` ("Tautan tidak ikut dipindahkan, tetap di lokasi asal"), item folder tetap berstatus berhasil. Dipilih ini daripada membuat ulang junction (butuh `FSCTL_SET_REPARSE_POINT`) supaya tidak ada yang hilang. Item terpilih yang berupa tautan tidak disalin antar drive (ditolak per item); satu volume tetap bisa di-rename.
  - Ruang: `space_ok(free, need)` murni = `need == 0 || free >= need + max(1 MiB, 1%)` (margin dari `delete::margin_kapasitas`). Free tak terbaca = dianggap cukup (kegagalan di tengah salinan tetap aman). `plan_move` memakai volume nyata; `move_items` dengan `force_copy` menghitung semua item sebagai salinan.
  - Batal: dicek antar item, antar potongan salin, dan antar potongan hash. Item yang sedang disalin: salinan sementara dibuang, sumber utuh. Item selesai tetap pindah, sisanya `skipped` "Dibatalkan", `OpReport.dibatalkan = true`, status `TidakSelesai`. Sumber hilang di tengah jalan (`Hilang` saat dikerjakan) juga `TidakSelesai`.
  - Progres: panggilan pertama langsung, lalu paling sering tiap 100 ms, ditambah satu panggilan akhir (selesai = total).
  - Urungkan: item `ok` (atau semua bila `TidakSelesai`, kecuali yang sudah `dipulihkan`) dikembalikan ke induk asalnya lewat `pindahkan_item` yang sama (rename atau salin-verifikasi-hapus), nama bebas lewat akhiran (tidak menimpa; `renamed` dilaporkan), folder asal dibuat ulang bila hilang. Item gagal pada entri terputus hanya dipulihkan bila asalnya kosong dan tujuannya ada. Pelacakan sebagian lewat `dipulihkan` seperti Tugas 8.
  - Item yang sudah berada di folder tujuan dilewati ("Sudah berada di folder tujuan"). Path tujuan relatif atau memuat `.`/`..` ditolak.
  - Hook uji: `MoveOpts.force_copy` dan `#[doc(hidden)] rusak_salinan` (membalik satu byte salinan sebelum verifikasi). Disebut hook publik tersembunyi, bukan `#[cfg(test)]`, karena test integrasi tidak melihat `cfg(test)` crate.
- **Verifikasi:**
  - `cargo test -p lega-core`: semua lulus (tests/movefs.rs 23 lulus), `cargo clippy -p lega-core --all-targets` bersih, `cargo build -p lega` lulus.
  - Test dan kode ditulis bersamaan, jadi pembuktian gagalnya lewat uji mutasi (tiap satu dikembalikan): verifikasi selalu lolos (`r24_ac13_verifikasi_gagal_sumber_utuh` gagal); sumber tidak dihapus setelah salin (5 test gagal); tautan diikuti saat salin (`r24_tautan_di_dalam_folder_tidak_diikuti` gagal); progres tanpa throttle (`r24_progres_dibatasi_100ms...` gagal); sumber hilang bukan `TidakSelesai` (`rf_sumber_hilang_di_tengah` gagal); cek tujuan-di-dalam-item dimatikan (`r23_ac15_...` gagal); cek tujuan terlindungi dimatikan (`r23_tujuan_terlindungi...` gagal). Mutasi "cek batal di loop salin dihapus" **selamat**: pembatalan tetap tertangkap oleh cek di loop hash, jadi dua cek itu berlapis dan hasil akhirnya sama; tidak ada test yang bisa membedakannya dari luar.
  - Ditemukan saat menulis test: `ProtectCtx::new` dengan drive dan `system_root` berbeda drive = konteks rusak yang melindungi SEMUA path, sehingga test "terlindungi" lulus palsu. Test memakai `ctx_sistem` yang menegaskan folder sistem terlindungi dan folder sebelahnya tidak.
- **Batasan:**
  - Drive kedua tidak ada di mesin uji: jalur antar volume nyata diuji lewat `force_copy` (rename pada volume yang sama tetap diuji dengan indeks file NTFS).
  - Ada jeda kecil antara verifikasi dan penghapusan sumber: perubahan pada sumber di jeda itu tidak terdeteksi (hash dihitung sebelumnya).
  - Entri terputus saat penghapusan sumber (crash): salinan akhir lengkap ada di tujuan, sumber mungkin tinggal sebagian; urungkan memulihkan lewat nama bebas, tidak ada yang tertimpa.
- **Catatan serah terima:** Tugas 14: `move_items` di thread latar, progres dan `cancel` dari `AppState`, tampilkan `OpReport.skipped`, `dibatalkan`, `journal_error`. Tugas 18: dialog memakai `plan_move` (`blocked` = alasan nonaktif, `space_ok`).

## 2026-12-14 — Hapus aman: putaran perbaikan 1 (Tugas 8)
- **Apa:**
  1. **Urungkan Recycle Bin menurut id.** `delete_to_recycle` membaca isi bin sebelum dan sesudah mendaur. Id item baru (selisih, path asli cocok, tepat satu) dicatat di `OpItem.to`. `undo` memulihkan hanya id itu (fungsi murni `cocokkan_bin`). Id hilang = "Recycle Bin sudah dikosongkan". Tanpa id (entri terputus atau daftar bin gagal dibaca) hanya dipulihkan bila tepat satu kandidat yang dihapus setelah operasi dimulai; lebih dari satu = ditolak ("Tidak bisa dipastikan..."). Field baru `OpItem.dipulihkan: Option<PathBuf>` (serde `default`, tidak ditulis bila kosong; baris lama tetap terbaca, diuji): item yang pulih pada urungkan sebagian dicatat lewat `finish`, jadi urungkan ulang tidak menyentuh atau melaporkannya lagi. Berlaku untuk Recycle dan karantina.
  2. **`empty_quarantine` hanya item relevan** (`idx_relevan`: yang `ok`, atau semua bila `TidakSelesai`, kecuali yang sudah dipulihkan). Item gagal yang tujuan rencananya menunjuk ke folder operasi lain tidak disentuh. `reparse_di_leluhur` mengecek setiap komponen dari root drive sampai induk item (`symlink_metadata`), termasuk `.lega-karantina` dan folder waktu. Ada tautan: kosongkan dan urungkan menolak item itu (`SebagianGagal`). Karantina juga menolak folder karantina/folder waktu yang ternyata tautan.
  3. **Perencanaan karantina murni:** `rencana_karantina(from, akar, nama)` (root, `rel_under`, tujuan, validasi `karantina_sah`) diuji tanpa disk untuk `C:\`, `\\?\C:\`, dan UNC. `quarantine_in` jadi `#[doc(hidden)]` (hanya untuk test). `karantina_impl` menolak root yang `.lega-karantina`-nya terlindungi (`Terlindungi`).
  4. **Ketahanan:** `.expect` diganti zip. Thread COM panik direkonsiliasi (`rekonsiliasi`): asal hilang dan id baru ada di bin = berhasil; lainnya gagal. `delete_to_recycle` menolak item di dalam `.lega-karantina` dengan `Gagal("Item karantina dikosongkan lewat Riwayat")`. Teks error `OpError` tidak lagi memuat teks OS/trash: diganti "(kode N)" / "(kode 0x...)".
- **ID spec:** R-12, AC-7, R-28, R-31, R-32, R-33, R-34.
- **Catatan:** R-34/AC-19 pindah diuji di Tugas 9; R-28 dialog di Tugas 18.
- **Verifikasi:**
  - `cargo test -p lega-core`: 93 lulus, 2 `#[ignore]`; clippy bersih; `cargo build -p lega` lulus.
  - Test baru: unit (`ops::delete::tests`) `r34_id_baru_dari_selisih_isi_bin`, `r34_cocokkan_bin_menurut_id_bukan_hapus_terakhir` (path sama dihapus dua kali, id hilang), `r28_rekonsiliasi_setelah_thread_com_panik`, `r32_rencana_karantina_root_drive_tanpa_disk`, `r28a_alasan_trash_berbahasa_indonesia`. Integrasi: item gagal menunjuk folder operasi lain, junction di tingkat folder waktu (juga cabang `SebagianGagal`), `empty_quarantine` menolak terlindungi, folder karantina terlindungi, hapus menolak isi karantina, urungkan sebagian lalu ulang, urungkan dan kosongkan entri `TidakSelesai`, Unicode + path > 260 karakter bolak-balik. Jurnal: baris lama tanpa `dipulihkan`.
  - Uji mutasi (dikembalikan), tiap satu menggagalkan test: id diabaikan saat mencocokkan; isi bin sebelum diabaikan; filter `dipulihkan` dibuang; kosongkan memakai semua item; cek tautan leluhur dimatikan; tujuan tanpa folder waktu; cek root karantina terlindungi dimatikan (test diperbaiki dulu: versi pertama lulus karena targetnya sendiri ikut terlindungi sebagai profil lain); rekonsiliasi dimatikan; hapus isi karantina diizinkan; awalan `\\?\` dibuang (test path panjang gagal).
  - `r28_r34_ac16_recycle_dan_pulihkan` dijalankan sekali lagi manual (`--exact`): lulus, kini juga memastikan id bin tercatat. Test kosongkan Recycle Bin tetap tidak dijalankan.
- **Batasan tetap:** balapan TOCTOU `restore_all` (lihat entri sebelumnya) dibiarkan dan terdokumentasi.

## 2026-12-14 — Hapus aman: Recycle Bin, karantina, kosongkan, urungkan (Tugas 8)
- **Apa:** `crates/lega-core/src/ops/mod.rs` (`Target`, `normalize_selection`, `restat`, `SkipReason`, `OpReport`, `OpError`) dan `ops/delete.rs` (`delete_to_recycle`, `quarantine`, `quarantine_in`, `empty_quarantine`, `mark_recycle_emptied`, `empty_recycle_bin`, `undo`). Dependency baru: `trash` 5.4 (tanpa fitur bawaan, hanya `coinit_apartmentthreaded`; di Windows cuma menarik `log` + `windows` 0.62 yang sudah ada), fitur `windows` `Win32_System_Com`. `scan::waktu` jadi `pub(crate)` supaya `restat` memakai rumus mtime yang sama dengan pemindai. Test di `tests/delete.rs` (18 test + 2 `#[ignore]`).
- **Kenapa:** jalur hapus dan karantina adalah satu-satunya tempat Lega mengubah file pengguna; aturan keselamatan CLAUDE.md ditegakkan di backend.
- **ID spec:** R-28, R-31, R-31a, R-32, R-34, AC-16, AC-17 keluar dari `PENDING` (R-12/AC-7 dan R-28a/AC-17a sudah keluar; kini sisi command hapus dan karantina juga terbukti). Catatan:
  - R-34: urungkan karantina dan Recycle Bin dibangun di sini; **urungkan pindah dibangun di Tugas 9** (`undo` entri `Move` kini mengembalikan `TidakBerlaku`).
  - R-28 sisi dialog konfirmasi, R-29, R-30, R-35, AC-17b (teks toast) tetap `PENDING` untuk UI. AC-17b sisi backend siap: angka "dibebaskan" = ruang kosong drive sesudah dikurangi sebelum, dari `empty_recycle_bin`.
- **Keputusan:**
  - Urutan setiap operasi: normalisasi seleksi, `is_protected` (backend), `restat`, gerbang kapasitas (Recycle), `Journal::begin` (gagal = tidak menyentuh apa pun, termasuk tidak membuat folder karantina), kerjakan per item, `Journal::finish`. Gagal `finish`/`set_status` setelah berkas berubah tidak menghilangkan hasil: `OpReport.journal_error`. Item yang dilewati tidak menghentikan item lain. Tidak ada item yang lolos gerbang = tidak ada entri riwayat, `op_id = 0`.
  - **Recycle Bin tanpa hapus permanen:** dipakai `trash` 5.4.2 per item. Kode sumbernya (`src/windows.rs`) memakai `ITransferSource::RecycleItem`, bukan `IFileOperation::DeleteItem`; `RecycleItem` hanya mendaur dan meninggalkan item yang tidak bisa didaur dengan kode `COPYENGINE_E_RECYCLE_*` (dipetakan ke `TerlaluBesarUntukRecycleBin`). Jadi tidak ada flag yang bisa membuat Windows menghapus permanen diam-diam (R-28a), dan pencegahannya terjadi sebelum data hilang, bukan dideteksi sesudahnya. Sukses hanya diklaim bila `RecycleItem` mengembalikan item baru (windows-rs menolak pointer null) dan path asal memang sudah tidak ada. Panggilan COM di thread khusus apartment-threaded.
  - Gerbang kapasitas: per drive, `recycle_batch_ok(total + max(1 MiB, 1% total))` sekali; ditolak = semua target drive itu `TerlaluBesarUntukRecycleBin` (tidak sebagian). Drive yang tidak ada di daftar juga ditolak.
  - `restat`: file dibandingkan ukuran dan mtime, lalu dibuka dengan akses DELETE + berbagi baca/tulis/hapus tanpa mengikuti reparse point; error 32/33 = `SedangDipakai`. Folder, tautan, dan reparse point: **mtime saja** (ukuran folder adalah agregat pohon dan menelusuri ulang terlalu mahal; placeholder cloud dihitung 0 B oleh pemindai). Perubahan isi di dalam folder tidak terdeteksi; file terkunci di dalam folder membuat rename/daur item itu gagal dan dilaporkan.
  - Karantina: `MoveFileExW` flag 0 (tanpa REPLACE_EXISTING, tanpa COPY_ALLOWED; path verbatim `\\?\` untuk path panjang). Folder waktu `yyyyMMdd-HHmmss` dari `now` dalam **UTC**, eksklusif per operasi: bila sudah ada dipakai `<waktu> (2)`, dst., sehingga kosongkan/urungkan satu entri tidak pernah menyentuh isi entri lain. Item di dalam `.lega-karantina` ditolak ("Sudah berada di karantina"). `quarantine_in(root)` membuat `.lega-karantina` di `root` (dipakai test supaya tidak menulis ke root drive). `OpKind::Karantina.root` = folder waktu di drive pertama; multi-drive memakai nama folder waktu yang sama di tiap drive.
  - `empty_quarantine(op_id, ctx, j)` (**menyimpang dari brief: tambah `ctx`** supaya `is_protected` bisa diuji): hanya path tercatat, masing-masing harus tepat `R\.lega-karantina\<folder waktu entri>\<path relatif asal>`; reparse point dihapus sebagai tautan dan tidak pernah ditelusuri; file read-only dibuka atributnya dulu. Ada yang gagal = `SebagianGagal`, status tidak berubah.
  - `undo`: karantina di-rename balik; Recycle dicocokkan dari path asli (induk dikanonikkan) dan waktu hapus `>= waktu begin - 2 s`, yang terakhir dipilih, lalu `restore_all` satu item. Path asal terisi: dipulihkan sebagai `nama (2)` (juga untuk Recycle, lewat nama baru di `TrashItem`), dilaporkan di `OpReport.renamed`. Status: `Diurungkan` bila tidak ada yang bisa diulang dan minimal satu pulih; `TidakBisaDiurungkan` bila tidak ada yang pulih; selain itu tetap (urungkan sebagian bisa diulang). Entri `TidakSelesai` boleh diurungkan/dikosongkan: semua item rencana dicoba dengan cek keberadaan, tanpa menebak progres.
  - `empty_recycle_bin`: `SHEmptyRecycleBinW(NOCONFIRMATION|NOPROGRESSUI|NOSOUND)`; error pada bin yang memang kosong dianggap sukses; entri Recycle yang masih bisa diurungkan dengan item di drive itu ditandai lewat `mark_recycle_emptied`.
- **Catatan serah terima Tugas 14 (command Tauri):**
  - Satu `Arc<Journal>`; jalankan operasi di thread latar. `quarantine` (bukan `quarantine_in`) untuk produksi; `now` = detik Unix saat ini.
  - `OpReport`: `op_id` (0 = tidak ada entri), `done`, `skipped` (`SkipReason` diserialisasi `{kode, pesan}`), `bytes` (yang dipindahkan, BUKAN dibebaskan), `renamed`, `journal_error` (wajib ditampilkan bila ada).
  - `OpError` punya `Display` Indonesia; `Jurnal` = operasi tidak dimulai sama sekali.
- **Catatan serah terima Tugas 18 (UI):**
  - Item `skipped` berkode `terlalu_besar` ditawari karantina (dan penjelasan menaikkan kapasitas atau "Kosongkan Recycle Bin dulu"); kode ini juga dipakai untuk drive tanpa Recycle Bin dan drive tak dikenal.
  - Toast setelah hapus memakai `OpReport.bytes` ("N GB dipindahkan ke Recycle Bin"); "N GB dibebaskan" hanya dari nilai kembali `empty_recycle_bin` (ruang kosong diukur ulang) atau `empty_quarantine` (byte file yang dihapus).
  - Dialog "Kosongkan Recycle Bin" wajib menyebut bahwa seluruh isi bin drive itu ikut terhapus (R-31a).
- **Verifikasi:**
  - RED: `tests/delete.rs` ditulis lebih dulu; `cargo test -p lega-core --test delete` gagal kompilasi (`unresolved import lega_core::ops`).
  - GREEN: 18 test `delete` lulus; seluruh `cargo test -p lega-core` lulus; clippy bersih.
  - `r28_r34_ac16_recycle_dan_pulihkan` (`#[ignore]`) dijalankan sekali manual dengan `--exact`: lulus (file sementara buatan test masuk Recycle Bin asli lalu pulih ke path aslinya, status `Diurungkan`).
  - `r31a_kosongkan_recycle_bin` **tidak dijalankan**: mengosongkan Recycle Bin asli pemilik. Dijaga `#[ignore]` dan variabel `LEGA_UJI_KOSONGKAN_RECYCLE_BIN=ya`, jadi `--ignored` saja tidak mengosongkan apa pun.
  - Junction: `r31_kosongkan_karantina_tidak_mengikuti_junction` memasang `mklink /J` di dalam folder yang dikarantina, menunjuk ke luar; setelah dikosongkan isi target junction utuh.
  - `begin` gagal dibuktikan dengan mengganti `riwayat.jsonl` menjadi folder: karantina dan hapus mengembalikan `OpError::Jurnal`, file utuh, folder karantina tidak dibuat.
  - Uji mutasi (masing-masing dikembalikan), tiap satu menggagalkan test: cek terlindungi dimatikan (2 test `r12_ac7_*`); `hapus_pohon` menelusuri reparse point (junction); gerbang per file bukan per batch (`..._per_batch_...`); cek terkunci dimatikan (`rf_file_terkunci_dilewati`); validasi path karantina dimatikan (`..._menolak_path_di_luar_karantina`, `r31_ac17_...`); error `begin` diabaikan (`r33_begin_gagal...`); mtime file diabaikan (`rf_berubah...`); normalisasi dimatikan (`rf_seleksi...`); folder waktu dipakai bersama (`..._folder_waktu_bentrok...`); urungkan menimpa path asal (`r34_..._akhiran`); status `Diurungkan` tidak ditulis (2 test); penanda bin menandai semua drive (`r31a_tandai...`); status karantina kosong tidak ditulis (`r31_ac17_...`).
  - Pemeriksaan UI (R-U8) tidak berlaku: tidak ada UI.
- **Batasan diketahui:**
  - `trash::os_limited::restore_all` memakai `FOF_NO_UI` (termasuk NOCONFIRMATION). Lega memilih nama tujuan yang belum ada dan `trash` mengecek lagi sebelum memulihkan, tetapi file yang dibuat proses lain di antara cek dan pemulihan bisa tertimpa (jendela balapan sangat sempit).
  - Recycle Bin: dua operasi berbeda yang menghapus path yang sama (file dibuat ulang lalu dihapus lagi) bisa membuat urungkan operasi lama memulihkan salinan yang lebih baru; yang dicocokkan hanya yang dihapus setelah operasi itu dimulai.
  - `quarantine` produksi membuat `.lega-karantina` di root drive; belum diuji otomatis di root drive asli (test memakai `quarantine_in`).

## 2026-12-14 — Drive dan Recycle Bin: putaran perbaikan 2 (Tugas 7)
- **Apa:**
  - `SHQueryRecycleBinW` gagal tidak lagi jadi `(0, 0)` ("bin kosong"). Helper murni `bin_usage` mengembalikan `(size, items, query_failed)`; `RecycleInfo.query_failed` (Serialize) baru, `recycle_batch_ok` menolak bila true. Dipilih flag, bukan sentinel `u64::MAX`, supaya UI tidak menampilkan angka palsu: Tugas 15/18 menampilkan "Tidak tersedia" bila `query_failed` (R-U5).
  - `recycle_batch_ok` dengan `max_bytes: None` kini menolak (gagal tertutup). Konflik dengan brief: kasus `max_bytes None -> true` diubah jadi `false`.
  - `recycle_capacity_ok` ditandai `#[deprecated]` (pakai `recycle_batch_ok` per drive); test memakai `#![allow(deprecated)]`.
- **ID spec:** R-28a, AC-17a.
- **Verifikasi:** 11 test `drives` lulus, `cargo test -p lega-core` dan clippy bersih. Mutasi (dikembalikan), tiap satu menggagalkan test: `bin_usage` error jadi `query_failed=false`; flag `query_failed` diabaikan; `None` jadi true.

## 2026-12-14 — Drive dan Recycle Bin: putaran perbaikan 1 (Tugas 7)
- **Apa:**
  - `recycle_batch_ok(total, info)`: tolak bila tidak didukung, nuke, atau `total + info.size > max_bytes` (saturating). `recycle_capacity_ok(f, info)` kini alias-nya.
  - Registry digabung lewat helper murni `combine_recycle_registry` dengan `RegVal::{Missing, Value, Error}`; dibaca juga `Policies\Explorer` (`NoRecycleFiles` => nuke; `RecycleBinSize` persen => batas = yang lebih kecil) di HKCU dan HKLM.
  - Gagal tertutup: hanya `ERROR_FILE_NOT_FOUND` berarti default; error lain atau GUID volume gagal (drive subst) => `nuke_on_delete = true` / `max_bytes = Some(0)`.
  - `bitbucket_key_from_volume_name` (murni, divalidasi) menggantikan parsing GUID inline. Doc comment lama yang menyebut penggusuran "aman" diganti.
- **Kenapa:** Windows menghapus permanen item tertua saat bin melewati kapasitas, termasuk item batch sendiri atau item lama yang masih bisa diurungkan (R-34). Itu melanggar AC-17a. Keputusan putaran 1 yang mengizinkan `file_size + info.size > max` dicabut. Satu test brief berubah karena bentrok: `recycle_capacity_ok(60, size 80, max 100)` kini `false` (dulu `true`); semua kasus brief lain tetap.
- **ID spec:** R-28a, AC-17a (R-1 tetap seperti putaran 1).
- **Asumsi yang harus dicatat:** default 5% saat registry kosong hanya aman bila default Windows sebenarnya >= 5%. Itu asumsi, belum dibuktikan.
- **Checklist Tugas 8:**
  - panggil `recycle_batch_ok` SEKALI per drive dengan total batch;
  - tambah test `r28a_`/`ac17a_` untuk tolak + tawarkan karantina atau "Kosongkan Recycle Bin dulu";
  - jangan pernah memanggil gerbang per file (`recycle_capacity_ok`) dalam loop.
- **Verifikasi:** 10 test `drives` lulus, `cargo test -p lega-core` dan clippy bersih. Mutasi (dikembalikan), masing-masing menggagalkan test: `batch` tanpa `info.size`; `MaxCapacity` error jadi default; error policy diabaikan; persen policy diabaikan; `NukeOnDelete` error jadi false; GUID gagal tidak menolak; validasi hex GUID dibuang.

## 2026-12-14 — Drive dan info Recycle Bin (Tugas 7)
- **Apa:** `crates/lega-core/src/drives.rs`: `DriveInfo`, `DriveKind`, `RecycleInfo`, `list_drives()`, `recycle_capacity_ok()`, plus helper murni `recycle_supported`, `drive_kind_from_type`, `recycle_max_bytes`. Fitur `windows` ditambah: `Win32_System_Registry`, `Win32_UI_Shell`. Test di `tests/drives.rs` (5 test).
- **Kenapa:** pemilih drive (R-1) dan penjaga Tugas 8: hapus yang akan menjadi permanen oleh Windows harus ditolak lalu ditawarkan karantina (R-28a, AC-17a). Nilai tak diketahui selalu memilih jawaban yang menolak.
- **ID spec:** R-1, R-28a, AC-17a keluar dari `PENDING`.
  - R-1 hanya sisi backend; pemilih drive di UI dan polling 3 detik diverifikasi di Tugas 15.
  - R-28a: yang diuji di sini adalah pengecekan kapasitas. Penegakannya di jalur hapus (menolak dan menawarkan karantina) dibangun dan diuji di Tugas 8; AC-17a utuh baru terbukti di sana.
- **Keputusan (menyimpang dari brief, atas arahan pengendali):**
  - `supported` = `GetDriveTypeW == DRIVE_FIXED`, bukan filesystem. Flash USB (`DRIVE_REMOVABLE`) tidak punya Recycle Bin apa pun filesystem-nya; harddisk eksternal USB melapor FIXED dan punya. Jaringan, CD-ROM, RAM disk, tak dikenal: tidak didukung.
  - Kapasitas dari `HKCU\...\BitBucket\Volume\{GUID}` (`MaxCapacity` MB, `NukeOnDelete`), GUID dari `GetVolumeNameForVolumeMountPointW`. Bila key/nilai hilang: taksiran konservatif 5% total volume (default Windows), bukan `None` (yang berarti tanpa batas). `None` hanya untuk test murni.
  - `recycle_capacity_ok` menolak: tidak didukung, `nuke_on_delete`, `file_size > max_bytes`. Kasus `file_size + info.size > max_bytes` DIIZINKAN: file baru tetap masuk bin dan bisa diurungkan; Windows sendiri menggusur item lama (perilaku standar Recycle Bin). UI Tugas 8 sebaiknya memberi catatan.
  - Kegagalan `SHQueryRecycleBinW` memberi `size=0, items=0`. Kegagalan `GetVolumeInformationW`: drive tetap ada, `label=""`, `fs="Tidak tersedia"`. Drive dilewati hanya bila `GetDiskFreeSpaceExW` gagal (card reader kosong). Drive tanpa label: `label=""`, UI yang menamainya ("Disk lokal (C:)").
  - Recycle Bin pengguna hanya dikueri, tidak disentuh.
- **Verifikasi:**
  - RED: `tests/drives.rs` ditulis lebih dulu; `cargo test` gagal kompilasi (modul `drives` tidak ada). Lalu uji mutasi (dikembalikan): removable dianggap didukung (gagal `r1_r28a_recycle_hanya_untuk_drive_fixed`); default registry kosong jadi tanpa batas (gagal `r28a_ac17a_batas_default...`); cek `nuke_on_delete` dibuang, `<=` jadi `<`, dan `file_size + info.size <= max` (ketiganya gagal `r28a_ac17a_kapasitas_recycle_bin`).
  - GREEN: 5 test `drives` lulus, termasuk `r1_daftar_drive_berisi_drive_sistem` pada mesin nyata (C: NTFS, D: NTFS, G: FAT32 terbaca, batas 5% terhitung).
  - Pemeriksaan UI (R-U8) tidak berlaku: tidak ada UI.

## 2026-12-14 — Jurnal riwayat: putaran perbaikan 1 (Tugas 6)
- **Apa:** `Journal::open` kini mengambil kunci eksklusif OS (`File::try_lock`) pada `<dir>/riwayat.lock` dan menahannya selama `Journal` hidup. `open` kedua pada folder yang sama gagal dengan `io::ErrorKind::WouldBlock` (dipilih ketimbang enum error baru; shell memetakannya ke "Lega sudah terbuka di jendela lain"). Drop melepas kunci. Doc comment: single-instance, pemanggil berbagi satu `Arc<Journal>`. Tugas 14 menambah plugin single-instance Tauri.
- **Kenapa:** dua instance pada folder yang sama memakai id yang sama, sehingga operasi bergabung diam-diam, `finish`/`set_status` hilang, dan operasi yang sedang berjalan salah dilaporkan `TidakSelesai`.
- **ID spec:** R-33.
- **Test baru:** `r33_open_kedua_ditolak_dan_lepas_setelah_drop`, `r33_path_bukan_utf8_ditolak_invalid_data` (Windows, surrogate tak berpasangan lewat `from_wide`). Dua test lama disesuaikan (drop sebelum open ulang).
- **Mutasi:** `try_lock` diganti selalu sukses: `r33_open_kedua_...` gagal. Dikembalikan.
- **Batasan diketahui (untuk Tugas 8 dan 9):**
  - Setelah crash keras, entri `TidakSelesai` tidak punya progres per item (item hanya rencana dari `begin`); jangan menganggap item mana pun sudah selesai atau belum.
  - Error dari `begin` berarti operasi **tidak boleh dimulai**.
  - Kegagalan `finish` setelah file terlanjur dipindah/dihapus harus ditangani pemanggil (laporkan ke pengguna, entri tetap `Berjalan`/`TidakSelesai` di jurnal).

## 2026-12-14 — Jurnal riwayat (Tugas 6)
- **Apa:** `crates/lega-core/src/journal.rs`: `Journal` (`open`, `begin`, `finish`, `set_status`, `get`, `list`), `OpKind`, `OpStatus`, `OpItem`, `OpEntry`; diekspor dari `lib.rs`. `serde_json` kini dependency biasa. Test di `tests/journal.rs` (9 test).
- **Kenapa:** Tugas 8 (hapus/karantina) dan 9 (pindah) wajib menulis jurnal sebelum operasi (R-33); Urungkan (R-34) membacanya lewat `get`.
- **ID spec:** R-33 dan AC-18 keluar dari `PENDING`. R-34 tetap `PENDING` (alasan: Tugas 8 dan 9).
- **Keputusan:**
  - `<dir>/riwayat.jsonl`, `open` membuat `dir`. Hanya-tambah; tiap baris adalah satu `OpEntry` utuh, baris terakhir per id menang. Enum diserialisasi dengan tag (`jenis`, `status`); nama field Indonesia.
  - Durabilitas: tiap tulis membuka mode append, menulis satu baris berakhiran `\n`, lalu `sync_data()` sebelum kembali. `begin` baru mengembalikan id setelah baris tersimpan.
  - Id = max id + 1 dibaca saat `open`; `Mutex` di dalam `Journal` menserialkan `begin`/`finish`/`set_status` (juga read-modify-append). `Journal: Send + Sync` (dibuktikan test).
  - Terputus: **tidak menulis apa pun saat `open`**. `list`/`get` melaporkan `TidakSelesai` untuk entri yang `Berjalan` saat `open` (himpunan id `stale`). Entri `begin` sesi ini tetap `Berjalan`; bila entri lama kemudian di-`finish`, status barunya menang.
  - Baris rusak/terpotong dilewati. Bila file berakhir tanpa `\n`, tulisan berikutnya diawali `\n` supaya tidak menempel pada baris terpotong.
  - `finish` mengganti `items` dan menghitung ulang `size` = jumlah item yang `ok`; `set_status` hanya mengubah status. Keduanya error `NotFound` bila id tidak ada. `time` = detik Unix saat `begin`.
- **Verifikasi:**
  - RED: test ditulis bersama implementasi (bukan sebelumnya), jadi dibuktikan lewat uji mutasi (dikembalikan sesudahnya), tiap satu gagal: pemetaan `TidakSelesai` dimatikan (`r33_ac18_terputus...`, `r33_entri_sesi_ini...`); awalan `\n` untuk baris terpotong dihapus (`r33_baris_rusak...`); urutan `list` tidak dibalik (`journal_urutan...`); `begin` tidak menulis (9 test gagal); id selalu 1 (5 test gagal).
  - GREEN: 9 test `journal` lulus; seluruh `cargo test -p lega-core` lulus; clippy bersih.

## 2026-12-14 — Kueri pohon: anak, Lainnya, File Besar (Tugas 4)
- **Apa:** `tree.rs`: `Tree::view_children(id, SortKey, desc) -> Vec<ChildView>`, `top_files(trees, n, min_size, kind, protect) -> Vec<BigFile>`, `Tree::apply_removed(&[NodeId])`, `Tree::is_removed`. Diekspor dari `lib.rs`. Test di `tests/tree.rs` (6 test).
- **Kenapa:** data untuk treemap, tabel Peta Disk, dan File Besar; semuanya dihitung di `lega-core`, UI hanya menampilkan potongan.
- **ID spec:** R-7, R-9, R-10, R-11, AC-4, AC-5, AC-6 keluar dari `PENDING`. AC-4 diliput sisi datanya (nama test `r7_ac4_...`); **separuh UI-nya (drill-down dan Backspace, R-8) diverifikasi di Tugas 16**; R-8 tetap di `PENDING`. AC-5 sudah dipenuhi pemindai (kategori dominan menurut byte dihitung di `scan.rs`); test `r9_ac5_...` membuktikannya lewat pohon hasil pindai tempdir, termasuk subfolder bertingkat.
- **Keputusan:**
  - "Lainnya": hanya anak dengan ukuran/total < 0,5% (aritmetika bilangan bulat, tepat 0,5% tidak digabung); selalu terakhir apa pun urutannya; `share` = ukuran gabungan / total; muncul hanya bila ada yang digabung; total 0 berarti share 0 dan tidak ada penggabungan. `mtime` Lainnya = waktu terbaru yang diketahui.
  - Urutan: seri selalu menurut nama (tanpa beda huruf besar/kecil), baik menaik maupun menurun; waktu tidak diketahui (`i64::MIN`) paling awal saat menaik.
  - `removed` disimpan di `Tree` (`Vec<bool>`), bukan di `Node`, supaya `Node` dan pemindai tidak berubah. `apply_removed` menandai seluruh isi folder dan hanya mengurangi `size`/`files` leluhur sekali (id ganda dan anak dari folder yang ikut dihapus diabaikan). Kategori folder tidak dihitung ulang.
  - `top_files`: min-heap berukuran n; seri ukuran diurut menurut path (juga di batas n); `protected` hanya untuk n hasil. Path hanya disusun untuk file yang bisa masuk heap. `BigFile.tree_idx` ditambahkan (di luar signature plan) supaya hasil banyak pohon tahu asalnya.
- **Verifikasi:**
  - RED: sebelum implementasi, `cargo test -p lega-core --test tree` gagal kompilasi (14 error: `view_children`, `top_files`, `SortKey`, `apply_removed` belum ada).
  - GREEN: 6 test `tree` lulus; seluruh `cargo test -p lega-core` lulus; clippy bersih.
  - Uji mutasi (dikembalikan sesudahnya), tiap satu gagal: ambang 0,5% jadi 5% atau 0,4% (`r7_ac4`), "Lainnya" dimatikan (`r7_ac4`), filter `removed` di `top_files` dilepas dan pengurangan ukuran leluhur dimatikan (`apply_removed...`), tiebreak path dibalik (`r11_top_files_banyak_pohon...`), pemindai memilih kategori tetap (`r9_ac5`). Satu test awal (`r7_ac4`) ternyata lolos pada ambang 5%; diperbaiki dengan kasus 2% sebelum mutasi diulang.

## 2026-12-14 — Area terlindungi: putaran perbaikan 1 (Tugas 5)
- **Apa:** perbaikan hasil tinjauan `protect.rs`, lima butir. ID spec: R-12, AC-7.
  1. Konteks dinormalkan sekali di `ProtectCtx::new(system_drive, system_root, profil, users_dir)`; field privat. Konteks tidak terurai (drive sistem bukan root drive, `SystemRoot` tidak di drive itu) membuat `is_protected` menolak semua path. `from_env` memakai `C:\`, `C:\Windows`, `C:\Users` untuk nilai yang tidak terurai. Struct literal tidak dipakai lagi; konsumen memakai `new` atau `from_env`.
  2. Cek nama pendek 8.3 juga untuk `System Volume Information` dan `$Recycle.Bin` di setiap drive (`SYSTEM~1`, `$RECYC~1.BIN`).
  3. UNC: share `<huruf>$` dan `ADMIN$` terlindungi seluruhnya di server mana pun. Hanya `\\?\UNC\` yang awalan verbatim-UNC; `\\unc\share\...` kini server `unc`. Share UNC lain tetap hanya kena aturan setiap-drive dan root share.
  4. `<SystemDrive>\Users` selalu ikut dilindungi, juga bila `USERPROFILE` dipindah ke drive lain.
  5. Profil aktif dihormati hanya bila turunan ketat dari folder Users; `USERPROFILE` = `X:\Users` atau root drive tidak membuka profil lain. Folder Users berupa root drive diabaikan (tidak melindungi seluruh drive).
- **Verifikasi:** `cargo test -p lega-core` lulus (protect 14, scan 11, category 3, spec_trace 4); clippy bersih. Uji mutasi, tiap satu gagal pada test barunya lalu dikembalikan: konteks rusak membuka (`konteks_rusak_menolak_semua`), 8.3 setiap drive dimatikan (`nama_pendek_di_setiap_drive`), `share_admin` dimatikan dan awalan `\\unc\` dikembalikan (`share_admin_unc_terlindungi`), `<SystemDrive>\Users` dilepas (`profil_dipindah_drive...`), cek turunan ketat dihapus (`profil_bukan_anak_users...`).

## 2026-12-14 — Area terlindungi (Tugas 5)
- **Apa:** `crates/lega-core/src/protect.rs`: `ProtectCtx` (`from_env`) dan `is_protected(path, ctx)`, diekspor dari `lib.rs`. Test di `tests/protect.rs` (9 test, semua bernama `r12_ac7_*`).
- **Kenapa:** penjaga backend R-12. Tugas hapus, pindah, dan File Besar memanggilnya dan menolak apa pun yang ditandai.
- **ID spec:** R-12 dan AC-7 dikeluarkan dari `PENDING` karena nama test memuat `ac7`. Catatan: sisi AC-7 "command hapus dan pindah menolak" baru terbukti saat Tugas 8 dan 9; di sana test command wajib memanggil `is_protected` dan memakai nama yang memuat `ac7` juga.
- **Keputusan:**
  - Perbandingan per komponen, huruf kecil Unicode, `/` jadi `\`, separator ganda dan akhir diabaikan, awalan `\\?\` diterima, `\\?\UNC\` dan `\\server\share` dibaca sebagai root UNC. Normalisasi leksikal saja, tanpa `canonicalize` (tidak menyentuh disk). `..` dihitung terhadap komponen sebelumnya dan tidak bisa naik di atas root.
  - Path yang tidak bisa diurai (kosong, relatif, `D:foo`, `\\.\`, `\\?\Volume{..}`, UNC tanpa share) dianggap **terlindungi** (gagal aman).
  - Tambahan di atas daftar minimum: titik/spasi di ujung nama dan stream `::$DATA` dibuang sebelum dicocokkan (cara Win32 membaca nama); nama pendek 8.3 di root drive sistem (`PROGRA~1`, `WINDOW~1`) dan di bawah `Users` (`LAIN~1`) ditolak karena tidak bisa diterjemahkan tanpa membaca disk (bisa menolak berlebihan, tidak pernah meloloskan); folder `Users` sendiri, `$WINDOWS.~WS`, `$WinREAgent`, `Documents and Settings`, `Config.Msi`.
  - Profil pengguna aktif (`X:\Users\Saya`) terlindungi utuh, isinya tidak. Anak root drive tidak terlindungi kecuali terdaftar; `.lega-karantina` sengaja tidak terlindungi.
  - `from_env` tanpa `USERPROFILE`: profil kosong, sehingga semua profil terlindungi.
- **Verifikasi:**
  - RED: dengan `is_protected` diganti `return false`, 8 dari 9 test gagal (hanya test `anak_root_drive` lulus, karena memang mengharapkan false).
  - GREEN: 9 test `protect` lulus; `cargo test -p lega-core` lulus semua (category 3, protect 9, scan 11, spec_trace 4). `cargo clippy` bersih untuk protect.
  - Uji mutasi (dikembalikan sesudahnya): `..` tidak dihitung, test titik-titik gagal; profil aktif tidak dilindungi utuh, 5 test gagal; aturan profil lain/Users dimatikan, 5 test gagal.

## 2026-12-14 — Pemindai paralel + pohon hasil (Tugas 3)
- **Apa:** `crates/lega-core/src/tree.rs` (arena `Tree`/`Node`/`NodeId`, `Unreadable`, `children` sebagai irisan bersebelahan, `path_of`, `Tree::from_nodes`) dan `src/scan.rs` (`scan`, `ScanProgress`, `ScanError::{Cancelled, RootUnreadable}`). Test di `tests/scan.rs`, pembangun fixture sintetis di `tests/common/mod.rs`. Dependensi baru: `rayon`, `windows` 0.62 (fitur `Win32_Foundation`, `Win32_Storage_FileSystem`, hanya Windows; versi sama dengan yang sudah ditarik Tauri), `tempfile` (dev).
- **Kenapa:** semua fitur berikutnya (Peta Disk, File Besar, duplikat, cari) membaca pohon ini.
- **ID spec:** R-2, R-3, R-4, R-5, AC-1, AC-2, AC-3 dikeluarkan dari `PENDING`. R-6 tetap `PENDING` (status aplikasi di `AppState`, Tugas 14). Sisi UI R-4/R-5 (ringkasan di kepala Peta Disk, tombol Batalkan/Esc, bilah progres) dibangun di tugas UI.
- **Keputusan:**
  - Penelusuran memakai `std::fs::read_dir` per folder di pool `rayon`, bukan `jwalk`: metadata `jwalk` diambil lewat `symlink_metadata`, yang di Windows membuka handle per file, sedangkan `DirEntry::metadata` di std memakai data `FindNextFileW` tanpa membuka file (P-1). Path dibaca dalam bentuk verbatim `\\?\`; `root_path`, `Unreadable.path`, dan `ScanProgress.current` disimpan dalam bentuk biasa.
  - Hanya reparse point *name surrogate* (symlink, junction, mount point, tag dengan bit `0x20000000`) yang menjadi node `link = true`, ukuran 0, dan tidak ditelusuri. Deteksinya lewat `DirEntry::file_type().is_symlink()` std, yang membaca tag dari data FindNextFileW tanpa membuka handle. Reparse point lain (placeholder cloud OneDrive, dedup, WCI, AppExecLink) dipindai biasa: file dihitung ukuran logisnya, folder ditelusuri. Alasannya: R-2 melarang *mengikuti* tautan, sedangkan file cloud atau dedup bukan tautan ke tempat lain, dan menghitungnya 0 B akan salah melaporkan pemakaian disk (keputusan koordinator).
  - **Deviasi yang perlu persetujuan pemilik (usul catatan SPEC §13):** dedup hardlink (R-3) hanya untuk file ≥ 1 MiB; hardlink yang lebih kecil dihitung per tautan. Alasannya: membaca file ID butuh membuka handle per file. Tautan kedua dan seterusnya mendapat `size = 0`.
  - **Deviasi kedua yang perlu persetujuan pemilik (usul catatan SPEC §13, bersama ambang hardlink):** placeholder cloud yang hanya ada online (atribut `RECALL_ON_DATA_ACCESS` 0x400000, `RECALL_ON_OPEN` 0x40000, atau `OFFLINE` 0x1000) dihitung 0 B karena tidak memakai ruang lokal. File ini tetap masuk hitungan `files` dan bukan tautan, dan foldernya tetap ditelusuri (listing tidak mengunduh isi). File OneDrive yang sudah terunduh tidak punya bit itu, jadi tetap dihitung ukuran logisnya. Logikanya ada di fungsi murni `scan::ukuran_lokal(attrs, len)`, memakai atribut dari listing tanpa membuka handle (keputusan koordinator, bagian dari R-3).
  - Alasan "Tidak bisa dibaca" selalu berbahasa Indonesia (`scan::alasan_tak_terbaca`): teks galat OS tidak pernah dipakai, kode yang tidak dikenal menjadi "Tidak bisa dibaca (kode N)", atau "Tidak bisa dibaca" bila tanpa kode.
  - Waktu (`mtime`, `created`) dalam detik Unix; `i64::MIN` (`WAKTU_TIDAK_DIKETAHUI`) berarti tidak diketahui dan harus tampil "Tidak tersedia".
  - Folder tak terbaca: node tetap ada dengan `unreadable = true` (ukuran = bagian yang terbaca), dan masuk `tree.unreadable` dengan alasan "Akses ditolak", "Sedang dipakai", atau teks galat OS.
  - Kategori folder = kategori dengan byte terbanyak (`[u64; 6]` per folder saat agregasi); seri dimenangkan urutan enum, folder kosong = Lainnya.
  - Progres dipanggil dari thread pemanggil: sekali di awal, paling sering tiap 100 ms, dan sekali di akhir. Pembatalan dicek per folder dan tiap 1.024 entri dalam folder besar.
- **Verifikasi:**
  - RED: dengan `scan` stub (selalu `Err(Cancelled)`), `cargo test -p lega-core --test scan` gagal 6 dari 7 test.
  - GREEN: 11 test `scan` lulus; `cargo test -p lega-core` lulus semua (category 3, scan 11, spec_trace 4). Test icacls benar-benar memblokir `read_dir` di mesin ini (tidak masuk cabang "LEWATI").
  - `r2_reparse_bukan_tautan_tetap_dihitung` memasang reparse point pihak ketiga (tag `0x00000123`, bukan name surrogate) lewat `FSCTL_SET_REPARSE_POINT`, tanpa hak Administrator. Dengan cek lama (`FILE_ATTRIBUTE_REPARSE_POINT`) test ini gagal ("reparse point bukan name surrogate tidak boleh dianggap tautan"); setelah beralih ke `is_symlink()`, test lulus. Cek `is_symlink()` dimatikan membuat `r2_ac1_junction_tidak_diikuti` gagal.
  - Uji mutasi (masing-masing dikembalikan sesudahnya): tanpa dedup hardlink → `r3_ac1_hardlink_dihitung_sekali` gagal; tanpa membaca file ID → test yang sama gagal; cek reparse point dimatikan → `r2_ac1_junction_tidak_diikuti` gagal; tanda `unreadable` dihapus → `r4_ac2_folder_tak_terbaca_dicatat` gagal; pembatalan diabaikan → `r5_ac3_batal` gagal.
  - Putaran perbaikan 1:
    - `r5_ac3_batal_sebelum_mulai_penelusur_berhenti` menyalakan flag batal sebelum `scan` dan memastikan hasilnya `Err(Cancelled)` dengan progres akhir `files == 0`.
      - Uji mutasi: cek batal per folder di `telusuri` dihapus → test gagal (left: 20, right: 0). Test `r5_ac3_batal` yang lama tetap lulus dengan mutasi itu, karena itu test baru ini ditambahkan. Kode dikembalikan, lalu lulus.
    - `r4_alasan_berbahasa_indonesia` dan `r3_placeholder_cloud_dihitung_nol` RED dengan stub:
      - kode 1117 membocorkan teks Inggris "The request could not be performed because of an I/O device error. (os error 1117)";
      - `ukuran_lokal` mengembalikan 5000, bukan 0.
      - Setelah implementasi, keduanya GREEN.
  - Ukur kasar (build release, tidak di-commit): memindai `C:\Windows` (325.646 node) selesai 16,7 detik, 146 panggilan progres (sekitar tiap 114 ms).
  - Tidak ada UI.

## 2026-12-14 — Kategori file (Tugas 2)
- **Apa:** `crates/lega-core/src/category.rs` dengan `Category` (serde huruf kecil), `FileKind`, `category_of`, `file_kind_of`; satu tabel ekstensi huruf kecil, ekstensi ganda `tar.gz/xz/bz2/zst` dicek lebih dulu. Ditambah dependensi `serde` (derive) dan `serde_json` (dev).
- **Kenapa:** warna petak peta disk dan filter File Besar/pratinjau butuh pemetaan ekstensi yang satu tempat (R-9).
- **ID spec:** R-9 (dikeluarkan dari `PENDING`). AC-5 (kategori dominan menurut byte) tetap `PENDING` sampai Tugas 4.
- **Keputusan:** `.iso/.vhd/.vhdx/.img/.vmdk` = kategori Arsip, jenis ImageDisk; `.msi/.exe/.msix/.appx` = App, Installer; `.dll/.sys/.tmp/.cache` = App; file teks biasa (`txt/md/log/csv`) = Doc, jenis Teks; kode dan file `lock` = Kode; nama berawalan titik (`.gitignore`) atau berakhiran titik = Lainnya.
- **Verifikasi:**
  - RED: `cargo test -p lega-core --test category` gagal dengan "unresolved imports" sebelum kode ada.
  - Uji mutasi: menghapus `dll` dari tabel membuat `r9_kategori_ekstensi` gagal (left: Lainnya, right: App); dikembalikan, lulus.
  - Setelah R-9 dikeluarkan dari `PENDING`, `cargo test -p lega-core` lulus (3 test category + 4 spec_trace). Tidak ada UI.

## 2026-12-14 — Kerangka proyek Tauri + lega-core
- **Apa:** workspace Cargo (`crates/lega-core`, `src-tauri`), aplikasi Tauri 2 + React 19 + Vite + Tailwind v4, `src/styles/tokens.css` (token terang dan gelap, R-U1) yang dipetakan ke tema Tailwind, font IBM Plex Sans/Mono, `README.md`, `.gitignore`, dan `crates/lega-core/tests/spec_trace.rs`.
- **Kenapa:** dasar untuk tugas berikutnya; `spec_trace` menegakkan alur spec-driven (CLAUDE.md butir 3).
- **ID spec:** R-U1 (token warna; bukti test menyusul), semua ID lain masih di `PENDING` dengan alasan "belum dibangun".
- **Catatan:** profil dev memakai `debug = "line-tables-only"` dan `opt-level = 1` untuk dependensi (disk tipis). Token `--side` terang belum ditentukan spec, dipakai `#FFFFFF`; `--accent-ink` terang (`#1D4ED8`), `--warn` terang (`#B45309`) dan `--warn` gelap (`#F2B24C`) berasal dari SPEC/Figma; hanya `--accent-ink` gelap (`#93C5FD`) pilihan sendiri agar terbaca di tema gelap.
- **Verifikasi:**
  - RED: `spec_trace` dengan `PENDING` kosong gagal dan mendaftar 72 ID tanpa test; setelah semua ID masuk `PENDING`, 4 test lulus.
  - Uji mutasi: file test sementara berisi `fn r12_contoh` membuat `spec_trace_pending_tidak_basi` gagal dengan "R-12 sudah punya test", sedangkan R-1 tidak ikut tertandai (batas kata benar). File sementara dihapus.
  - `cargo test -p lega-core`, `cargo build -p lega`, dan `npm run build` berhasil. Jendela tidak dijalankan (`tauri dev` tidak diuji secara visual).
  - UI: layar hanya judul "Lega" di atas token latar; belum ada komponen, jadi pemeriksaan R-U8 penuh (ui-ux-pro-max, unslop, NN/g, Laws of UX) dilakukan pada tugas UI pertama.


## 2026-12-14 — Spec v0.1 disetujui
- **Apa:** menulis `SPEC.md` (R-1 sampai R-38, R-U1 sampai R-U8, AC-1 sampai AC-22), `CLAUDE.md` (alur kerja, do & don't), dan desain Figma draf 1 sampai 3.
- **Kenapa:** pemilik ingin satu aplikasi yang menggabungkan peta disk, duplikat, dan perapian berbasis kata kunci, dengan penghapusan yang selalu aman.
- **Keputusan:**
  - pemindaian paralel tanpa Administrator; Mode Cepat NTFS ditunda ke v0.3;
  - Rapikan masuk MVP;
  - ada Undo, tanpa Redo dan tanpa backup;
  - "Kosongkan Recycle Bin" boleh, dengan konfirmasi;
  - file yang melebihi kapasitas Recycle Bin dimasukkan ke karantina.
- **Verifikasi:** spec dibaca builder independen; tiga temuan diselesaikan di spec, satu dijawab pemilik (R-28a, R-31a). Desain melewati pemeriksaan ui-ux-pro-max, unslop, NN/g, dan Laws of UX:
  - status sistem: progres pindai dan hash;
  - pencegahan kesalahan: area terlindungi dan satu salinan selalu disimpan;
  - kendali pengguna: Urungkan dan Esc;
  - Hick: menu 5 item;
  - peak-end: toast setelah aksi.
