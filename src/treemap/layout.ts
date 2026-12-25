import { hierarchy, treemap, treemapSquarify } from "d3-hierarchy";

export interface Petak {
  key: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Simpul {
  key: string;
  size: number;
  anak?: Simpul[];
}

/**
 * Treemap squarified (R-7). Luas petak sebanding dengan ukuran; item berukuran 0 tidak mendapat petak. Celah 2 px antar
 * petak digambar oleh `Treemap` (tiap petak menyusut 1 px), bukan di sini, supaya luas tetap sebanding.
 */
export function layoutTreemap(items: { key: string; size: number }[], w: number, h: number): Petak[] {
  const ada = items.filter((i) => i.size > 0);
  if (ada.length === 0 || w <= 0 || h <= 0) return [];
  const akar = hierarchy<Simpul>({ key: "", size: 0, anak: ada }, (s) => s.anak).sum((s) => (s.anak ? 0 : s.size));
  akar.sort((a, b) => (b.value ?? 0) - (a.value ?? 0));
  const hasil = treemap<Simpul>().tile(treemapSquarify).size([w, h])(akar);
  return (hasil.children ?? []).map((n) => ({ key: n.data.key, x: n.x0, y: n.y0, w: n.x1 - n.x0, h: n.y1 - n.y0 }));
}

/** Kunci petak tujuan tombol panah, Home, atau End; `dari` bila tidak ada petak di arah itu. */
export function tetangga(petak: Petak[], dari: string, tombol: string): string {
  if (tombol === "Home") return petak[0]?.key ?? dari;
  if (tombol === "End") return petak[petak.length - 1]?.key ?? dari;
  const asal = petak.find((p) => p.key === dari);
  if (!asal) return dari;
  const datar = tombol === "ArrowLeft" || tombol === "ArrowRight";
  const maju = tombol === "ArrowRight" || tombol === "ArrowDown";
  let terbaik = dari;
  let skor = Infinity;
  for (const p of petak) {
    if (p.key === dari) continue;
    // Harus seluruhnya di sisi yang dituju.
    const jarak = datar ? (maju ? p.x - (asal.x + asal.w) : asal.x - (p.x + p.w)) : maju ? p.y - (asal.y + asal.h) : asal.y - (p.y + p.h);
    if (jarak < -0.5) continue;
    // Yang beririsan pada sumbu lain diutamakan, lalu yang paling dekat, lalu yang paling atas/kiri.
    const [a0, a1, b0, b1] = datar ? [asal.y, asal.y + asal.h, p.y, p.y + p.h] : [asal.x, asal.x + asal.w, p.x, p.x + p.w];
    const celah = Math.max(0, b0 - a1, a0 - b1) + (Math.min(a1, b1) - Math.max(a0, b0) <= 0.5 ? 1 : 0);
    const s = celah * 1e8 + Math.max(0, jarak) * 1e4 + b0;
    if (s < skor) {
      skor = s;
      terbaik = p.key;
    }
  }
  return terbaik;
}
