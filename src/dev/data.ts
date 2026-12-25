/**
 * Data sintetis untuk mock Tauri (hanya dev di browser). Semua nama dan path karangan: jangan menyalin nama atau
 * path nyata ke sini. Penanda MOCK_SENTINEL dipakai `npm run cek:bundel` untuk membuktikan berkas ini tidak masuk produksi.
 */
import type { BigFile, BigKind, Child, DriveDto, DupGroup, HistoryRow, Hit, OpItem } from "../lib/types";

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

/** Folder sintetis Peta Disk. Id node = kunci; 1 = akar. Tiap folder mewakili satu keadaan yang perlu dilihat. */
interface Folder {
  nama: string;
  induk: number | null;
  anak: Child[];
}

const W = 1_797_300_000;
const anak = (id: number | null, name: string, size: number, o: Partial<Child> = {}): Child => ({
  id, name, is_dir: true, size, files: Math.round(size / (180 * 1024)) + 1, mtime: W - ((id ?? 3) % 9) * 3 * 86400, category: "doc",
  share: 0, other_count: 0, link: false, unreadable: false, protected: false, tidak_lengkap: false, alasan: null, indeks: null, ...o,
});

/** Folder contoh berisi beberapa file (ukuran dalam GB). */
function folder(nama: string, induk: number, id: number, ...isi: [string, number, Child["category"], boolean?][]): Folder {
  return { nama, induk, anak: isi.map(([n, gb, category, dilindungi], i) => anak(id * 10 + i, n, Math.round(gb * GB), { is_dir: false, files: 1, category, protected: dilindungi ?? false })) };
}

