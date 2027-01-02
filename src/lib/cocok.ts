/**
 * Menyorot kata kunci di nama dan entri arsip (R-20, R-37). Penyamaan mengikuti `normalize` di backend: tanpa aksen untuk
 * aksara Latin, Yunani, dan Sirilik, tanpa membedakan huruf besar kecil.
 */
import { karakter } from "./format";

const BERAKSEN = /[A-Za-z\u00C0-\u024F\u1E00-\u1EFF\u0370-\u03FF\u1F00-\u1FFF\u0400-\u052F]/;

export function normalisasi(teks: string): string {
  let hasil = "";
  let buang = false;
  for (const c of teks.normalize("NFD")) {
    if (/\p{M}/u.test(c)) {
      if (!buang) hasil += c;
    } else {
      buang = BERAKSEN.test(c);
      hasil += c.toLowerCase();
    }
  }
  return hasil.normalize("NFC");
}

/** Rentang [awal, akhir) di `teks` asli (posisi UTF-16) tempat `kw` muncul. */
export function rentangCocok(teks: string, kw: string): [number, number][] {
  const cari = normalisasi(kw.trim());
  if (!cari) return [];
  // Tiap grapheme asli dinormalkan sendiri, dengan catatan posisi asalnya.
  let norm = "";
  const asal: [number, number][] = [];
  let posisi = 0;
  for (const g of karakter(teks)) {
    const n = normalisasi(g);
    for (let i = 0; i < n.length; i++) asal.push([posisi, posisi + g.length]);
    norm += n;
    posisi += g.length;
  }
  const hasil: [number, number][] = [];
  for (let i = norm.indexOf(cari); i >= 0; i = norm.indexOf(cari, i + cari.length)) {
    hasil.push([asal[i][0], asal[i + cari.length - 1][1]]);
  }
  return hasil;
}
