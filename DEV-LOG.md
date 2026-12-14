# DEV-LOG — Lega

Entri terbaru di atas.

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