export const FOLDER: Record<number, Folder> = {
  1: {
    nama: "",
    induk: null,
    anak: [
      anak(2, "Proyek Aurora", Math.round(52.4 * GB), { category: "app" }),
      anak(3, "Aplikasi Portabel", Math.round(23.1 * GB), { category: "app" }),
      anak(4, "Arsip Kampus é 📚", Math.round(18.6 * GB), { category: "doc" }),
      anak(5, "Unduhan Lama", Math.round(14.9 * GB), { category: "arsip", tidak_lengkap: true }),
      anak(6, "Video Mentah", Math.round(9.8 * GB), { category: "media" }),
      anak(7, "Foto Liburan", Math.round(5.1 * GB), { category: "media" }),
      anak(8, "Folder dengan nama yang sangat panjang sekali untuk menguji pemotongan di tabel dan petak treemap", Math.round(4.2 * GB), { category: "kode" }),
      anak(9, "Sistem Contoh", Math.round(3.4 * GB), { category: "lainnya", protected: true }),
      anak(10, "Satu File", Math.round(2.6 * GB), { category: "kode" }),
      anak(11, "Ribuan File Kecil", Math.round(1.9 * GB), { category: "app" }),
      anak(12, "Semua Nol", Math.round(1.2 * GB), { category: "doc" }),
      anak(13, "Folder Terkunci", 0, { unreadable: true, alasan: "Akses ditolak", files: 0 }),
      anak(14, "Folder Kosong", 0, { files: 0 }),
      anak(15, "Pintasan ke Data", 0, { link: true, files: 0, mtime: null }),
      ...Array.from({ length: 23 }, (_, i) => anak(200 + i, `log-${i + 1}.txt`, (26 - i) * MB, { is_dir: false, files: 1, category: "lainnya" })),
    ],
  },
  2: {
    nama: "Proyek Aurora",
    induk: 1,
    anak: [
      anak(20, "node_modules", 31 * GB, { category: "app" }),
      anak(21, "rilis.iso", 14 * GB, { is_dir: false, files: 1, category: "arsip" }),
      anak(22, "sumber", 7 * GB, { category: "kode" }),
      anak(23, "catatan.txt", 40 * MB, { is_dir: false, files: 1, category: "doc" }),
    ],
  },
  3: { nama: "Aplikasi Portabel", induk: 1, anak: [anak(30, "alat-contoh.exe", 23 * GB, { is_dir: false, files: 1, category: "app" })]},
  4: folder("Arsip Kampus é 📚", 1, 40, ["skripsi.zip", 11.2, "arsip"], ["jurnal.pdf", 7.4, "doc"]),
  5: folder("Unduhan Lama", 1, 50, ["pemasang-contoh.exe", 9.1, "app"], ["paket.zip", 5.8, "arsip"]),
  52: {
    nama: "Hanya Terkunci",
    induk: 5,
    anak: [anak(520, "tertutup", 0, { unreadable: true, alasan: "Akses ditolak", files: 0 }), anak(521, "separuh terbaca", 0, { tidak_lengkap: true, files: 0 })],
  },
  521: { nama: "separuh terbaca", induk: 52, anak: [anak(5210, "terkunci", 0, { unreadable: true, alasan: "Akses ditolak", files: 0 })] },
  6: folder("Video Mentah", 1, 60, ["rekaman-01.mp4", 6.3, "media"], ["rekaman-02.mp4", 3.5, "media"]),
  7: folder("Foto Liburan", 1, 70, ["album.zip", 3.2, "arsip"], ["panorama.png", 1.9, "media"]),
  8: folder("Folder dengan nama yang sangat panjang sekali untuk menguji pemotongan di tabel dan petak treemap", 1, 80, ["basis-data.db", 4.2, "kode"]),
  9: folder("Sistem Contoh", 1, 90, ["inti.sys", 3.4, "lainnya", true]),
  20: folder("node_modules", 2, 201000, ["paket-contoh.tar", 31, "arsip"]),
  22: folder("sumber", 2, 221000, ["aset.bin", 7, "lainnya"]),
  10: { nama: "Satu File", induk: 1, anak: [anak(100, "cadangan.bin", Math.round(2.6 * GB), { is_dir: false, files: 1, category: "lainnya" })]},
  11: { nama: "Ribuan File Kecil", induk: 1, anak: Array.from({ length: 4321 }, (_, i) => anak(5000 + i, `potongan-${i + 1}.tmp`, 450 * 1024, { is_dir: false, files: 1, category: "lainnya" })) },
  12: { nama: "Semua Nol", induk: 1, anak: [anak(120, "a.lock", 0, { is_dir: false, files: 1 }), anak(121, "b.lock", 0, { is_dir: false, files: 1 })] },
  14: { nama: "Folder Kosong", induk: 1, anak: [] },
};

export function longPath(root: string, seed: number): string {
  const potong = Array.from({ length: 9 }, (_, i) => `Kumpulan Dokumen Sangat Panjang é 📚 Tahap ${seed}-${i}`);
  return `${root}Contoh\\${potong.join("\\")}\\Ringkasan akhir tahun (salinan ${seed}).xlsx`;
}

/** Ekstensi contoh dan jenisnya, seperti klasifikasi backend. */
const JENIS: [string, BigKind][] = [["mp4", "video"], ["zip", "arsip"], ["iso", "imagedisk"], ["exe", "installer"], ["jpg", "gambar"], ["docx", "dokumen"], ["txt", "teks"], ["mp3", "audio"], ["bin", "lainnya"]];

export function bigFilesSample(n: number): BigFile[] {
  return Array.from({ length: n }, (_, i) => {
    const panjang = i % 63 === 0;
    const [ext, kind] = JENIS[i % JENIS.length];
    return {
      root: "C:\\", id: i + 1,
      path: panjang ? longPath("C:\\", i) : `C:\\Contoh\\${NAMA[i % NAMA.length]}\\berkas-${i + 1}.${ext}`,
      size: Math.round((4 * GB) / (1 + i * 0.07)) + 100 * MB, kind: panjang ? "dokumen" : kind, mtime: i % 11 === 0 ? null : 1_797_000_000 - i * 40_000, protected: i % 50 === 3,
    };
  });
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

FOLDER[5].anak.push(anak(52, "Hanya Terkunci", 0, { tidak_lengkap: true, files: 0 }));
