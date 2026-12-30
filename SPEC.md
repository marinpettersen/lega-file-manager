# SPEC — Lega

**Lega** adalah aplikasi desktop Windows untuk melihat ke mana ruang disk habis, lalu membebaskan dan merapikannya dengan aman.
Dibangun dengan Rust + Tauri 2 + React. Status: **v0.1 (MVP) — spec, belum ada kode.**

Desain acuan: Figma file **"Lega"** (https://www.figma.com/design/8CzBVrVE10Tv4OXkDb1Oyg/Lega), section **"Lega · MVP (draf 3)"** (11 frame). Kalau desain dan spec ini berbeda, spec yang menang, dan bedanya dicatat di §13.

---

## 1. Kenapa aplikasi ini dibuat

Pemilik pernah membersihkan disk secara manual: build cache Docker 23 GB, `node_modules` di folder backup, zip/tar dobel di `D:\Arsip` dan `D:\Kantor`. Kegiatan itu butuh banyak perintah dan tebakan.
Aplikasi yang sudah ada hanya mengerjakan sebagian:
- WizTree, WinDirStat, dan SpaceSniffer: peta disk.
- Czkawka/Krokiet dan dupeGuru: duplikat.
- BleachBit: cache.

Belum ada yang menggabungkan semuanya dengan **pengelompokan dan pemindahan berdasarkan kata kunci**.

Lega dianggap berhasil kalau pemilik bisa mengulang bersih-bersih seperti itu dalam beberapa menit:
- tahu folder mana yang besar,
- membuang salinan ganda setelah melihat isinya,
- mengumpulkan file yang tersebar (misalnya semua yang berkaitan dengan "zeta") ke satu folder,
- semuanya tanpa takut salah hapus.

## 2. Pengguna & konteks

- Satu pengguna, yaitu pemilik. Developer di Windows 11, Dell Latitude 5400, RAM 16 GB.
- Drive: C: dan D: (NTFS, ruang kosong tinggal sedikit), sesekali HDD eksternal atau flashdisk (NTFS atau exFAT).
- Bahasa UI, dokumentasi, dan commit: **Bahasa Indonesia**.
- Aplikasi dijalankan **tanpa hak Administrator** (lihat §4 untuk Mode Cepat).

## 3. Cakupan

### v0.1 — MVP (spec ini)
| Fitur | Layar Figma |
|---|---|
| F-1 Pindai drive/folder + Peta Disk (treemap + tabel) | 1, 2, 10 |
| F-2 File Besar | 3 |
| F-3 Duplikat dengan pratinjau dan pilihan salinan yang disimpan | 4, 7 |
| F-4 Rapikan: kata kunci, nama mirip, isi arsip, pratinjau, pindahkan | 5, 6 |
| F-5 Hapus aman (Recycle Bin / karantina) | 7, 8 |
| F-6 Riwayat + Urungkan | 9 |
| F-7 Pratinjau isi file (dipakai F-3 dan F-4) | 4, 5 |

### Tahap berikutnya (hanya rencana, lihat §11)
- v0.2: **Cache & Sampah** (menu sudah tampil dengan label "Segera").
- v0.3: **Mode Cepat (NTFS/MFT)**. Tombolnya sudah tampil di v0.1, tapi saat diklik hanya menjelaskan bahwa fitur ini belum tersedia.
- Nanti: cache hash permanen, saran grup nama mirip otomatis tanpa kata kunci.

### Non-goals (bukan untuk v0.1)
- Platform selain Windows.
- Banyak pengguna, sinkronisasi, atau cloud.
- Mengedit isi file. Pratinjau hanya untuk dibaca.
- Redo. Backup tambahan sengaja tidak ada, karena salinan justru memakan ruang yang mau dibebaskan.
- Menghapus isi Docker, WSL, atau `.vhdx` secara langsung. Lega hanya menunjukkan ukurannya.

### Anti-goals (gagal walaupun secara teknis berjalan)
- Ada file yang hilang permanen tanpa jalan kembali, di luar aksi eksplisit "Kosongkan karantina".
- Aplikasi bisa memindahkan atau menghapus file sistem Windows.
- Tampilannya bikin pusing: ramai warna, terlalu banyak angka, terlalu banyak tombol per layar.
- Pemindaian membuat laptop tidak bisa dipakai, misalnya UI macet atau RAM habis.

## 4. Batasan

- Windows 11 x64, WebView2 (sudah terpasang), toolchain Rust stable-msvc dan VS Build Tools 2022 (sudah terpasang).
- Ruang disk sempit. Folder `target/` dijaga seminimal mungkin (lihat §10).
- Tanpa hak Administrator. Folder yang tidak bisa dibaca dilaporkan, tidak dianggap 0.
- Drive tanpa Recycle Bin (umumnya exFAT/FAT32 removable) tetap harus aman (R-32).

## 5. Pendekatan yang dipertimbangkan

**Cara memindai:**
1. **Pemindaian paralel biasa (jwalk, tanpa Administrator).** Jalan di semua filesystem. Drive C: penuh kira-kira 30 detik sampai 2 menit.
2. **Pemindaian paralel sebagai bawaan, ditambah "Mode Cepat" yang meminta izin Administrator hanya saat diklik dan membaca MFT NTFS.** Hasil dalam hitungan detik, khusus NTFS.
3. **Selalu Administrator dan selalu MFT.** Paling cepat, tapi ada pop-up UAC setiap kali dibuka, dan tetap butuh cara biasa untuk exFAT.

**Dipilih: nomor 2.** v0.1 memakai pemindaian biasa, dan Mode Cepat masuk v0.3. Alasannya: aman, MVP cepat jadi, dan kecepatan setara WizTree tetap bisa ditambahkan tanpa merombak.

**Cara mencari duplikat:** dikelompokkan per ukuran, lalu hash sebagian, lalu hash penuh blake3. Cara ini sama dengan Czkawka, tapi ditulis ulang secara ringkas. `czkawka_core` tidak dipakai karena dependensinya berat (pemrosesan gambar dan video) dan model datanya tidak cocok dengan hasil pindaian Lega.

**Frontend:** React + TypeScript + Vite + Tailwind v4, konsisten dengan proyek pemilik yang lain. Treemap digambar sendiri dengan `d3-hierarchy`.

## 6. Arsitektur

```
lega/
  crates/lega-core/      logika murni: pindai, pohon, duplikat, cari, arsip, pindah, hapus, riwayat. TANPA Tauri.
  src-tauri/             shell Tauri: command & event, memanggil lega-core
  src/                   frontend React
```

- **`lega-core`** tidak mengimpor Tauri sama sekali, supaya bisa diuji dengan `cargo test` pada folder sementara.
- **Pohon hasil pindaian** disimpan di memori, di backend, dalam bentuk arena `Vec<Node>`:
  - setiap node berisi nama, induk, jenis (file/folder), ukuran, jumlah file, waktu diubah, dan kategori;
  - ukuran folder adalah jumlah ukuran anaknya;
  - frontend hanya meminta potongan yang sedang dilihat (anak dari satu folder, 500 file terbesar, satu halaman hasil), tidak pernah menerima seluruh pohon.
- **Tugas panjang** (pindai, hash, cari arsip, pindah) berjalan di thread latar dengan pool rayon. Progres dikirim lewat event Tauri paling sering setiap 100 ms. Setiap tugas bisa dibatalkan, dan khusus hash bisa dijeda.
- **Data aplikasi** disimpan di `%LOCALAPPDATA%\Lega\` (riwayat dan pengaturan). Tidak ada database server.

## 7. Aturan perilaku (R-x)

### Pindai & drive
- **R-1** Daftar drive dibaca dari Windows. Untuk setiap drive ditampilkan:
  - huruf drive dan label,
  - jenis (lokal, removable, jaringan),
  - filesystem,
  - total dan ruang kosong.

  Daftar diperbarui saat drive dicolok atau dicabut (polling setiap 3 detik sudah cukup).
- **R-2** Pemindaian bisa dijalankan untuk satu drive penuh atau satu folder pilihan. Penelusuran dilakukan paralel. Symlink, junction, dan reparse point **tidak diikuti** (dicatat sebagai item berukuran 0 dengan tanda "tautan").
- **R-3** Ukuran yang dihitung adalah ukuran logis file (panjang file). Hardlink ke file yang sama dihitung sekali per pindaian, berdasarkan file ID.
- **R-4** Folder atau file yang tidak bisa dibaca (akses ditolak, sedang dipakai) dicatat di daftar "Tidak bisa dibaca" beserta jumlahnya. Jangan ditampilkan sebagai 0 B. Ringkasannya muncul di kepala Peta Disk.
- **R-5** Selama memindai, UI menampilkan:
  - jumlah file,
  - byte terhitung,
  - waktu berjalan,
  - path yang sedang diproses,
  - progres terhadap ruang terpakai drive. Untuk pindaian folder, progres tidak menentu (indeterminate).

  Pemindaian bisa dibatalkan dengan tombol Batalkan atau tombol Esc.
- **R-6** Pindaian berikutnya pada drive/folder yang sama menggantikan hasil sebelumnya. Hasil berbagai drive bisa disimpan bersamaan di memori.

### Peta Disk
- **R-7** Treemap memakai algoritma squarified. Isinya anak langsung dari folder yang sedang dibuka. Anak yang ukurannya di bawah 0,5% dari folder digabung jadi petak "Lainnya".
- **R-8** Klik petak folder untuk masuk ke folder itu. Breadcrumb, tombol kembali di sebelah kirinya, dan tombol Backspace dipakai untuk naik; tombol kembali dan Backspace naik satu tingkat. Petak atau baris yang dipilih ditandai dengan garis tepi tebal.
- **R-9** Warna petak mengikuti **kategori dominan menurut byte** di dalamnya. Kategorinya: Aplikasi & cache, Dokumen, Media, Arsip & unduhan, Kode & toolchain, Lainnya. Pemetaan ekstensi ke kategori ada di satu tabel di `lega-core`.
- **R-10** Tabel di bawah treemap berisi nama, ukuran, porsi (bilah + %), jumlah file, dan waktu diubah. Bisa diurutkan per kolom, defaultnya dari ukuran terbesar.

### File Besar
- **R-11** Menampilkan 500 file terbesar dari semua hasil pindaian yang ada. Filternya ukuran minimal (100 MB, 500 MB, 1 GB) dan jenis (Semua, Video, Arsip, Image disk, Installer).

### Area terlindungi
- **R-12** Path berikut **tidak bisa dipilih** untuk dihapus atau dipindah, dan ditandai ikon gembok. Daftar ini adalah **batas minimum**: menambah daftar itu aman, menguranginya harus lewat perubahan spec.
  - **Di drive sistem** (`%SystemDrive%`, path diambil dari variabel environment, bukan ditulis mati `C:`):
    - `%SystemRoot%` (Windows)
    - `Program Files`, `Program Files (x86)`, `ProgramData` (termasuk `WindowsApps`)
    - `Recovery`, `Boot`, `EFI`, `bootmgr`, `BOOTNXT`
    - `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`
    - `Users\Default`, `Users\Public`, dan profil pengguna lain selain pengguna yang sedang login
  - **Di setiap drive:** `System Volume Information`, `$Recycle.Bin`, dan root drive itu sendiri.
  - `Windows.old` dan `$WINDOWS.~BT` juga terlindungi di v0.1. Di v0.2, keduanya hanya boleh dihapus lewat aturan Cache & Sampah yang eksplisit.

  Aturan ini ditegakkan **di backend**. Command hapus atau pindah menolak path terlindungi walaupun frontend mengirimkannya.

### Duplikat
- **R-13** Kandidat duplikat adalah file berukuran ≥ 1 MB (ambang ini bisa diubah), dari hasil pindaian, dengan ukuran yang sama persis. File terlindungi dan hardlink ke file yang sama tidak ikut.
- **R-14** Tahapannya: kelompokkan per ukuran → hash blake3 dari 64 KB pertama dan 64 KB terakhir → hash blake3 penuh untuk yang masih sama. Hanya file dengan hash penuh yang sama yang dianggap duplikat.
- **R-15** Hash dihitung paralel. Progresnya (kandidat selesai dari total dan persen) tampil di strip atas, dan bisa dijeda atau dibatalkan. Grup yang sudah pasti langsung muncul di daftar walaupun hash belum selesai.
- **R-16** Grup diurutkan dari penghematan terbesar, yaitu ukuran × (jumlah salinan − 1).
- **R-17** Di setiap grup, pengguna memilih **tepat satu salinan yang disimpan**, dan sisanya ditandai "Ke Recycle Bin". Pilihan otomatisnya: Terlama (bawaan, berdasarkan waktu dibuat), Terbaru, dan Path terpendek. Backend menolak permintaan yang akan menghapus semua salinan dalam satu grup.
- **R-18** Panel pratinjau grup menampilkan setiap salinan (path, waktu dibuat dan diubah) dan pratinjau isinya (R-37). Untuk foto juga ditampilkan resolusi, tanggal diambil, dan kamera (dari EXIF) kalau datanya ada. "Bandingkan besar" membuka tampilan foto berdampingan dalam ukuran penuh.

### Rapikan
- **R-19** Pengguna mengetik kata kunci. Pencarian berjalan di nama file dan folder dari hasil pindaian, tanpa membedakan huruf besar-kecil dan tanpa membedakan aksen. Cakupannya bisa dibatasi per drive, juga jenisnya (file, folder, atau keduanya).
- **R-20** Hasil dibagi tiga kelompok:
  1. **Nama mengandung kata kunci.** Kecocokan substring.
  2. **Nama mirip** (kalau opsinya menyala), untuk nama yang tidak termasuk kelompok 1. Skornya adalah nilai tertinggi dari dua cara berikut, dan masuk kelompok ini kalau ≥ 0,85. Ditampilkan sebagai "mirip NN%".
     - (a) Pemisah dibuang dulu (spasi, `-`, `_`, `.`), lalu dicek apakah hasilnya mengandung kata kunci. Contoh: `ze-ta_rekap` → `zetarekap` cocok, skor 95%. _(Keputusan builder: dinilai 95%, bukan 100%, karena bukan kecocokan persis.)_
     - (b) Nama dipecah jadi token (pemisahnya karakter non-alfanumerik dan batas camelCase), dan juga dibentuk gabungan dua token yang bersebelahan. Setiap token dan gabungan dibandingkan dengan kata kunci memakai Jaro-Winkler.
  3. **Ditemukan di dalam arsip** (kalau opsinya menyala). Arsip zip, tar, tar.gz/tgz, dan 7z yang ada **path entri di dalamnya** yang mengandung kata kunci. Yang ditampilkan adalah jumlah entri yang cocok.
- **R-21** Pemeriksaan arsip hanya membaca daftar entri, tidak mengekstrak:
  - zip dan 7z dibaca dari direktori atau header-nya;
  - tar.gz perlu didekompresi berurutan, jadi hanya diperiksa kalau ukurannya ≤ 2 GB (ambang ini bisa diubah);
  - arsip yang lebih besar, terenkripsi, atau rusak tetap tampil dengan keterangan "Tidak diperiksa: terlalu besar", "Terkunci", atau "Rusak";
  - isi tar.gz setelah didekompresi dibatasi 16 GB sebagai pengaman terhadap arsip yang mengembang tidak wajar. Arsip yang melewatinya tetap tampil dengan keterangan "Tidak diperiksa: terlalu besar";
  - arsip OneDrive yang hanya tersimpan online tidak dibuka, karena membukanya berarti mengunduhnya. Arsip ini tetap tampil dengan keterangan "Tidak diperiksa: hanya tersimpan online";
  - arsip yang sedang dipakai aplikasi lain atau tidak boleh diakses tetap tampil dengan keterangan "Tidak bisa dibuka", bukan "Rusak".

  Pemeriksaan berjalan di latar dengan progres dan bisa dibatalkan.
- **R-22** Status awal "Relevan": item kelompok 1 dicentang hanya kalau memenuhi dua syarat berikut. Kelompok 2 dan 3 tidak dicentang.
  1. Kata kuncinya ada di **awal kata** pada nama. Awal kata adalah awal nama, sesudah pemisah, pergantian huruf dan angka, atau batas camelCase. Contoh untuk `zeta`: `zeta_notulen` dan `ProyekZeta` dicentang, `normalizeTailwind` tidak. Aksara tanpa huruf besar-kecil selalu dianggap awal kata.
  2. Item itu **bukan folder program dan tidak berada di dalamnya**. Folder program adalah folder yang namanya diawali titik (misalnya `.git`, `.venv`), `node_modules`, `bower_components`, `site-packages`, `dist-packages`, `__pycache__`, `venv`, `AppData`, `ProgramData`, `Program Files`, `Program Files (x86)`, dan `$Recycle.Bin`. Yang diperiksa hanya folder di bawah akar pindaian, karena akar itu dipilih sendiri oleh pengguna.

  Item kelompok 1 yang tidak memenuhi syarat tetap ditampilkan di bawahnya dengan judul sendiri. Pengguna menandai Relevan atau Bukan lewat checkbox atau tombol di panel pratinjau.
- **R-23** Hanya item yang dicentang Relevan yang dipindahkan, dan tujuannya bisa salah satu dari:
  - **folder yang sudah ada** di drive mana saja, dipilih lewat dialog folder Windows atau daftar "Terakhir dipakai" (maksimal 5);
  - **folder baru**: nama yang diisi pengguna di dalam folder induk pilihan, di drive mana saja.

  Folder tujuan tidak boleh berada di dalam item yang sedang dipindah, dan tidak boleh termasuk area terlindungi (R-12).
- **R-24** Cara memindahkan:
  - **Drive yang sama:** cukup rename, jadi instan.
  - **Drive berbeda:** salin, lalu verifikasi (ukuran sama dan hash blake3 sama), baru hapus sumbernya. Kalau verifikasi gagal, sumber tidak disentuh dan salinan yang gagal dibersihkan.
  - **Folder** dipindah utuh beserta strukturnya.
- **R-25** Kalau di tujuan sudah ada item dengan nama yang sama, item yang baru diberi akhiran ` (2)`, ` (3)`, dan seterusnya. Tidak ada yang ditimpa.
- **R-26** Sebelum memindah, dialog menyebutkan:
  - jumlah item dan total ukuran,
  - berapa item yang instan dan berapa yang harus disalin, dengan perkiraan waktu,
  - apakah ruang kosong di tujuan cukup. Kalau tidak cukup, tombol Pindahkan nonaktif dan alasannya ditampilkan.
- **R-27** Item yang gagal dipindah (sedang dipakai, akses ditolak) dilewati. Setelah selesai, semuanya dilaporkan dalam satu ringkasan. Item yang berhasil tetap tercatat di Riwayat.

### Hapus & karantina
- **R-28** Satu-satunya cara menghapus adalah lewat **Recycle Bin Windows**, dan selalu melalui dialog konfirmasi yang menyebut jumlah file, total ukuran, dan daftar path (maksimal 5, sisanya "dan N lainnya").
- **R-29** Tombol hapus di bilah aksi berbentuk garis merah, sedangkan tombol merah penuh hanya ada di dialog konfirmasi. Tombol Del membuka dialog konfirmasi, tidak langsung menghapus.
- **R-28a** Sebelum menghapus, Lega mengecek kapasitas Recycle Bin di drive itu. File yang lebih besar dari kapasitas tersebut (yang oleh Windows akan dihapus permanen) **ditolak**. Lega lalu menawarkan karantina (R-32), dan menjelaskan bahwa batas kapasitas bisa dinaikkan di pengaturan Recycle Bin Windows. Penghapusan tidak boleh memakai flag yang membuat Windows menghapus permanen diam-diam.
- **R-30** Setelah berhasil, muncul toast "N GB dipindahkan ke Recycle Bin" dengan tombol Urungkan. Angka di Peta Disk dan di daftar langsung diperbarui tanpa perlu memindai ulang. Angka hijau **"N GB dibebaskan"** hanya muncul setelah Recycle Bin atau karantina benar-benar dikosongkan (R-31a).
- **R-31** Lega **tidak pernah** menghapus permanen, kecuali lewat dua aksi eksplisit: "Kosongkan Recycle Bin" (R-31a) dan "Kosongkan karantina". Masing-masing punya dialog konfirmasi yang menyebut bahwa langkah ini permanen, berapa ukurannya, dan berapa jumlah item yang terdampak.
- **R-31a** Untuk setiap drive, Lega menampilkan isi Recycle Bin (ukuran dan jumlah item), yaitu di sisi kiri dan di Riwayat. Tombol **Kosongkan Recycle Bin** berlaku per drive dan mengosongkan seluruh isi Recycle Bin drive itu, termasuk item yang dihapus di luar Lega. Dialog konfirmasinya menyebut hal ini dengan jelas. Setelah dikosongkan, entri Riwayat yang terkait berubah status menjadi "Tidak bisa diurungkan, Recycle Bin sudah dikosongkan". Toast "N GB dibebaskan" ditampilkan dengan angka ruang kosong yang diukur ulang dari drive.
- **R-32** Kalau drive tidak punya Recycle Bin, Lega menolak menghapus dan menawarkan **karantina**:
  - item dipindah (rename, instan) ke `<drive>:\.lega-karantina\<waktu>\` dengan path relatif aslinya;
  - item karantina bisa diurungkan atau dikosongkan dari Riwayat.

### Riwayat & Urungkan
- **R-33** Setiap operasi (hapus ke Recycle Bin, karantina, pindah) dicatat di `%LOCALAPPDATA%\Lega\riwayat.jsonl`, satu baris per operasi. Isinya:
  - id dan waktu,
  - jenis operasi,
  - daftar `{asal, tujuan}` per item,
  - ukuran,
  - status.

  Catatan ditulis **sebelum** operasi dimulai lalu diperbarui setelah selesai, supaya aplikasi yang crash di tengah jalan tetap meninggalkan jejak.
- **R-34** Cara mengurungkan per jenis operasi:
  - **Pindah:** item dipindah balik ke path asalnya (dengan aturan R-24 dan R-25).
  - **Karantina:** item dipindah balik.
  - **Hapus ke Recycle Bin:** item dipulihkan dari Recycle Bin, dicocokkan dari path asli dan waktu hapus. Kalau itemnya sudah tidak ada di Recycle Bin, statusnya menjadi "Recycle Bin sudah dikosongkan" dan tidak bisa diurungkan.
- **R-35** Ctrl+Z mengurungkan operasi terakhir yang masih bisa diurungkan, setelah konfirmasi singkat. **Tidak ada Redo.**

### Pratinjau
- **R-36** Pratinjau hanya untuk membaca dan tidak pernah mengubah file. Pratinjau tidak boleh membuat UI macet: setiap pratinjau dibatasi ukuran dan waktunya, dan kalau melewati batas, yang ditampilkan metadata saja disertai keterangan.
- **R-37** Jenis yang didukung:
  | Jenis | Cara |
  |---|---|
  | Foto jpg, png, webp, gif, bmp | ditampilkan langsung, sudah diperkecil |
  | Foto heic dan jenis lain | thumbnail Windows Shell (512 px) |
  | PDF | penampil PDF bawaan WebView2 |
  | Teks/kode (txt, md, csv, json, log, dan ekstensi kode umum) | 64 KB pertama |
  | docx | teks paragraf dari `word/document.xml` |
  | xlsx | 20 baris pertama dari sheet pertama |
  | Video mp4/webm, audio mp3/wav/m4a | pemutar HTML5 |
  | Arsip zip, tar, tar.gz, 7z | daftar entri; satu entri ≤ 20 MB bisa diintip dengan aturan yang sama |
  | Lainnya | thumbnail Windows Shell + metadata |

  Kata kunci Rapikan disorot di pratinjau teks, dan jumlah kemunculannya ditampilkan.
- **R-38** Tombol "Buka" membuka file dengan aplikasi bawaan Windows, dan "Buka di Explorer" menampilkan file itu dalam keadaan terpilih di Explorer.

### UI (R-U)
- **R-U1** Token warna dan tipografi mengikuti Figma draf 3, frame "11 · Tipografi":
  - netral ink (`#F5F7FA` / `#FFFFFF` / `#ECEFF4`, teks `#111827` / `#4B5565` / `#6B7487`), aksen `#2563EB`, positif `#16A34A`, negatif `#DC2626`;
  - tema gelap (frame 10): halaman `#0B0D14`, sisi `#07080D`, kartu `#11141C`, naik `#1A1E28`, teks `#EEF0F5` / `#A3A9B8` / `#7A8296`, aksen `#3B82F6`, positif `#4CC38A`, negatif `#E5484D`; garis tipis memakai warna teks dengan opasitas 10%;
  - turunan untuk keterbacaan (terang / gelap): teks aksen `#1D4ED8` / `#93C5FD`, teks positif kecil `#15803D` / `#4CC38A`, teks di atas aksen dan di atas negatif `#FFFFFF` / `#07080D`;
  - tema mengikuti pengaturan terang/gelap Windows;
  - tidak boleh menulis warna literal di komponen, semua lewat token.
- **R-U2** Tipografi:
  - IBM Plex Sans untuk teks; IBM Plex Mono **hanya** untuk angka, ukuran, waktu, tombol keyboard, dan isi file teks;
  - skala (ukuran/tinggi baris dalam px): 24/32 judul, 16/24 panel, 14/20 isi, 13/20 teks kedua, 12/16 meta;
  - ketebalan maksimal 600;
  - path ditulis dengan Plex Sans, dipotong di tengah, dan versi lengkapnya muncul di tooltip;
  - angka memakai satu format Indonesia (`61,2 GB`, `412.380`). Ukuran ditulis dengan paling banyak satu angka desimal, dan ",0" tidak ditulis (`270 GB`, bukan `270,0 GB`).
- **R-U3** Jarak kelipatan 4 px. Baris tabel 40 px, baris dua tingkat 52 px, menu 36 px. Sudut: kontrol 8, kartu 12, dialog 16. Teks tidak pernah dipaksa huruf kapital.
- **R-U4** Warna penuh hanya dipakai di treemap dan angka "dibebaskan". Aksen hanya untuk aksi utama, pilihan, dan progres. Merah hanya untuk hapus.
- **R-U5** Teks UI berbahasa Indonesia dengan kalimat aktif, dan tombol menyebut aksinya. Data yang tidak diketahui ditulis "Tidak tersedia", tidak boleh 0.
- **R-U6** Pintasan keyboard: Backspace (naik folder), Del (dialog hapus), Enter (menjalankan tombol yang sedang fokus), Esc (batal/tutup), Ctrl+Z (urungkan). Di dialog hapus dan dialog pengosongan, fokus awal ada di "Batal", jadi Enter membatalkan.
- **R-U7** Daftar panjang (tabel, hasil, grup) divirtualisasi supaya 100 ribu baris tetap lancar.
- **R-U8** Setiap penyerahan UI melewati pemeriksaan skill ui-ux-pro-max dan unslop, heuristik NN/g, dan Laws of UX. Hasil pemeriksaannya dicatat di DEV-LOG.

## 8. Target kinerja

- **P-1** Pindaian C: (sekitar 800 ribu file) selesai ≤ 2 menit di laptop pemilik, dengan cache sistem dalam keadaan dingin.
- **P-2** Selama memindai atau menghitung hash, UI tetap merespons klik dalam ≤ 100 ms.
- **P-3** Memori backend ≤ 400 MB untuk 1 juta entri.
- **P-4** Pencarian kata kunci (tanpa arsip) di 1 juta nama selesai ≤ 1 detik.

## 9. Kriteria penerimaan (AC-x)

| ID | Kriteria | Aturan |
|---|---|---|
| AC-1 | Hasil pindaian folder uji sama persis dengan isinya: ukuran tiap folder adalah jumlah anaknya, symlink/junction tidak diikuti, hardlink dihitung sekali | R-2, R-3 |
| AC-2 | Folder yang tidak bisa dibaca muncul di "Tidak bisa dibaca", tidak dihitung 0 | R-4 |
| AC-3 | Pindaian bisa dibatalkan dan UI kembali normal ≤ 1 detik | R-5 |
| AC-4 | Treemap menggabungkan anak < 0,5% jadi "Lainnya"; drill-down dan Backspace bekerja | R-7, R-8 |
| AC-5 | Kategori dominan folder dihitung menurut byte | R-9 |
| AC-6 | File Besar mengembalikan 500 file terbesar dengan filter yang benar | R-11 |
| AC-7 | Path terlindungi ditolak oleh command hapus dan pindah di backend | R-12 |
| AC-8 | Duplikat hanya mengelompokkan file dengan hash penuh yang sama; dua file berukuran sama dengan awal dan akhir sama tapi tengahnya beda **tidak** dianggap duplikat | R-13, R-14 |
| AC-9 | Grup diurutkan dari penghematan terbesar; menghapus semua salinan dalam satu grup ditolak backend | R-16, R-17 |
| AC-10 | Hash bisa dijeda, dilanjutkan, dan dibatalkan | R-15 |
| AC-11 | Pencarian "zeta" menemukan `ZETA_notulen.docx`, `Zéta.txt`, dan folder `zeta-dashboard` di kelompok 1; `ze-ta_rekap.xlsx` di kelompok 2; `zetta.pdf` muncul dengan skor < 100% | R-19, R-20 |
| AC-12 | Arsip zip, tar, tar.gz, dan 7z yang berisi `x/zeta/a.json` muncul di kelompok 3 dengan jumlah entri cocok yang benar; arsip terenkripsi atau rusak diberi keterangan, tidak membuat aplikasi crash | R-20, R-21 |
| AC-13 | Pindah di drive yang sama memakai rename; pindah antar drive disalin, diverifikasi, lalu sumbernya dihapus; kalau verifikasi gagal, sumber tetap utuh | R-24 |
| AC-14 | Bentrok nama menghasilkan akhiran ` (2)`; tidak ada yang tertimpa | R-25 |
| AC-15 | Tujuan di dalam item yang dipindah atau di area terlindungi ditolak; ruang tujuan yang tidak cukup menonaktifkan tombol Pindahkan | R-23, R-26 |
| AC-16 | Hapus masuk Recycle Bin dan tercatat di Riwayat; urungkan memulihkan ke path asli | R-28, R-33, R-34 |
| AC-17 | Drive tanpa Recycle Bin memakai karantina; urungkan dan kosongkan karantina bekerja | R-32 |
| AC-17a | File yang lebih besar dari kapasitas Recycle Bin ditolak dan ditawarkan karantina; tidak ada penghapusan permanen yang diam-diam | R-28a |
| AC-17b | Toast setelah hapus berbunyi "dipindahkan ke Recycle Bin"; "dibebaskan" hanya muncul setelah pengosongan, dengan angka dari ruang kosong drive yang diukur ulang; entri Riwayat terkait berubah menjadi tidak bisa diurungkan | R-30, R-31a |
| AC-18 | Catatan riwayat ditulis sebelum operasi dimulai; operasi yang terputus tetap terlihat dengan status "Tidak selesai" | R-33 |
| AC-19 | Urungkan pindah mengembalikan semua item ke path asal | R-34 |
| AC-20 | Pratinjau teks dibatasi 64 KB, docx menampilkan teks paragraf, dan kata kunci disorot | R-36, R-37 |
| AC-21 | Format angka Indonesia (`61,2 GB`, `270 GB`, `412.380`) dan path dipotong di tengah | R-U2 |
| AC-22 | Tidak ada warna literal di komponen; tema terang dan gelap sama-sama terbaca | R-U1 |

## 10. Cara kerja & pengujian

- **Spec-driven**:
  1. Perubahan perilaku harus mengubah SPEC.md lebih dulu, dan pemilik menyetujuinya sebelum kode ditulis.
  2. Kode ditulis beserta test.
  3. Setiap unit kerja ditutup dengan entri di `DEV-LOG.md` (entri terbaru di atas).
- **Test di `lega-core`** memakai folder sementara (`tempfile`) dengan fixture **sintetis**, tidak memakai data asli pemilik. Nama test menyebut ID-nya, misalnya `r14_ac8_beda_di_tengah_bukan_duplikat`.
  - `spec_trace` menegakkan bahwa setiap R-x dan AC-x punya test atau tercantum di daftar `PENDING` beserta alasannya.
  - Test harus terbukti gagal saat perilakunya salah, entah dijalankan sebelum kodenya ada atau lewat uji mutasi. Cara pembuktiannya dicatat di DEV-LOG.
- **Recycle Bin dan Shell** (R-28, R-34, thumbnail) diuji lewat test integrasi Windows yang ditandai `#[ignore]` dan dijalankan manual, ditambah checklist e2e manual di DEV-LOG.
- **Frontend:** Vitest untuk format angka, pemotongan path, dan layout treemap.
- **Hemat disk:**
  - `CARGO_TARGET_DIR` tetap di dalam proyek;
  - dependency dev memakai `opt-level` 1;
  - debug info `line-tables-only`;
  - `cargo clean` dijalankan sesekali.
- **Perintah:** `npm install`, `npm run tauri dev`, `cargo test -p lega-core`, `npm test`.

## 11. Rencana tahap berikutnya

### v0.2 — Cache & Sampah
Pemindaian berbasis aturan. Setiap aturan punya nama, pola path, label, dan penjelasan. Labelnya ada dua:
- **Aman dihapus:** bisa dibuat ulang otomatis.
- **Perlu dicek:** mungkin berisi pekerjaan.

Contoh aturan:
- **Aman:**
  - `%TEMP%` (file yang tidak dipakai lebih dari 7 hari)
  - `npm-cache`, `pip` cache, `cargo registry cache`
  - `%LOCALAPPDATA%\CrashDumps`, `*.dmp`
  - thumbnail cache, cache browser
- **Perlu dicek:**
  - `node_modules` di dalam folder yang namanya mengandung "backup", "arsip", atau "old"
  - `target/` dan `dist/` proyek lama
  - `Windows.old`, `$WINDOWS.~BT`
- **Khusus:** build cache Docker dan `.vhdx` WSL **tidak dihapus langsung**. Lega hanya menampilkan perintah yang disarankan (`docker builder prune`, `wsl --manage --set-sparse`/compact) dan ukurannya.

Penghapusannya tetap lewat R-28 sampai R-35.

### v0.3 — Mode Cepat NTFS
- Membaca MFT (`FSCTL_ENUM_USN_DATA` atau parser MFT) lewat proses helper terpisah yang dijalankan dengan `runas` (UAC) hanya saat tombol diklik.
- Komunikasinya lewat named pipe, dan helper hanya bisa membaca.
- Hasilnya dimasukkan ke struktur pohon yang sama dengan pemindaian biasa (§6).
- Drive non-NTFS otomatis memakai pemindaian biasa.

### Nanti
- Cache hash duplikat permanen, dengan kunci path + ukuran + waktu diubah.
- Saran grup nama mirip otomatis tanpa kata kunci (clustering token).
- Perbandingan isi dua arsip yang namanya mirip.

## 12. Git & rilis

- Commit dan push memakai akun Git pemilik. **Tanpa** author atau co-author Claude.
- Pesan commit berbahasa Indonesia. Nama branch dan judul PR mengikuti fiturnya, misalnya "Pindai & Peta Disk" atau "Duplikat dengan pratinjau".
- Remote GitHub ditentukan pemilik sebelum push pertama.

## 13. Deviasi dari desain Figma

- Layar 9: toast setelah hapus diganti dari "4,2 GB dibebaskan" menjadi "4,2 GB dipindahkan ke Recycle Bin" (R-30). Info Recycle Bin per drive dan tombol "Kosongkan Recycle Bin" (R-31a) belum digambar di Figma. Letaknya: di bawah setiap drive di sisi kiri, dan di kepala halaman Riwayat.

### Deviasi dari aturan (disetujui pemilik, 2026-12-14)
- **R-3 (hardlink):** deteksi hardlink hanya dilakukan untuk file berukuran ≥ 1 MiB. Hardlink ke file yang lebih kecil bisa terhitung lebih dari sekali, dengan selisih paling beberapa KB. Alasannya: membuka handle untuk setiap file akan memperlambat pindaian jauh melebihi target P-1.
- **R-3 (placeholder cloud):** file OneDrive yang hanya tersimpan online dihitung 0 B, karena tidak memakai ruang di disk lokal. Yang dimaksud adalah file dengan atribut `RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN`, atau `OFFLINE`. File tetap masuk jumlah file, dan foldernya tetap ditelusuri. File yang sudah diunduh tetap dihitung dengan ukuran logisnya.
- **AC-13 (pindah antar drive):** ada dua jenis item di dalam folder yang tidak ikut dipindah. Keduanya tetap di folder asal dan dilaporkan di ringkasan:
  - **Symlink, junction, dan mount point.** Lega tidak mengikutinya.
  - **File OneDrive yang hanya tersimpan online.** Lega tidak membacanya, karena membacanya akan memicu unduhan.

  Karena itu, folder asal bisa tidak hilang sepenuhnya. Pindah di drive yang sama tetap memakai rename, sehingga semua isinya ikut pindah.
- **R-2 (reparse point):** tautan yang tidak diikuti adalah reparse point jenis *name surrogate*, yaitu symlink, junction, dan mount point. Reparse point lain, seperti placeholder cloud dan dedup, dipindai seperti biasa.
- **R-37 (isi arsip, disetujui 2026-12-15):** entri arsip yang berupa foto HEIC, arsip lain, atau jenis yang tidak punya pratinjau sendiri hanya menampilkan keterangan. Thumbnail Windows Shell membutuhkan file di disk, sedangkan Lega tidak mengekstrak apa pun saat pratinjau (R-36). Entri foto jpg/png/webp/gif/bmp, PDF, video, audio, teks, docx, dan xlsx tetap bisa dipratinjau sampai 20 MB. File yang tidak berada di dalam arsip tidak terpengaruh.
- **R-14 (file yang sama di dua alamat, disetujui 2026-12-16):** satu file fisik yang terlihat di dua alamat bukan duplikat dan hanya dihitung sekali. Contohnya hardlink, atau folder yang sama dipindai lewat drive jaringan, `subst`, atau junction. Alasannya: menghapus salah satu alamatnya tidak mengosongkan ruang, atau malah menghapus satu-satunya file.
- **R-17 (identitas file tidak terbaca, disetujui 2026-12-16):** sebelum menghapus duplikat, Lega membandingkan identitas file di disk (volume dan file ID). Kalau Lega tidak bisa memastikan bahwa salinan yang dihapus berbeda dari yang disimpan, misalnya di sebagian drive jaringan, penghapusannya ditolak disertai alasannya. File itu tetap bisa dihapus manual lewat Explorer.

## 14. Diserahkan ke builder

- Struktur modul internal `lega-core`, nama command dan event Tauri, serta pustaka spesifik (misalnya `zip`, `sevenz-rust`, `tar` + `flate2`, `calamine`, `trash`, `windows` crate), asalkan memenuhi aturan di atas.
- Komponen React dan manajemen state.
- Cara mengukur P-1 sampai P-4.
