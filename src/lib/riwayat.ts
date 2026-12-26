/** Kata-kata untuk entri Riwayat. Murni. */
import { formatCount } from "./format";
import { namaDanFolder } from "./path";
import type { HistoryKind, HistoryRow, HistoryStatus } from "./types";

export const NAMA_OPERASI: Record<HistoryKind, string> = { recycle: "Hapus ke Recycle Bin", karantina: "Karantina", pindah: "Pindahkan" };

/** Untuk judul "Urungkan …?". */
export const NAMA_URUNG: Record<HistoryKind, string> = { recycle: "penghapusan", karantina: "karantina", pindah: "pemindahan" };

export const NAMA_STATUS: Record<HistoryStatus, string> = {
  berjalan: "Sedang berjalan",
  selesai: "Selesai",
  tidak_selesai: "Tidak selesai",
  diurungkan: "Diurungkan",
  tidak_bisa_diurungkan: "Tidak bisa diurungkan",
};

/** Sebab atau langkah berikutnya untuk status yang butuh penjelasan. */
export function penjelasanStatus(b: HistoryRow): string | null {
  if (b.alasan) return b.alasan;
  if (b.status === "tidak_selesai") return "Lega tertutup atau operasinya terputus di tengah jalan. Buka Detail untuk melihat itemnya; Urungkan mengembalikan yang sempat dipindahkan.";
  if (b.status === "berjalan") return "Operasi ini masih dikerjakan.";
  return null;
}

/** Versi pendek untuk baris daftar; penjelasan lengkap dan langkahnya ada di Detail. */
export function sebabSingkat(b: HistoryRow): string | null {
  if (b.alasan) return b.alasan;
  return b.status === "tidak_selesai" ? "terputus di tengah jalan" : null;
}

/** Ringkasan satu baris: nama item pertama dan jumlah sisanya. */
export function ringkasItem(b: HistoryRow): string {
  const pertama = b.sampel[0];
  if (!pertama) return `${formatCount(b.item_total)} item`;
  const sisa = b.item_total - 1;
  return `${namaDanFolder(pertama.from).nama}${sisa > 0 ? ` dan ${formatCount(sisa)} lainnya` : ""}`;
}
