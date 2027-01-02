/**
 * Memendekkan path salinan dalam satu grup (R-U3, AC-21). Pengguna memilih yang disimpan dari teks ini, jadi:
 * - bagian yang berbeda antar salinan selalu tampil: folder ke-k dibandingkan dengan folder ke-k, nama dengan nama;
 * - tidak pernah ada dua path berbeda yang tampil sama. Bila pemendekan masih bertabrakan, path ditulis utuh.
 * Panjang `max` adalah sasaran: hasilnya boleh lebih panjang bila bedanya banyak, dan kartu ikut meninggi.
 */
import { karakter } from "./format";

/** Folder pembeda sepanjang ini ke bawah ditampilkan utuh. */
const UTUH = 16;
/** Kata di sekitar huruf yang berbeda diikutkan utuh, paling jauh sebanyak ini. */
const KATA = 8;
const PEMISAH = new Set([" ", "_", "-", ".", "(", ")"]);

interface Pecahan {
  /** Grapheme seluruh path. */
  g: string[];
  /** [awal, akhir) tiap potongan di `g`. */
  potongan: [number, number][];
  teks: string[];
}

function pecah(path: string): Pecahan {
  const teks = path.split("\\");
  const g: string[] = [];
  const potongan = teks.map((t, i): [number, number] => {
    if (i > 0) g.push("\\");
    const awal = g.length;
    g.push(...karakter(t));
    return [awal, g.length];
  });
  return { g, potongan, teks };
}

/** Panjang awalan dan akhiran yang sama di semua potongan. */
function sama(semua: string[][]): [number, number] {
  const pendek = Math.min(...semua.map((x) => x.length));
  let p = 0;
  while (p < pendek && semua.every((x) => x[p] === semua[0][p])) p++;
  let s = 0;
  while (s < pendek - p && semua.every((x) => x[x.length - 1 - s] === semua[0][semua[0].length - 1 - s])) s++;
  return [p, s];
}

/** Rentang yang wajib tampil di potongan `kata` bila awalan `p` dan akhiran `s` sama dengan yang lain. */
function jendela(kata: string[], p: number, s: number): [number, number] {
  let a = p;
  let b = kata.length - s;
  // Potongan pendek, atau potongan ini awalan potongan lain ("a" lawan "ab"): tampilkan utuh.
  if (kata.length <= UTUH || b <= a) return [0, kata.length];
  for (let i = 0; i < KATA && a > 0 && !PEMISAH.has(kata[a - 1]); i++) a--;
  for (let i = 0; i < KATA && b < kata.length && !PEMISAH.has(kata[b]); i++) b++;
  return [a, b];
}

function rangkai(g: string[], tanda: Uint8Array): string {
  let hasil = "";
  for (let i = 0; i < g.length; ) {
    if (tanda[i]) {
      hasil += g[i++];
      continue;
    }
    let j = i;
    while (j < g.length && !tanda[j]) j++;
    // "…" sebagai ganti satu huruf tidak menghemat apa pun.
    hasil += j - i === 1 ? g[i] : "…";
    i = j;
  }
  return hasil;
}

/** Menampilkan yang wajib, lalu menambah konteks (nama file, folder di sekitarnya) selama masih muat. */
function susun(x: Pecahan, wajib: [number, number][], max: number): string {
  const n = x.g.length;
  const tanda = new Uint8Array(n);
  let terisi = 0;
  const isi = (i: number) => {
    if (i >= 0 && i < n && !tanda[i]) {
      tanda[i] = 1;
      terisi++;
    }
  };
  const rentang = (a: number, b: number) => {
    for (let i = a; i < b; i++) isi(i);
  };
  for (const [a, b] of wajib) rentang(a, b);
  // Drive dan ekor nama file.
  rentang(0, Math.min(x.potongan[0][1] + 1, n));
  const [awalNama, akhirNama] = x.potongan[x.potongan.length - 1];
  rentang(Math.max(akhirNama - 16, awalNama - 1), akhirNama);
  // Sisa jatah: nama file dulu, lalu melebar dari tiap bagian yang sudah tampil. "…" ikut dihitung.
  const jatah = () => max - 3 - terisi;
  for (let i = akhirNama - 17; i >= awalNama - 1 && jatah() > 0; i--) isi(i);
  for (let tambah = true; tambah && jatah() > 0; ) {
    tambah = false;
    for (let i = n - 1; i >= 0 && jatah() > 0; i--) {
      if (!tanda[i] && tanda[i + 1]) {
        isi(i);
        tambah = true;
      }
    }
    for (let i = 1; i < n && jatah() > 0; i++) {
      if (!tanda[i] && tanda[i - 1]) {
        isi(i);
        i++;
        tambah = true;
      }
    }
  }
  return rangkai(x.g, tanda);
}

/** Teks tampil tiap path, sejajar dengan `paths` (yang satu sama lain berbeda). */
export function pendekkan(paths: string[], max: number): string[] {
  const p = paths.map(pecah);
  if (p.every((x) => x.g.length <= max)) return paths;

  // Beda dihitung sekali per posisi folder, dan sekali untuk nama file.
  const namaSemua = p.map((x) => x.g.slice(...x.potongan[x.potongan.length - 1]));
  const bedaNama = new Set(paths.map((_, i) => p[i].teks[p[i].teks.length - 1])).size > 1;
  const [pn, sn] = sama(namaSemua);
  const terdalam = Math.max(...p.map((x) => x.potongan.length)) - 1;
  const folder = Array.from({ length: terdalam }, (_, k) => {
    const punya = p.filter((x) => k < x.potongan.length - 1);
    // Path yang tidak punya folder ke-k: folder itu sendiri sudah pembeda.
    if (punya.length < p.length) return "semua" as const;
    if (punya.every((x) => x.teks[k] === punya[0].teks[k])) return null;
    return sama(punya.map((x) => x.g.slice(...x.potongan[k])));
  });

  const tampil = p.map((x, i) => {
    if (x.g.length <= max) return paths[i];
    const wajib: [number, number][] = [];
    x.potongan.slice(0, -1).forEach(([a, b], k) => {
      const beda = folder[k];
      if (beda === null) return;
      if (beda === "semua") {
        wajib.push([a, b]);
        return;
      }
      const [dari, sampai] = jendela(x.g.slice(a, b), ...beda);
      wajib.push([a + dari, a + sampai]);
    });
    if (bedaNama) {
      const [a] = x.potongan[x.potongan.length - 1];
      const [dari, sampai] = jendela(namaSemua[i], pn, sn);
      wajib.push([a + dari, a + sampai]);
    }
    return susun(x, wajib, max);
  });

  // Yang masih bertabrakan ditulis utuh; path utuh saling berbeda, jadi ini pasti berakhir.
  for (;;) {
    const jumlah = new Map<string, number>();
    for (const t of tampil) jumlah.set(t, (jumlah.get(t) ?? 0) + 1);
    let berubah = false;
    tampil.forEach((t, i) => {
      if (jumlah.get(t)! > 1 && t !== paths[i]) {
        tampil[i] = paths[i];
        berubah = true;
      }
    });
    if (!berubah) return tampil;
  }
}
