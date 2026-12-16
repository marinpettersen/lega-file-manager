/**
 * Data sintetis untuk mock Tauri (hanya dev di browser). Semua nama dan path karangan: jangan menyalin nama atau
 * path nyata ke sini. Penanda MOCK_SENTINEL dipakai `npm run cek:bundel` untuk membuktikan berkas ini tidak masuk produksi.
 */
import type { BigFile, BigKind, Category, Child, DriveDto, DupGroup, HistoryRow, Hit, OpItem } from "../lib/types";

export const MOCK_SENTINEL = "LEGA-MOCK-DATA-SINTETIS";

const GB = 1024 ** 3;
const MB = 1024 ** 2;

export function driveSample(fSiap: boolean): DriveDto[] {
  return [
    {
      root: "C:\\", status: "siap", label: "Lokal", kind: "Lokal", fs: "NTFS", total: 270 * GB, free: Math.round(27.2 * GB),
      recycle: { supported: true, size: Math.round(2.3 * GB), items: 41, max_bytes: 20 * GB, nuke_on_delete: false, query_failed: false },
    },
    {
      root: "D:\\", status: "siap", label: "Data", kind: "Lokal", fs: "NTFS", total: 204 * GB, free: Math.round(31.5 * GB),
      // Recycle Bin yang gagal dibaca: UI harus menulis "Tidak tersedia", bukan 0.
      recycle: { supported: true, size: 0, items: 0, max_bytes: 10 * GB, nuke_on_delete: false, query_failed: true },
    },
    {
      root: "E:\\", status: "siap", label: "Cadangan", kind: "Removable", fs: "exFAT", total: 2048 * GB, free: Math.round(1228.8 * GB),
      recycle: { supported: false, size: 0, items: 0, max_bytes: null, nuke_on_delete: false, query_failed: false },
    },
    fSiap
      ? {
          root: "F:\\", status: "siap", label: "Flashdisk", kind: "Removable", fs: "FAT32", total: 32 * GB, free: 30 * GB,
          recycle: { supported: true, size: 0, items: 0, max_bytes: 1 * GB, nuke_on_delete: false, query_failed: false },
        }
      : { root: "F:\\", status: "memeriksa", label: null, kind: null, fs: null, total: null, free: null, recycle: null },
    { root: "Z:\\", status: "tidak_tersedia", label: null, kind: null, fs: null, total: null, free: null, recycle: null },
  ];
}

const NAMA = ["Proyek Aurora", "Arsip Kampus", "Zéta-Laporan", "Catatan 📚", "Salinan Cadangan", "Unduhan Lama", "Foto Liburan", "Video Mentah", "Aplikasi Portabel", "Data Eksperimen", "Perpustakaan Musik", "node_modules", "Berkas Sementara", "Sketsa Desain"];
const KATEGORI: Category[] = ["app", "doc", "media", "arsip", "kode", "lainnya"];

/** Anak folder sintetis, ukuran menurun, dengan satu "Lainnya" di akhir dan beberapa keadaan khusus. */
export function childrenSample(node: number): Child[] {
  const out: Child[] = [];
  let sisa = 142 * GB;
  for (let i = 0; i < NAMA.length; i++) {
    const size = Math.round(sisa * 0.38);
    sisa -= size;
    out.push({
      id: node * 100 + i + 1, name: NAMA[i], is_dir: i !== 11 || node % 2 === 0, size, files: Math.round(size / (180 * 1024)) + 1,
      mtime: i === 4 ? null : 1_797_300_000 - i * 3 * 86400, category: KATEGORI[i % 6], share: 0, other_count: 0,
      link: i === 9, unreadable: i === 5, protected: i === 7,
    });
  }
  const total = out.reduce((a, c) => a + c.size, 0);
  out.forEach((c) => (c.share = c.size / total));
  return out;
}

export function longPath(root: string, seed: number): string {
  const potong = Array.from({ length: 9 }, (_, i) => `Kumpulan Dokumen Sangat Panjang é 📚 Tahap ${seed}-${i}`);
  return `${root}Contoh\\${potong.join("\\")}\\Ringkasan akhir tahun (salinan ${seed}).xlsx`;
}

const JENIS: BigKind[] = ["video", "arsip", "imagedisk", "installer", "gambar", "dokumen", "teks", "audio", "lainnya"];

