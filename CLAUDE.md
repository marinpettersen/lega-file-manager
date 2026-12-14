# CLAUDE.md — panduan kerja untuk Claude di repo `lega`

## Konteks
**Lega** adalah aplikasi desktop Windows (Rust + Tauri 2 + React) untuk melihat ke mana ruang disk habis, lalu membebaskan dan merapikannya dengan aman. Pengguna dan pemiliknya satu orang, dan laptopnya kekurangan ruang disk.
Sumber kebenaran: **`SPEC.md`** (aturan R-x, kriteria penerimaan AC-x). Desain acuan: Figma "Lega", section "Lega · MVP (draf 3)": https://www.figma.com/design/8CzBVrVE10Tv4OXkDb1Oyg/Lega
Bahasa UI, dokumentasi, dan pesan commit: **Bahasa Indonesia**.

## Alur kerja wajib: spec-driven
1. **Baca `SPEC.md` dulu.** Baca juga beberapa entri teratas `DEV-LOG.md` untuk tahu kondisi terbaru.
2. Perubahan perilaku: **ubah SPEC.md dulu** (sebut ID yang terdampak), **tunjukkan ke pemilik dan tunggu persetujuan**, baru tulis kode, lalu test, lalu `DEV-LOG.md`.
3. Setiap R-x dan AC-x punya test yang menyebut ID-nya di nama test. `spec_trace` menegakkan aturan ini. ID yang belum dibangun atau tidak bisa diuji otomatis masuk daftar `PENDING` beserta alasannya.
4. Test harus terbukti gagal saat perilakunya salah, entah dijalankan sebelum kodenya ada atau lewat uji mutasi. Catat cara pembuktiannya di DEV-LOG.
5. Tutup setiap unit kerja dengan entri `DEV-LOG.md` (entri terbaru di atas): apa, kenapa, ID spec, dan hasil verifikasi.
6. Kalau desain dan spec berbeda, spec yang menang, dan bedanya dicatat di SPEC §13.

## Stack & struktur
```
crates/lega-core/   logika murni (pindai, pohon, duplikat, cari, arsip, pindah, hapus, riwayat, pratinjau). TANPA Tauri.
src-tauri/          shell Tauri: command & event tipis yang memanggil lega-core
src/                frontend React + TypeScript + Vite + Tailwind v4, ikon Lucide, treemap d3-hierarchy
```
Perintah: `npm install` · `npm run tauri dev` · `cargo test -p lega-core` · `npm test`.

## Aturan keselamatan data (tidak bisa ditawar)
- **Hapus hanya ke Recycle Bin**, selalu lewat dialog konfirmasi (R-28). Drive tanpa Recycle Bin atau file yang melebihi kapasitasnya: tolak, lalu tawarkan karantina (R-28a, R-32).
- **Penghapusan permanen hanya ada di dua tempat**: "Kosongkan Recycle Bin" dan "Kosongkan karantina", masing-masing dengan dialog konfirmasi sendiri (R-31, R-31a).
- **Area terlindungi** (R-12) ditolak **di backend** (`lega-core`), bukan hanya disembunyikan di UI. Daftarnya adalah batas minimum: menambah boleh, mengurangi harus lewat perubahan spec.
- **Pindah antar drive**: salin, verifikasi hash, baru hapus sumbernya. Kalau verifikasi gagal, sumber jangan disentuh (R-24). Tidak ada yang boleh ditimpa, bentrok nama diberi akhiran " (2)" (R-25).
- **Riwayat ditulis sebelum operasi dimulai** (R-33). Setiap pindah, hapus, dan karantina harus bisa diurungkan sampai Recycle Bin atau karantina dikosongkan.
- Satu salinan per grup duplikat **selalu** disimpan, dan ini juga ditegakkan di backend (R-17).
- Pratinjau hanya membaca, dibatasi ukuran dan waktunya (R-36).

## Do
- Simpan logika di `lega-core` sebagai fungsi yang bisa diuji dengan folder sementara (`tempfile`) dan fixture **sintetis**.
- Jalankan tugas panjang di thread latar, kirim progres lewat event (maksimal setiap 100 ms), dan sediakan pembatalan.
- Kirim ke frontend hanya potongan data yang sedang dilihat, jangan seluruh pohon. Virtualisasi daftar panjang (R-U7).
- Tampilkan data yang tidak diketahui sebagai "Tidak tersedia", jangan 0 (R-U5).
- Pakai token warna dan skala tipografi dari SPEC R-U1 sampai R-U3. Angka dalam format Indonesia (`61,2 GB`, `412.380`).
- Sebelum menyerahkan UI apa pun (Figma maupun kode): jalankan skill **ui-ux-pro-max** dan **unslop**, periksa **heuristik NN/g** dan **Laws of UX**, lalu catat hasilnya di DEV-LOG (R-U8).
- Hemat disk: jalankan `cargo clean` sesekali dan jangan menambah dependency berat tanpa alasan.

## Don't
- Jangan memakai `std::fs::remove_file` atau `remove_dir_all` pada file pengguna di luar jalur yang diizinkan R-24, R-31, dan R-31a.
- Jangan mengikuti symlink, junction, atau reparse point saat memindai (R-2).
- Jangan menulis warna literal di komponen, jangan memakai font mono untuk teks atau path, dan jangan membuat tebal di atas 600 atau huruf kapital paksa.
- Jangan memakai tombol merah penuh di luar dialog konfirmasi (R-29). Jangan memakai `window.confirm`.
- Jangan mengirim data pengguna ke luar. Lega sepenuhnya offline.
- Jangan memakai data asli pemilik (folder kerja, dokumen kantor, foto pribadi, dan lain-lain) di test, fixture, dokumentasi, atau commit.
- Jangan menambahkan fitur v0.2 atau v0.3 (Cache & Sampah, Mode Cepat) sebelum v0.1 selesai dan spec-nya disetujui.
- Jangan membuat Redo atau backup tambahan (SPEC §3, non-goals).

## Git
- Commit dan push memakai akun Git pemilik. **Jangan menambahkan baris `Co-Authored-By` atau author Claude.**
- Pesan commit berbahasa Indonesia. Nama branch dan judul PR mengikuti fiturnya, misalnya "Pindai & Peta Disk" atau "Duplikat dengan pratinjau".
- Remote GitHub ditentukan pemilik, jadi tanya dulu sebelum push pertama.
