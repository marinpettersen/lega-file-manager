/** Kategori (R-9): nama dan kelas warnanya. Nilai warna hanya ada di `styles/tokens.css` (`--cat-*`). */
import type { Category } from "./types";

export const KATEGORI: Record<Category, { nama: string; kelas: string }> = {
  app: { nama: "Aplikasi & cache", kelas: "bg-cat-app" },
  doc: { nama: "Dokumen", kelas: "bg-cat-doc" },
  media: { nama: "Media", kelas: "bg-cat-media" },
  arsip: { nama: "Arsip & unduhan", kelas: "bg-cat-arsip" },
  kode: { nama: "Kode & toolchain", kelas: "bg-cat-kode" },
  lainnya: { nama: "Lainnya", kelas: "bg-cat-lainnya" },
};
