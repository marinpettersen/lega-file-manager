import { describe, expect, it } from "vitest";
import tokensCss from "../styles/tokens.css?raw";
import appCss from "../styles/app.css?raw";
import { ROW, ROW_TWO_LINES, MENU_ROW } from "../lib/layout";

/** Semua sumber di src (Vite membaca saat test, tanpa fs), kecuali token dan test. Layar baru ikut terpindai otomatis. */
const mentah = import.meta.glob("../**/*.{ts,tsx,css}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const semua: Record<string, string> = Object.fromEntries(
  Object.entries(mentah).filter(([f]) => !f.startsWith("./") && !f.startsWith("../__tests__/") && !f.startsWith("../test/") && f !== "../styles/tokens.css"),
);
const komponen: Record<string, string> = Object.fromEntries(Object.entries(semua).filter(([f]) => f.startsWith("../components/")));
const kode: Record<string, string> = Object.fromEntries(Object.entries(semua).filter(([f]) => /\.tsx?$/.test(f)));

const TOKEN = ["bg", "side", "card", "raised", "line", "text", "sec", "muted", "accent", "on-accent", "accent-ink", "pos", "pos-ink", "neg", "on-neg", "warn", "scrim"];
/** Kelas Tailwind: [varian:]awalan-nilai[/alfa]. */
function kelasDengan(isi: string, awalan: string): { kelas: string; nilai: string }[] {
  const re = new RegExp(`(?<![\\w-])((?:[a-z0-9-]+:)*!?${awalan})-([a-z][a-z0-9-]*)(?:/\\d+)?(?![\\w[-])`, "g");
  return Array.from(isi.matchAll(re), (m) => ({ kelas: m[0], nilai: m[2] }));
}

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
    expect(Object.keys(kode).length).toBeGreaterThan(20); // seluruh src, bukan hanya komponen
    const salah: string[] = [];
    for (const [f, isi] of Object.entries(semua)) {
      // Fungsi dan notasi warna literal (hex, rgb, hsl, hwb, lab, lch, oklab, oklch, color()); color-mix hanya dengan var(--token).
      for (const m of isi.matchAll(/#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|device-cmyk)\(/g)) salah.push(`${f}: ${m[0]}`);
      for (const m of isi.matchAll(/color-mix\([^)]*\)/g)) if (/#|\b(?:white|black|red|blue|green)\b/.test(m[0])) salah.push(`${f}: ${m[0]}`);
      // Gaya sebaris dan atribut SVG yang memberi warna.
      for (const m of isi.matchAll(/\b(color|backgroundColor|background|borderColor|outlineColor|fill|stroke|boxShadow|caretColor|accentColor)\s*:\s*([^,}\n]+)/g)) {
        if (/\.tsx?$/.test(f) && !/var\(--/.test(m[2])) salah.push(`${f}: gaya ${m[1]}: ${m[2].trim()}`);
      }
      if (/\.tsx?$/.test(f)) for (const m of isi.matchAll(/\b(fill|stroke|color)=["{](?!currentColor)[^}\s>]*/g)) salah.push(`${f}: atribut ${m[0]}`);
      // Warna Tailwind selain token: awalan warna diikuti nilai yang bukan token atau kata struktural.
      const STRUKTUR: Record<string, RegExp> = {
        bg: /^(none|fixed|local|scroll|clip|origin|repeat|no|cover|contain|center|top|bottom|left|right)\b/,
        text: /^(left|center|right|justify|start|end|wrap|nowrap|balance|pretty|ellipsis|clip|title|panel|body|small|meta)$/,
        border: /^(t|b|l|r|x|y|s|e|solid|dashed|dotted|double|hidden|none|collapse|separate|spacing)$/,
        ring: /^(inset|offset)\b/,
        outline: /^(none|hidden|offset|solid|dashed|dotted|double)\b/,
        fill: /^(none)$/,
        stroke: /^(none)$/,
        divide: /^(x|y|solid|dashed)\b/,
        shadow: /^(pop|none)$/,
        decoration: /^(solid|double|dotted|dashed|wavy|auto|from)\b/,
        placeholder: /^$/,
        caret: /^$/,
        accent: /^(auto)$/,
        from: /^$/, via: /^$/, to: /^$/,
      };
      for (const [awalan, boleh] of Object.entries(STRUKTUR)) {
        for (const { kelas, nilai } of kelasDengan(isi, awalan)) {
          if (TOKEN.includes(nilai) || ["transparent", "current", "inherit"].includes(nilai) || boleh.test(nilai)) continue;
          if (/\.css$/.test(f) && !kelas.startsWith(awalan)) continue;
          salah.push(`${f}: ${kelas}`);
        }
      }
      // Nilai sembarang pada awalan warna: hanya angka ukuran, bukan warna.
      for (const m of isi.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*(?:bg|fill|stroke|ring|outline|border|text)-\[(?!\d|calc|var\(--(?:bg|side|card|raised|line|text|sec|muted|accent|pos|neg|warn))[^\]]*\]/g)) salah.push(`${f}: ${m[0]}`);
    }
    expect(salah).toEqual([]);
  });

  it("ru1_ac22_palet_bawaan_tailwind_dimatikan_jadi_bg_red_500_tidak_menghasilkan_gaya", () => {
    expect(appCss).toMatch(/--color-\*:\s*initial/);
    // Penjaga yang sama harus menangkap pelanggaran contoh (bukan hanya lolos karena tidak ada contoh).
    const contoh = ["text-white", "bg-red-500", "border-blue-600/50", "ring-slate-300"];
    for (const c of contoh) {
      const [awalan] = c.split("-");
      const ada = kelasDengan(c, awalan).filter((k) => !TOKEN.includes(k.nilai));
      expect(ada.length, c).toBeGreaterThan(0);
    }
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
    const terlarang = /\bfont-(bold|extrabold|black|heavy|thin|extralight|light)\b|font-\[[0-9]{3}\]|font-weight:\s*(700|800|900|bolder)/;
    expect(Object.entries(semua).filter(([, x]) => terlarang.test(x)).map(([f]) => f)).toEqual([]);
    // <b>, <strong> dan <th> memakai tebal bawaan browser (700): dilarang, atau dikunci di CSS dasar.
    expect(Object.entries(kode).filter(([, x]) => /<(b|strong)[\s>]/.test(x)).map(([f]) => f)).toEqual([]);
    expect(appCss).toMatch(/\bth\b[^{]*\{[^}]*font-weight:\s*(400|500|600)/);
    expect(appCss).toMatch(/\b(b|strong)\b[^{]*\{[^}]*font-weight:\s*(500|600)/);
    // Plex Mono hanya untuk angka, ukuran, waktu, keycap, isi file teks: lewat komponen Num/Key/TextContent.
    const boleh = ["../components/Num.tsx", "../components/Key.tsx", "../components/TextContent.tsx"];
    const mono = Object.entries(kode).filter(([f, x]) => /\bfont-mono\b/.test(x) && !boleh.includes(f)).map(([f]) => f);
    expect(mono).toEqual([]);
  });

  it("ru3_jarak_kelipatan_4_baris_40_52_menu_36_sudut_8_12_16_tanpa_huruf_kapital", () => {
    expect([ROW, ROW_TWO_LINES, MENU_ROW]).toEqual([40, 52, 36]);
    expect(appCss).toMatch(/--radius-control:\s*8px/);
    expect(appCss).toMatch(/--radius-card:\s*12px/);
    expect(appCss).toMatch(/--radius-dialog:\s*16px/);
    // Pengecualian bernama (alasan wajib): sudut dalam 4 px pada keycap dan kotak centang 16 px.
    const PENGECUALIAN: { file: string; kelas: string; alasan: string }[] = [
      { file: "../components/Key.tsx", kelas: "rounded-sm", alasan: "sudut dalam keycap 4 px (Figma 'Tombol keyboard')" },
      { file: "../components/Checkbox.tsx", kelas: "rounded-sm", alasan: "kotak centang 16 px bersudut 4 px" },
    ];
    expect(PENGECUALIAN.every((p) => p.alasan.length > 10)).toBe(true);
    const salah: string[] = [];
    const SPASI = "p|px|py|pt|pb|pl|pr|ps|pe|m|mx|my|mt|mb|ml|mr|ms|me|gap|gap-x|gap-y|space-x|space-y|size|w|h|min-w|min-h|max-w|max-h|top|right|bottom|left|inset|inset-x|inset-y|translate-x|translate-y|basis";
    for (const [f, x] of Object.entries(kode)) {
      if (/\b(uppercase|capitalize|lowercase)\b|text-transform:\s*(uppercase|capitalize)/.test(x)) salah.push(`${f}: huruf kapital paksa`);
      // Langkah Tailwind harus bilangan bulat (x4 px): gap-1.5, px-1.5, mt-0.5 melanggar. Pecahan (w-2/5) dan px (p-px) boleh.
      for (const m of x.matchAll(new RegExp(`(?<![\\w-])(?:[a-z0-9-]+:)*-?(?:${SPASI})-(\\d+\\.\\d+)(?![\\w./-])`, "g"))) salah.push(`${f}: langkah desimal ${m[0]}`);
      // Nilai px sembarang di kelas harus kelipatan 4 (1px dan 2px untuk garis dan cincin).
      for (const m of x.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*-?[a-z-]+-\[(-?\d+(?:\.\d+)?)px\]/g)) {
        const n = Math.abs(Number(m[1]));
        if (n % 4 !== 0 && n !== 1 && n !== 2) salah.push(`${f}: ${m[0]}`);
      }
      // Sudut: control 8, card 12, dialog 16, full, none.
      for (const m of x.matchAll(/(?<![\w-])((?:[a-z0-9-]+:)*rounded(?:-(?:t|b|l|r|s|e|tl|tr|bl|br|ss|se|es|ee))?)(?:-([a-z0-9[\]./%-]+))?(?![\w-])/g)) {
        const nilai = m[2];
        if (nilai && ["control", "card", "dialog", "full", "none"].includes(nilai)) continue;
        const kelas = m[0].replace(/^.*:/, "");
        if (PENGECUALIAN.some((p) => p.file === f && p.kelas === kelas)) continue;
        salah.push(`${f}: sudut ${m[0]}`);
      }
      // Ukuran huruf hanya dari skala R-U2.
      for (const m of x.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*text-(xs|sm|base|lg|xl|[2-9]xl)(?![\w-])/g)) salah.push(`${f}: ukuran huruf ${m[0]}`);
    }
    expect(salah).toEqual([]);
  });

  it("ru4_r29_merah_penuh_hanya_di_tombol_dialog_dan_merah_hanya_untuk_hapus", () => {
    // Latar merah penuh hanya boleh dikodekan di Button.tsx, yang membatasinya di dalam dialog.
    const penuh = Object.entries(kode).filter(([, x]) => /\bbg-neg(?![\w/-])/.test(x)).map(([f]) => f);
    expect(penuh).toEqual(["../components/Button.tsx"]);
    // Token merah (neg) hanya di tombol hapus dan ikon dialog hapus; galat dan peringatan memakai warn.
    const merah = Object.entries(kode).filter(([, x]) => /(?<![\w-])(?:[a-z0-9-]+:)*[a-z]+-(on-)?neg(?![\w-])/.test(x)).map(([f]) => f).sort();
    expect(merah).toEqual(["../components/Button.tsx", "../components/ConfirmDialog.tsx"]);
  });
});
