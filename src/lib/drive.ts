/** Teks dan angka turunan untuk satu drive (SPEC R-1, R-31a, R-U5). Murni, tanpa React. */
import { bytesOrNA, countOrNA, formatBytes, NA } from "./format";
import type { DriveDto } from "./types";

const NAMA_JENIS: Record<NonNullable<DriveDto["kind"]>, string> = {
  Lokal: "Lokal",
  Removable: "Removable",
  Jaringan: "Jaringan",
  Lainnya: "Drive",
};

/** Huruf drive: `C:\` -> `C:`. */
export const driveLetter = (d: Pick<DriveDto, "root">): string => d.root.replace(/\\+$/, "");

/** `Data (D:)`. Bila label kosong dipakai nama jenis, dan "Drive" bila jenis pun tidak diketahui. */
export function driveTitle(d: DriveDto): string {
  const nama = d.label?.trim() || (d.kind ? NAMA_JENIS[d.kind] : "Drive");
  return `${nama} (${driveLetter(d)})`;
}

/** Pecahan terpakai 0..1, atau null bila total atau ruang kosong tidak diketahui. */
export function usedFraction(d: DriveDto): number | null {
  if (d.status !== "siap" || d.total == null || d.free == null || d.total <= 0) return null;
  return Math.min(1, Math.max(0, (d.total - d.free) / d.total));
}

/** Ruang kosong kurang dari 15%: kartu menulis "Hampir penuh" dan bilah memakai netral terkuat (bukan hanya warna). */
export function isLowSpace(d: DriveDto): boolean {
  const u = usedFraction(d);
  return u !== null && u > 0.85;
}

export interface DriveFree {
  free: string;
  total: string;
}

/** Angka ruang kosong dan total; "Tidak tersedia" bila salah satunya tidak diketahui. */
export function driveFree(d: DriveDto): DriveFree {
  if (d.status !== "siap") return { free: NA, total: NA };
  return { free: bytesOrNA(d.free), total: bytesOrNA(d.total) };
}

export type RecycleView =
  | { jenis: "tanpa" } // drive tanpa Recycle Bin: R-32 memakai karantina
  | { jenis: "mati" } // Windows menghapus permanen: Lega menolak menghapus ke sini
  | { jenis: "tidak_tersedia" } // gagal dibaca (query_failed): angkanya tidak bisa dipercaya
  | { jenis: "ada"; ukuran: string; item: string; kosong: boolean; bytes: number; items: number };

/** Keadaan Recycle Bin drive; null bila drive belum siap. `query_failed` tidak pernah menjadi 0. */
export function recycleView(d: DriveDto): RecycleView | null {
  if (d.status !== "siap" || !d.recycle) return null;
  const r = d.recycle;
  if (!r.supported) return { jenis: "tanpa" };
  if (r.query_failed) return { jenis: "tidak_tersedia" };
  if (r.nuke_on_delete) return { jenis: "mati" };
  return { jenis: "ada", ukuran: formatBytes(r.size), item: `${countOrNA(r.items)} item`, kosong: r.items === 0, bytes: r.size, items: r.items };
}

/** Satu baris teks Recycle Bin untuk sisi kiri. */
export function recycleText(d: DriveDto): string | null {
  const v = recycleView(d);
  if (!v) return null;
  switch (v.jenis) {
    case "tanpa":
      return "Tanpa Recycle Bin";
    case "mati":
      return "Recycle Bin tidak dipakai";
    case "tidak_tersedia":
      return `Recycle Bin: ${NA}`;
    case "ada":
      return v.kosong ? "Recycle Bin kosong" : `Recycle Bin ${v.ukuran} · ${v.item}`;
  }
}
