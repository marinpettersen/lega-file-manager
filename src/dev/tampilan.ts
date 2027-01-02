/**
 * Tiruan `view_children` backend untuk mock dev dan test: tabel berisi semua anak per halaman, petak treemap
 * menggabung anak di bawah 0,5% jadi "Lainnya". Aturannya sama dengan `lega-core::Tree::view_children` (R-7).
 */
import type { Child, SortKey } from "../lib/types";

export interface Permintaan {
  sort: SortKey;
  desc: boolean;
  offset?: number;
  limit?: number;
  pilih?: string;
}

const nilai = (c: Child, k: SortKey) => (k === "name" ? c.name.toLowerCase() : k === "files" ? c.files : k === "mtime" ? (c.mtime ?? -Infinity) : c.size);

export function susunTampilan(anak: Child[], q: Permintaan) {
  const total = anak.reduce((a, c) => a + c.size, 0);
  const urutkan = (sort: SortKey, desc: boolean) =>
    [...anak].sort((a, b) => {
      const [x, y] = [nilai(a, sort), nilai(b, sort)];
      return (x < y ? -1 : x > y ? 1 : 0) * (desc ? -1 : 1) || a.name.toLowerCase().localeCompare(b.name.toLowerCase());
    });
  const urut = urutkan(q.sort, q.desc).map((c, indeks) => ({ ...c, indeks, share: total ? c.size / total : 0 }));
  const posisi = new Map(urut.map((c) => [c.id, c]));
  const kecil = (c: Child) => total > 0 && c.size * 1000 < total * 5;
  const gabung = anak.filter(kecil);
  const peta: Child[] = urutkan("size", true)
    .filter((c) => !kecil(c) || gabung.length === 1)
    .map((c) => ({ ...posisi.get(c.id)!, other_count: kecil(c) ? 1 : 0 }));
  if (gabung.length > 1) {
    const size = gabung.reduce((a, c) => a + c.size, 0);
    peta.push({
      id: null, name: "Lainnya", is_dir: false, size, files: gabung.reduce((a, c) => a + c.files, 0), mtime: null, category: "lainnya",
      share: size / total, other_count: gabung.length, link: false, unreadable: false, protected: false,
      tidak_lengkap: gabung.some((c) => c.tidak_lengkap || c.unreadable), alasan: null, indeks: null,
    });
  }
  const limit = q.limit ?? 200;
  const ketemu = q.pilih === undefined ? -1 : urut.findIndex((c) => c.name === q.pilih);
  const offset = ketemu >= 0 ? Math.floor(ketemu / limit) * limit : (q.offset ?? 0);
  return { total, peta: peta.filter((c) => c.size > 0), items: urut.slice(offset, offset + limit), offset, items_total: urut.length, pilih: ketemu >= 0 ? ketemu : null };
}
