/**
 * Memendekkan path salinan tanpa menyembunyikan yang membedakannya (R-U3, AC-21). Potongan folder yang sama di semua
 * salinan diganti "…"; potongan yang berbeda dan nama filenya tetap terlihat.
 */
import { midTruncate } from "./format";

export interface Beda {
  /** Jumlah potongan folder yang sama di awal dan di akhir semua path. */
  awal: number;
  akhir: number;
}

export function bedaPath(paths: string[]): Beda {
  if (paths.length < 2) return { awal: 0, akhir: 0 };
  const pecah = paths.map((p) => p.split("\\"));
  const pendek = Math.min(...pecah.map((p) => p.length));
  let awal = 0;
  while (awal < pendek - 1 && pecah.every((p) => p[awal] === pecah[0][awal])) awal++;
  let akhir = 0;
  while (akhir < pendek - 1 - awal && pecah.every((p) => p[p.length - 1 - akhir] === pecah[0][pecah[0].length - 1 - akhir])) akhir++;
  return { awal, akhir };
}

export function potongBeda(path: string, b: Beda, max: number): string {
  if (path.length <= max) return path;
  const p = path.split("\\");
  const tengah = p.slice(b.awal, p.length - b.akhir).join("\\");
  if (!tengah || (b.awal === 0 && b.akhir === 0)) return midTruncate(path, max);
  const nama = p[p.length - 1];
  const kepala = b.awal > 0 ? `${p[0]}\\${b.awal > 1 ? "…\\" : ""}` : "";
  // Bila salinannya hanya beda nama, nama itu sudah ada di `tengah`.
  const ekor = b.akhir > 0 ? `\\${b.akhir > 1 ? "…\\" : ""}${nama}` : "";
  const sisa = max - kepala.length - ekor.length;
  return kepala + midTruncate(tengah, Math.max(sisa, 16)) + ekor;
}
