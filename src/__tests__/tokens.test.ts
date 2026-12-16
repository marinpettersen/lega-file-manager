import { describe, expect, it } from "vitest";
import tokensCss from "../styles/tokens.css?raw";
import appCss from "../styles/app.css?raw";
import { ROW, ROW_TWO_LINES, MENU_ROW } from "../lib/layout";

/** Semua file komponen dan layar sebagai teks (Vite membaca saat test, tanpa fs). */
const komponen = import.meta.glob("../components/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const layar = import.meta.glob("../screens/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const semua = { ...komponen, ...layar, "../styles/app.css": appCss };

function token(): Record<string, [string, string]> {
  const out: Record<string, [string, string]> = {};
  for (const m of tokensCss.matchAll(/--([a-z-]+):\s*light-dark\(\s*(#[0-9a-fA-F]{6})\s*,\s*(#[0-9a-fA-F]{6})\s*\)/g)) {
    out[m[1]] = [m[2].toLowerCase(), m[3].toLowerCase()];
  }
  return out;
}
const lum = (hex: string) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
};
const rasio = (a: string, b: string) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};

describe("token dan gaya", () => {
  it("ru1_ac22_tanpa_warna_literal", () => {
    expect(Object.keys(komponen).length).toBeGreaterThan(5);
    const re = /#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(|\boklch\(/;
    const salah = Object.entries(semua).filter(([, isi]) => re.test(isi)).map(([f]) => f);
    expect(salah).toEqual([]);
  });

  it("ru1_nilai_token_sama_dengan_spec_dua_tema", () => {
    const t = token();
    const spec: Record<string, [string, string]> = {
      bg: ["#f5f7fa", "#0b0d14"],
      side: ["#ffffff", "#07080d"],
      card: ["#ffffff", "#11141c"],
      raised: ["#eceff4", "#1a1e28"],
      text: ["#111827", "#eef0f5"],
      sec: ["#4b5565", "#a3a9b8"],
      muted: ["#6b7487", "#7a8296"],
      accent: ["#2563eb", "#3b82f6"],
      pos: ["#16a34a", "#4cc38a"],
      neg: ["#dc2626", "#e5484d"],
    };
    for (const [nama, nilai] of Object.entries(spec)) expect(t[nama], nama).toEqual(nilai);
    // Garis tipis = warna teks 10%.
    expect(tokensCss).toMatch(/--line:\s*color-mix\(in srgb,\s*var\(--text\)\s*10%,\s*transparent\)/);
  });

  it("ru1_tema_mengikuti_pengaturan_windows", () => {
    expect(tokensCss).toMatch(/color-scheme:\s*light dark/);
    // Tema hanya ditentukan lewat color-scheme (mengikuti Windows); atribut data-theme hanya untuk uji manual dan mock.
    expect(tokensCss).not.toMatch(/prefers-color-scheme/);
  });

  it("ru1_ac22_kontras_wcag_aa_dua_tema", () => {
    const t = token();
    // [token teks, permukaan yang memakainya]. muted hanya di sisi/kartu (dan halaman gelap): di tempat lain komponen memakai sec.
    const pasangan: [string, string[]][] = [
      ["text", ["bg", "side", "card", "raised"]],
      ["sec", ["bg", "side", "card", "raised"]],
      ["accent-ink", ["bg", "side", "card", "raised"]],
      ["warn", ["bg", "side", "card"]],
      ["neg", ["side", "card"]],
      ["pos-ink", ["side", "card"]],
    ];
    const gagal: string[] = [];
    for (const idx of [0, 1]) {
      for (const [teks, permukaan] of pasangan) {
        for (const p of permukaan) {
          const r = rasio(t[teks][idx], t[p][idx]);
          if (r < 4.5) gagal.push(`${idx ? "gelap" : "terang"} ${teks} di ${p}: ${r.toFixed(2)}`);
        }
      }
    }
    for (const p of ["side", "card"]) {
      for (const idx of [0, 1]) if (rasio(t.muted[idx], t[p][idx]) < 4.5) gagal.push(`muted di ${p} ${idx}`);
    }
    if (rasio(t.muted[1], t.bg[1]) < 4.5) gagal.push("muted gelap di bg");
    for (const idx of [0, 1]) {
      if (rasio(t["on-accent"][idx], t.accent[idx]) < 4.5) gagal.push(`on-accent ${idx}`);
      if (rasio(t["on-neg"][idx], t.neg[idx]) < 4.5) gagal.push(`on-neg ${idx}`);
      // Angka besar "dibebaskan" memakai pos: cukup 3:1 untuk teks besar.
      if (rasio(t.pos[idx], t.card[idx]) < 3) gagal.push(`pos besar ${idx}`);
      // Cincin fokus (non-teks) 3:1 terhadap semua permukaan.
      for (const p of ["bg", "side", "card", "raised"]) if (rasio(t.accent[idx], t[p][idx]) < 3) gagal.push(`fokus ${p} ${idx}`);
    }
    expect(gagal).toEqual([]);
  });

  it("ru2_skala_tipografi_dan_bobot_maks_600", () => {
    const skala: Record<string, [string, string]> = {
      title: ["24px", "32px"],
      panel: ["16px", "24px"],
      body: ["14px", "20px"],
      small: ["13px", "20px"],
      meta: ["12px", "16px"],
    };
    for (const [nama, [ukuran, tinggi]] of Object.entries(skala)) {
      expect(appCss, nama).toMatch(new RegExp(`--text-${nama}:\\s*${ukuran}`));
      expect(appCss, nama).toMatch(new RegExp(`--text-${nama}--line-height:\\s*${tinggi}`));
    }
    const terlarang = /\bfont-(bold|extrabold|black|heavy|thin|extralight|light)\b|font-\[[0-9]{3}\]|font-weight:\s*(700|800|900)/;
    expect(Object.entries(semua).filter(([, s]) => terlarang.test(s)).map(([f]) => f)).toEqual([]);
    // Plex Mono hanya untuk angka, ukuran, waktu, keycap, isi file teks: lewat komponen Num/Key/TextContent.
    const boleh = ["../components/Num.tsx", "../components/Key.tsx", "../components/TextContent.tsx"];
    const mono = Object.entries({ ...komponen, ...layar }).filter(([f, s]) => /\bfont-mono\b/.test(s) && !boleh.includes(f)).map(([f]) => f);
    expect(mono).toEqual([]);
  });

  it("ru3_jarak_kelipatan_4_baris_40_52_menu_36_tanpa_huruf_kapital", () => {
    expect([ROW, ROW_TWO_LINES, MENU_ROW]).toEqual([40, 52, 36]);
    expect(appCss).toMatch(/--radius-control:\s*8px/);
    expect(appCss).toMatch(/--radius-card:\s*12px/);
    expect(appCss).toMatch(/--radius-dialog:\s*16px/);
    const salah: string[] = [];
    for (const [f, s] of Object.entries(semua)) {
      if (/\b(uppercase|capitalize)\b|text-transform:\s*(uppercase|capitalize)/.test(s)) salah.push(`${f}: huruf kapital paksa`);
      // Nilai px sembarang di kelas Tailwind harus kelipatan 4 (1px/2px untuk garis dan cincin boleh).
      for (const m of s.matchAll(/(?:^|[\s"'`:!-])(?:[a-z]+-)*(?:p|px|py|pt|pb|pl|pr|m|mx|my|mt|mb|ml|mr|gap|gap-x|gap-y|h|w|min-h|min-w|max-h|max-w|top|left|right|bottom|inset|size|space-x|space-y|translate-x|translate-y)-\[(-?\d+(?:\.\d+)?)px\]/g)) {
        const n = Math.abs(Number(m[1]));
        if (n % 4 !== 0 && n !== 1 && n !== 2) salah.push(`${f}: ${m[0].trim()}`);
      }
    }
    expect(salah).toEqual([]);
  });

  it("ru4_r29_merah_penuh_hanya_di_tombol_dialog", () => {
    // Latar merah penuh (bg-neg tanpa /opasitas) hanya boleh dikodekan di Button.tsx, yang membatasinya di dalam dialog.
    const pakai = Object.entries(semua).filter(([, s]) => /\bbg-neg(?![\w/-])/.test(s)).map(([f]) => f);
    expect(pakai).toEqual(["../components/Button.tsx"]);
  });
});
