# DEV-LOG — Lega

Entri terbaru di atas.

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
