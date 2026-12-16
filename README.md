# Lega

Aplikasi desktop Windows untuk **melihat ke mana ruang disk habis**, lalu **membebaskan dan merapikannya dengan aman**.

Lega menggabungkan peta disk, pencari duplikat, dan perapian file berdasarkan kata kunci dalam satu aplikasi. Semua penghapusan lewat Recycle Bin dan bisa diurungkan.

> **Status:** sedang dibangun (v0.1 / MVP). Belum ada rilis.

![Peta Disk](docs/screenshots/peta-disk.png)

<table>
  <tr>
    <td><img src="docs/screenshots/duplikat.png" alt="Duplikat dengan pratinjau foto"></td>
    <td><img src="docs/screenshots/rapikan.png" alt="Rapikan berdasarkan kata kunci"></td>
  </tr>
  <tr>
    <td align="center">Duplikat: pratinjau, pilih salinan yang disimpan</td>
    <td align="center">Rapikan: cari kata kunci, cek isi, pindahkan</td>
  </tr>
</table>

![Peta Disk tema gelap](docs/screenshots/peta-disk-gelap.png)

<sub>Gambar di atas adalah desain Figma dengan data contoh, bukan tangkapan layar aplikasi.</sub>

### Tampilan yang sudah dibangun

<table>
  <tr>
    <td><img src="docs/screenshots/ui-dialog-hapus.jpg" alt="Dialog konfirmasi sebelum file dipindahkan ke Recycle Bin, tema terang"></td>
    <td><img src="docs/screenshots/ui-komponen-gelap.jpg" alt="Komponen Lega dengan daftar drive dan peringatan Riwayat, tema gelap"></td>
  </tr>
  <tr>
    <td align="center">Konfirmasi sebelum menghapus (tema terang)</td>
    <td align="center">Komponen dan daftar drive (tema gelap)</td>
  </tr>
</table>

<sub>Tangkapan layar halaman uji komponen dengan data contoh. Layar lengkapnya masih dibangun, dan gambarnya akan diperbarui.</sub>

## Fitur v0.1

| Fitur | Yang dilakukan |
|---|---|
| **Peta Disk** | Memindai drive atau folder (internal maupun USB/HDD eksternal) secara paralel, lalu menampilkan treemap dan tabel folder terbesar. |
| **File Besar** | 500 file terbesar, bisa difilter berdasarkan ukuran dan jenis (video, arsip, image disk, installer). |
| **Duplikat** | Mencari salinan identik secara bertahap (ukuran, lalu hash sebagian, lalu hash penuh blake3). Setiap salinan bisa dipratinjau, dan satu salinan per grup selalu disimpan. |
| **Rapikan** | Ketik kata kunci untuk menemukan file dan folder yang namanya mengandung kata itu, yang namanya mirip, atau yang ada di dalam arsip zip/tar/7z. Setelah dicek lewat pratinjau, pindahkan ke folder mana saja, di drive mana saja. |
| **Hapus aman** | Hanya ke Recycle Bin, selalu dengan konfirmasi. Untuk drive tanpa Recycle Bin, item dimasukkan ke karantina. |
| **Riwayat & Urungkan** | Setiap pindah dan hapus tercatat dan bisa diurungkan (Ctrl+Z). |
| **Pratinjau** | Foto, PDF, teks/kode, docx, xlsx, video/audio, dan isi arsip. Hanya untuk dibaca. |

### Berikutnya
- **v0.2: Cache & Sampah.** Mendeteksi cache, file sementara, dan dump, dengan label "aman dihapus" atau "perlu dicek".
- **v0.3: Mode Cepat (NTFS).** Membaca MFT seperti WizTree. Izin Administrator diminta hanya saat tombolnya diklik.

## Prinsip keselamatan

- **Tidak ada penghapusan permanen**, kecuali lewat aksi eksplisit "Kosongkan Recycle Bin" atau "Kosongkan karantina", masing-masing dengan konfirmasi sendiri.
- **File dan folder sistem Windows dikunci**, dan penguncian ini ditegakkan di backend, bukan hanya disembunyikan di tampilan.
- **Pindah antar drive**: file disalin dan diverifikasi hash-nya dulu, baru sumbernya dihapus. Kalau verifikasi gagal, sumber tidak disentuh.
- **Tidak ada yang ditimpa.** Nama yang bentrok diberi akhiran ` (2)`.
- **Sepenuhnya offline.** Tidak ada data yang dikirim ke mana pun.
- **Berjalan tanpa hak Administrator.**

## Teknologi

- **Backend:** Rust. Semua logika ada di crate murni `crates/lega-core`, terpisah dari Tauri supaya bisa diuji sendiri.
  - `jwalk` + `rayon` untuk memindai, `blake3` untuk hash, `strsim` untuk kemiripan nama
  - `zip` / `tar` / `sevenz-rust2` untuk membaca isi arsip
  - `trash` + Windows API
- **Shell desktop:** Tauri 2 dengan WebView2 bawaan Windows.
- **Frontend:** React, TypeScript, Vite, Tailwind CSS v4, `d3-hierarchy` (treemap), Lucide, IBM Plex Sans/Mono.
- **Data:** hasil pindaian disimpan di memori, dan riwayat di `%LOCALAPPDATA%\Lega\riwayat.jsonl`. Tidak ada server atau database.

## Menjalankan dari kode

Yang dibutuhkan:
- Windows 10/11 x64
- [Rust](https://rustup.rs/) (stable, toolchain MSVC)
- Visual Studio 2022 Build Tools (workload "Desktop development with C++")
- Node.js 20 atau lebih baru
- WebView2 Runtime (sudah ada di Windows 11)

```powershell
npm install
npm run tauri dev
```

Untuk pengujian:

```powershell
cargo test -p lega-core   # logika inti
npm test                  # frontend (Vitest, tersedia mulai tahap UI)
```

Untuk build rilis:

```powershell
npm run tauri build
```

## Struktur repo

```
crates/lega-core/   logika murni: pindai, pohon, duplikat, cari, arsip, pindah, hapus, riwayat, pratinjau
src-tauri/          shell Tauri: command & event yang memanggil lega-core
src/                frontend React
docs/               rencana implementasi
SPEC.md             spesifikasi: aturan (R-x) & kriteria penerimaan (AC-x)
DEV-LOG.md          catatan pengembangan
```

## Cara berkontribusi

Proyek ini dikerjakan dengan alur **spec-driven**:
1. Setiap perubahan perilaku dimulai dari `SPEC.md`.
2. Setiap aturan dan kriteria penerimaan punya test yang menyebut ID-nya, dan `spec_trace` memastikan tidak ada yang terlewat.
3. Setiap unit kerja ditutup dengan entri di `DEV-LOG.md`.

Lihat [`CLAUDE.md`](CLAUDE.md) untuk panduan lengkapnya.

## Lisensi

[MIT](LICENSE)
