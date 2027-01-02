/** Path salinan yang dipendekkan (R-U3, AC-21): tidak boleh ada dua yang terlihat sama. */
import { describe, expect, it } from "vitest";
import { pendekkan } from "../lib/bedaPath";
import { karakter } from "../lib/format";

function acak(benih: number) {
  let x = benih >>> 0 || 1;
  const n = (maks: number) => {
    x ^= x << 13;
    x >>>= 0;
    x ^= x >> 17;
    x ^= x << 5;
    x >>>= 0;
    return x % maks;
  };
  return { n, pilih: <T,>(a: readonly T[]): T => a[n(a.length)] };
}

/** Bagian `a` yang berbeda dari `b`, per grapheme; kosong bila tidak ada. */
function tengah(a: string, b: string): string {
  const x = karakter(a);
  const y = karakter(b);
  let p = 0;
  while (p < x.length && p < y.length && x[p] === y[p]) p++;
  let s = 0;
  while (s < x.length - p && s < y.length - p && x[x.length - 1 - s] === y[y.length - 1 - s]) s++;
  return x.slice(p, x.length - s).join("");
}

function periksa(paths: string[], max: number, label: string) {
  const tampil = pendekkan(paths, max);
  expect(tampil).toHaveLength(paths.length);
  expect(new Set(tampil).size, `${label}: ada dua yang sama\n${tampil.join("\n")}`).toBe(paths.length);
  const pecah = paths.map((p) => p.split("\\"));
  paths.forEach((p, i) => {
    if (tampil[i] === p) return;
    pecah.forEach((q, j) => {
      if (i === j) return;
      const a = pecah[i];
      // Nama file dengan nama file, folder ke-k dengan folder ke-k.
      const beda = tengah(a.at(-1)!, q.at(-1)!);
      expect(tampil[i], `${label}: nama ${p}`).toContain(beda);
      for (let k = 0; k < Math.min(a.length, q.length) - 1; k++) {
        expect(tampil[i], `${label}: folder ${k} dari ${p} lawan ${paths[j]}`).toContain(tengah(a[k], q[k]));
      }
    });
  });
  return tampil;
}

const PANJANG = "Dokumentasi kegiatan 2023 semester pertama gelombang akhir";
const DASAR = ["D:", "Cadangan", PANJANG, "Kumpulan foto yang sudah dipilah dan diberi nama", "Bagian arsip yang panjang sekali untuk uji"];
const HURUF = ["a", "b", "A", "1", "2", " ", "_", "-", ".", "é", "🌋", "👨‍👩‍👧", "𠮷", "…"];

describe("path salinan", () => {
  it("ac21_ru3_dua_tahun_di_tengah_path_panjang_terlihat_berbeda", () => {
    const a = `D:\\Cadangan\\${PANJANG}\\IMG_0001.jpg`;
    const b = a.replace("2023", "2024");
    const t = periksa([a, b], 56, "tahun");
    expect(t[0]).toContain("2023");
    expect(t[1]).toContain("2024");
    for (const x of t) expect(x.endsWith("IMG_0001.jpg")).toBe(true);
    for (const x of t) expect(karakter(x).length).toBeLessThanOrEqual(56);
  });

  it("ac21_beda_hanya_huruf_besar_kecil_dan_pasangan_surogat", () => {
    const x = `D:\\Cadangan\\${PANJANG}\\Kumpulan 🌋 foto\\laporan.pdf`;
    periksa([x, x.replace("kegiatan", "Kegiatan")], 40, "huruf");
    const t = periksa([x, x.replace("🌋", "🌊")], 40, "surogat");
    expect(t.join("")).not.toMatch(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])/);
  });

  it("ac21_path_pendek_tidak_diubah", () => {
    expect(pendekkan(["C:\\a\\x.txt", "C:\\b\\x.txt"], 56)).toEqual(["C:\\a\\x.txt", "C:\\b\\x.txt"]);
  });

  it("ac21_ru3_acak_tidak_pernah_dua_path_tampil_sama_dan_yang_beda_terlihat", () => {
    const r = acak(20261226);
    for (let kasus = 0; kasus < 400; kasus++) {
      const dasar = [...DASAR.slice(0, 2 + r.n(4)), r.pilih(["IMG_0001.jpg", "laporan akhir yang namanya sangat panjang sekali.docx", "x.txt"])];
      const paths = new Set([dasar.join("\\")]);
      const banyak = 2 + r.n(6);
      for (let coba = 0; paths.size < banyak && coba < 60; coba++) {
        const v = [...dasar];
        for (let ubah = 0, n = 1 + r.n(3); ubah < n; ubah++) {
          const k = 1 + r.n(v.length - 1);
          const h = karakter(v[k]);
          const i = r.n(h.length);
          const cara = r.n(6);
          if (cara === 0) h.splice(i, 1, r.pilih(HURUF));
          else if (cara === 1) h.splice(i, 0, r.pilih(HURUF));
          else if (cara === 2 && h.length > 1) h.splice(i, 1);
          else if (cara === 3) h[i] = h[i] === h[i].toUpperCase() ? h[i].toLowerCase() : h[i].toUpperCase();
          else if (cara === 4 && k < v.length - 1) v.splice(k, 0, r.pilih(["lama", "2024", "salinan"]));
          if (cara !== 4 && h.length > 0) v[k] = h.join("");
        }
        paths.add(v.join("\\"));
      }
      periksa([...paths], 24 + r.n(60), `kasus ${kasus}`);
    }
  }, 30_000);

  it("ac21_ru7_lima_ratus_salinan_mirip_tetap_unik_dan_cepat", () => {
    const paths = Array.from({ length: 500 }, (_, i) => `D:\\Cadangan\\${PANJANG}\\Folder ${String(i).padStart(4, "0")}\\IMG_0001.jpg`);
    const mulai = performance.now();
    const t = pendekkan(paths, 56);
    expect(performance.now() - mulai).toBeLessThan(1500);
    expect(new Set(t).size).toBe(500);
    expect(t[123]).toContain("0123");
  });
});
