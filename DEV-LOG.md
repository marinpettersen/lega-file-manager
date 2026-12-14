# DEV-LOG — Lega

Entri terbaru di atas.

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