export function bigFilesSample(n: number): BigFile[] {
  return Array.from({ length: n }, (_, i) => ({
    root: "C:\\", id: i + 1,
    path: i % 7 === 0 ? longPath("C:\\", i) : `C:\\Contoh\\${NAMA[i % NAMA.length]}\\berkas-${i + 1}.${["mp4", "zip", "iso", "exe", "jpg", "docx", "txt", "mp3", "bin"][i % 9]}`,
    size: Math.round((4 * GB) / (1 + i * 0.07)) + 100 * MB, kind: JENIS[i % JENIS.length], mtime: i % 11 === 0 ? null : 1_797_000_000 - i * 40_000, protected: i % 50 === 3,
  }));
}

export function dupGroupsSample(n: number): DupGroup[] {
  return Array.from({ length: n }, (_, g) => {
    const size = Math.round((900 * MB) / (1 + g * 0.4));
    const files = Array.from({ length: 2 + (g % 3) }, (_, k) => ({
      path: k === 1 && g % 4 === 0 ? longPath("D:\\", g) : `${k === 0 ? "C" : "D"}:\\Contoh\\${NAMA[(g + k) % NAMA.length]}\\Salinan ${g + 1}${k ? ` (${k + 1})` : ""}.jpg`,
      size, mtime: 1_790_000_000 - k * 86400 * 9, created: g % 5 === 0 ? null : 1_780_000_000 + k * 777, protected: false,
    }));
    return { id: `grup-${g + 1}`, size, savings: size * (files.length - 1), files_total: files.length, files, keep: { terlama: files[0].path, terbaru: files[files.length - 1].path, path_terpendek: files[0].path } };
  });
}

export function hitsSample(kw: string): Hit[] {
  const nama = ["ZETA_notulen.docx", "Zéta.txt", "zeta-dashboard", "ze-ta_rekap.xlsx", "zetta.pdf"];
  return nama.map((n, i) => ({
    root: "C:\\", id: i + 1, path: `C:\\Contoh\\${NAMA[i]}\\${n}`, is_dir: n === "zeta-dashboard", size: (i + 1) * 3 * MB,
    group: i < 3 ? "nama" : i === 3 ? "mirip" : "arsip", score: i < 3 ? 1 : i === 3 ? 0.92 : 0.7, archive_hits: i === 4 ? 3 : 0,
    archive_note: i === 4 ? "Isi arsip cocok dengan \"" + kw + "\"" : null, relevant: true,
  }));
}

const op = (i: number, ok = true): OpItem => ({
  from: i % 3 === 0 ? longPath("C:\\", i) : `C:\\Contoh\\${NAMA[i % NAMA.length]}\\berkas ${i}.txt`, to: ok ? `$R${i}ABC` : null, size: (i + 1) * 12 * MB, ok, error: ok ? null : "Sedang dipakai aplikasi lain.", dipulihkan: null,
});

export function historySample(): HistoryRow[] {
  const t = 1_797_390_000;
  return [
    { id: 4, time: t - 600, jenis: "recycle", tujuan: null, status: "selesai", alasan: null, size: Math.round(4.2 * GB), item_total: 3, item_ok: 3, bisa_diurungkan: true, bisa_dikosongkan: false, sampel: [op(1), op(2), op(3)] },
    { id: 3, time: t - 3600 * 2, jenis: "pindah", tujuan: "E:\\Arsip Kerja\\Contoh", status: "selesai", alasan: null, size: Math.round(1.1 * GB), item_total: 6, item_ok: 6, bisa_diurungkan: true, bisa_dikosongkan: false, sampel: [op(4), op(5)] },
    { id: 2, time: t - 86400, jenis: "karantina", tujuan: "E:\\.lega-karantina", status: "selesai", alasan: null, size: Math.round(1.1 * GB), item_total: 12, item_ok: 12, bisa_diurungkan: true, bisa_dikosongkan: true, sampel: [op(6)] },
    { id: 1, time: t - 86400 * 2, jenis: "recycle", tujuan: null, status: "tidak_bisa_diurungkan", alasan: "Recycle Bin sudah dikosongkan", size: 812 * MB, item_total: 1, item_ok: 1, bisa_diurungkan: false, bisa_dikosongkan: false, sampel: [op(7)] },
  ];
}

export const opSample = op;
