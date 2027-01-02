import { describe, expect, it } from "vitest";
import tokensCss from "../styles/tokens.css?raw";
import appCss from "../styles/app.css?raw";
import { ROW, ROW_TWO_LINES, MENU_ROW } from "../lib/layout";
import { periksaSumber, periksaWarnaToken, TOKEN, tokenDariTema } from "../test/guard";

/** Semua sumber di src (Vite membaca saat test, tanpa fs), kecuali token dan test. Layar baru ikut terpindai otomatis. */
const mentah = import.meta.glob("../**/*.{ts,tsx,css}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const semua: Record<string, string> = Object.fromEntries(
  Object.entries(mentah).filter(([f]) => !f.startsWith("./") && !f.startsWith("../__tests__/") && !f.startsWith("../test/") && f !== "../styles/tokens.css"),
);
const komponen = Object.entries(semua).filter(([f]) => f.startsWith("../components/"));
const kode: Record<string, string> = Object.fromEntries(Object.entries(semua).filter(([f]) => /\.tsx?$/.test(f)));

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
/** Pengecualian bernama (alasan wajib) untuk aturan sudut R-U3. */
const PENGECUALIAN_SUDUT = [
  { file: "../components/Key.tsx", kelas: "rounded-sm", alasan: "sudut dalam keycap 4 px (Figma 'Tombol keyboard')" },
  { file: "../components/Checkbox.tsx", kelas: "rounded-sm", alasan: "kotak centang 16 px bersudut 4 px" },
];

function pelanggaran(file: string, isi: string): string[] {
  return periksaSumber(file, isi).filter((p) => !PENGECUALIAN_SUDUT.some((x) => x.file === file && p === `${file}: sudut ${x.kelas}`));
}

describe("token dan gaya", () => {
  it("ru1_ru2_ru3_seluruh_src_bersih_menurut_penjaga_struktural", () => {
    expect(komponen.length).toBeGreaterThan(5);
    expect(Object.keys(kode).length).toBeGreaterThan(20); // seluruh src, bukan hanya komponen
    expect(PENGECUALIAN_SUDUT.every((p) => p.alasan.length > 10)).toBe(true);
    const salah = Object.entries(semua).flatMap(([f, isi]) => pelanggaran(f, isi));
    expect(salah).toEqual([]);
  });

  it("ru1_ru2_ru3_contoh_pelanggaran_harus_tertangkap_dan_contoh_sah_lolos", () => {
    const harusDitangkap: [string, string][] = [
      // warna di kelas
      ["a.tsx", `<p className="text-white">x</p>`],
      ["a.tsx", `<p className="bg-red-500">x</p>`],
      ["a.tsx", `<p className="shadow-[0_0_4px_red]">x</p>`],
      ["a.tsx", `<p className="from-[red] to-[#fff] via-[red]">x</p>`],
      ["a.tsx", `<p className="decoration-[red] caret-[red] accent-[red] divide-[red] ring-offset-[red]">x</p>`],
      ["a.tsx", `<p className="ring-offset-red-500 divide-blue-500 decoration-red-500">x</p>`],
      ["a.tsx", `<p className="border-[oklab(0.5_0.1_0.1)]">x</p>`],
      ["a.tsx", `const c = "oklab(0.5 0.1 0.1)"; const d = "#fff";`],
      // tebal
      ["a.tsx", `<p style={{fontWeight: 700}}>x</p>`],
      ["a.tsx", `<p className="font-[bold]">x</p>`],
      ["a.tsx", `<p className="font-(--x)">x</p>`],
      ["a.tsx", `<p className="font-[1000]">x</p>`],
      ["a.tsx", `<p className="font-bold">x</p>`],
      ["a.tsx", `<strong>x</strong>`],
      ["a.css", `p { font-weight: bold; }`],
      ["a.css", `p { font-weight: 900; }`],
      // warna di gaya sebaris dan kunci objek
      ["a.tsx", `<p style={{border: "1px solid red"}}>x</p>`],
      ["a.tsx", `<p style={{outline: "2px solid blue"}}>x</p>`],
      ["a.tsx", `<p style={{textDecorationColor: "red"}}>x</p>`],
      ["a.tsx", `<p style={{borderTopColor: "red"}}>x</p>`],
      ["a.tsx", `<p style={{filter: "hue-rotate(40deg)"}}>x</p>`],
      ["a.tsx", `<p style={{color: "var(--text)"}}>x</p>`],
      ["a.tsx", `const gaya = { boxShadow: "0 0 4px red" };`],
      ["a.tsx", `<p style="color: red">x</p>`],
      ["a.tsx", `const g = {height: 4}; <p style={g}>x</p>`],
      // warna bernama di CSS selain token
      ["a.css", `p { color: red; }`],
      ["a.css", `p { background: linear-gradient(white, orange); }`],
      ["a.css", `p { border: 1px solid rebeccapurple; }`],
      // jarak dan ukuran
      ["a.tsx", `<p className="p-[0.3rem]">x</p>`],
      ["a.tsx", `<p style={{padding: 6}}>x</p>`],
      ["a.tsx", `<p className="text-[16px]">x</p>`],
      ["a.tsx", `<p className="w-[13px]">x</p>`],
      ["a.tsx", `<p className="gap-1.5 px-1.5 mt-0.5">x</p>`],
      ["a.tsx", `<p className="[margin:3px]">x</p>`],
      ["a.tsx", `<p className="rounded-md">x</p>`],
      ["a.tsx", `<p className="text-lg uppercase">x</p>`],
    ];
    for (const [f, isi] of harusDitangkap) expect(periksaSumber(f, isi).length, isi).toBeGreaterThan(0);
    const sah: [string, string][] = [
      ["a.tsx", `<p className="bg-card text-sec border border-line rounded-card w-[420px] max-w-[calc(100%-48px)] z-[60] gap-2 px-4 shadow-pop ring-inset ring-1 outline-offset-2">x</p>`],
      ["a.tsx", `<p style={{ position: "absolute", top: 0, width: "100%", height: rowHeight, transform: \`translateY(\${y}px)\` }}>x</p>`],
      ["a.tsx", `<p className="hover:bg-raised focus-visible:outline-accent text-title font-semibold text-neg">x</p>`],
      ["a.css", `p { color: var(--text); background: color-mix(in srgb, var(--accent) 30%, transparent); font-weight: 600; }`],
    ];
    for (const [f, isi] of sah) expect(periksaSumber(f, isi), isi).toEqual([]);
  });

  it("ru1_ac22_palet_bawaan_tailwind_dimatikan", () => {
    expect(appCss).toMatch(/--color-\*:\s*initial/);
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
    expect(tokensCss).toMatch(/--line:\s*color-mix\(in srgb,\s*var\(--text\)\s*10%,\s*transparent\)/);
  });

  it("ru1_tanpa_amber_dan_tanpa_token_peringatan", () => {
    const t = token();
    // Pemilik menolak amber/oranye-cokelat di UI: token `warn` tidak boleh ada, dan tidak boleh kembali lewat nama lain.
    expect(Object.keys(t).filter((n) => /warn|amber|orange|yellow|gold|brown|caution/.test(n))).toEqual([]);
    expect(tokensCss).not.toMatch(/--(warn|amber|orange|yellow)/);
    expect(appCss).not.toMatch(/--color-(warn|amber|orange|yellow)/);
    // Setiap warna di tokens.css, apa pun sintaksnya, di luar rentang rona amber/oranye-cokelat.
    expect(periksaWarnaToken(tokensCss)).toEqual([]);
    // Dan tidak ada kata/kelas amber di sumber mana pun.
    const sumber = Object.entries(semua).filter(([, x]) => /(?<![\w.-])(warn|amber|orange)(?![\w-])|-(warn|amber|orange)\b/.test(x.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, ""))).map(([f]) => f);
    expect(sumber).toEqual([]);
  });

  it("ru1_warna_amber_dan_oranye_cokelat_tertangkap_apa_pun_sintaksnya_rona_lain_boleh", () => {
    const tema = (isi: string) => `:root { --neg: #dc2626; --pos: #16a34a; --x: ${isi}; }`;
    const ditolak = [
      "#b45309", "#f80", "#b45309cc", "#8b6f5c", "rgb(245, 158, 11)", "rgba(180 83 9 / 0.5)", "hsl(30 90% 45%)", "hsla(40, 80%, 50%, 1)",
      "light-dark(#2563eb, #f59e0b)", "orange", "goldenrod", "oklch(0.7 0.15 60)", "hwb(30 0% 0%)", "color(srgb 0.9 0.5 0)", "rgb(from var(--neg) r 150 b)",
      "color-mix(in srgb, var(--neg) 50%, var(--pos))", "color-mix(in srgb, #dc2626, #ffff00)", "0 0 4px #f59e0b",
    ];
    for (const v of ditolak) expect(periksaWarnaToken(tema(v)), v).not.toEqual([]);
    expect(periksaWarnaToken(`:root { --attention: #b45309; }`)).not.toEqual([]);
    const boleh = [
      "#7c3aed", "#0d9488", "#db2777", "#64748b", "#65a30d", "#0891b2", "#f5f0e8", "light-dark(#7c3aed, #a78bfa)", "rgb(13, 148, 136)", "hsl(280 60% 50%)",
      "color-mix(in srgb, var(--neg) 30%, transparent)", "0 8px 24px color-mix(in srgb, var(--neg) 14%, transparent)", "transparent",
    ];
    for (const v of boleh) expect(periksaWarnaToken(tema(v)), v).toEqual([]);
  });

  it("ru1_menambah_token_cukup_di_tema_penjaga_mengikutinya", () => {
    expect(tokenDariTema(`@theme inline { --color-*: initial; --color-bg: var(--bg); --color-cat-1: var(--cat-1); }`)).toEqual(["bg", "cat-1"]);
    expect(TOKEN).toEqual(tokenDariTema(appCss));
    for (const nama of TOKEN) expect(tokensCss, nama).toMatch(new RegExp(`--${nama}:`));
  });

  it("ru1_ru2_ru3_cara_sah_lolos_dan_pelanggaran_lewat_cara_yang_sama_tertangkap", () => {
    const sah = [
      `<p className="border-t-2 border-b-2 border-t-line border-x-4 divide-y-2 ring-offset-card">x</p>`,
      `largeFiles({ filter: pilihan })`,
      `largeFiles({ filter })`,
      `largeFiles({ filter: "video" })`,
      `interface Q { filter: string; color: string }`,
      `const k = { label, color: "bg-accent" };`,
      `<p className="grid-cols-[1fr_120px_96px] grid-rows-[auto_minmax(0,1fr)] max-h-[60vh]">x</p>`,
      `<p className="data-[state=open]:bg-raised aria-[selected=true]:text-text group-data-[state=open]:block">x</p>`,
      `<path fill="none" stroke="currentColor" />`,
      `<p style={dibuka ? { height: tinggi } : undefined}>x</p>`,
      `el.style.height = "40px"; el.style.transform = t;`,
    ];
    for (const isi of sah) expect(periksaSumber("a.tsx", isi), isi).toEqual([]);
    const salah = [
      `<p className="border-t-red-500">x</p>`,
      `<p className="border-t-[red]">x</p>`,
      `<p style={{ color: "red" }}>x</p>`,
      `<p style={{ filter: nilai }}>x</p>`,
      `const gaya: CSSProperties = { color: "red" };`,
      `const gaya: React.CSSProperties = { filter: nilai };`,
      `const gaya = { color: warna } as CSSProperties;`,
      `const gaya = { color: "#f00" };`,
      `const gaya = { background: "var(--neg)" };`,
      `const gaya = { filter: "hue-rotate(40deg)" };`,
      `<p className="grid-cols-[1fr_13px]">x</p>`,
      `<p className="data-[state=open]:text-red-500">x</p>`,
      `<p className="aria-[selected=true]:p-[3px]">x</p>`,
      `<text fontWeight="700">x</text>`,
      `<text fontSize={17}>x</text>`,
      `<stop stopColor="red" />`,
      `<rect fill="red" />`,
      `<rect fill={"#fff"} />`,
      `<Ikon color="orange" />`,
      `el.style.color = "red";`,
      `el.style.fontWeight = "700";`,
      `el.style.setProperty("color", "red");`,
      `el.style.cssText = "color: red";`,
      `el.setAttribute("style", "color: red");`,
      `<p style={cond ? { color: "red" } : undefined}>x</p>`,
      `<p style={cond ? undefined : { padding: 6 }}>x</p>`,
      `<p style={cond && { fontWeight: 700 }}>x</p>`,
      `<p style={cond ? gaya : undefined}>x</p>`,
    ];
    for (const isi of salah) expect(periksaSumber("a.tsx", isi).length, isi).toBeGreaterThan(0);
  });

  // Di Tailwind v4 `outline-none` menyetel --tw-outline-style: none, jadi `focus-visible:outline-2` pun tidak tergambar.
  it("ru4_tidak_ada_kelas_yang_mematikan_cincin_fokus", () => {
    expect(Object.entries(kode).filter(([, x]) => /(?<![\w-])(?:[a-z-]+:)*outline-(none|hidden|0)(?![\w-])/.test(x)).map(([f]) => f)).toEqual([]);
  });

  it("ru7_tidak_ada_getKey_sebaris_yang_identitasnya_berubah_tiap_render", () => {
    expect(Object.entries(kode).filter(([, x]) => /getKey=\{\s*(\(|function|[a-z]\s*=>)/.test(x)).map(([f]) => f)).toEqual([]);
  });

  it("ru1_tema_mengikuti_pengaturan_windows", () => {
    expect(tokensCss).toMatch(/color-scheme:\s*light dark/);
    expect(tokensCss).not.toMatch(/prefers-color-scheme/);
  });

  it("ru1_ac22_kontras_wcag_aa_dua_tema", () => {
    const t = token();
    // [token teks, permukaan yang memakainya]. muted hanya di sisi/kartu (dan halaman gelap): di tempat lain komponen memakai sec.
    const pasangan: [string, string[]][] = [
      ["text", ["bg", "side", "card", "raised"]],
      ["sec", ["bg", "side", "card", "raised"]],
      ["accent-ink", ["bg", "side", "card", "raised"]],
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
      if (rasio(t.pos[idx], t.card[idx]) < 3) gagal.push(`pos besar ${idx}`);
      // Ikon merah (non-teks) 3:1 di kartu terpilih/permukaan naik.
      if (rasio(t.neg[idx], t.raised[idx]) < 3) gagal.push(`ikon neg di raised ${idx}`);
      for (const p of ["bg", "side", "card", "raised"]) if (rasio(t.accent[idx], t[p][idx]) < 3) gagal.push(`fokus ${p} ${idx}`);
    }
    expect(gagal).toEqual([]);
  });

  it("ru2_skala_tipografi_dan_mono_hanya_untuk_angka", () => {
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
    expect(appCss).toMatch(/\bth\b[^{]*\{[^}]*font-weight:\s*(400|500|600)/);
    expect(appCss).toMatch(/\b(b|strong)\b[^{]*\{[^}]*font-weight:\s*(500|600)/);
    const boleh = ["../components/Num.tsx", "../components/Key.tsx", "../components/TextContent.tsx"];
    const mono = Object.entries(kode).filter(([f, x]) => /\bfont-mono\b/.test(x) && !boleh.includes(f)).map(([f]) => f);
    expect(mono).toEqual([]);
  });

  it("ru3_baris_40_52_menu_36_dan_sudut_8_12_16", () => {
    expect([ROW, ROW_TWO_LINES, MENU_ROW]).toEqual([40, 52, 36]);
    expect(appCss).toMatch(/--radius-control:\s*8px/);
    expect(appCss).toMatch(/--radius-card:\s*12px/);
    expect(appCss).toMatch(/--radius-dialog:\s*16px/);
  });

  it("ru4_r29_merah_penuh_hanya_di_tombol_dialog_dan_merah_hanya_untuk_hapus", () => {
    const penuh = Object.entries(kode).filter(([, x]) => /\bbg-neg(?![\w/-])/.test(x)).map(([f]) => f);
    expect(penuh).toEqual(["../components/Button.tsx"]);
    // Token merah (neg) hanya di tombol hapus, ikon dialog hapus, dan ikon sampah "Kosongkan"; galat memakai teks netral.
    const merah = Object.entries(kode).filter(([, x]) => /(?<![\w-])(?:[a-z0-9-]+:)*[a-z]+-(on-)?neg(?![\w-])/.test(x)).map(([f]) => f).sort();
    expect(merah).toEqual(["../components/Button.tsx", "../components/ConfirmDialog.tsx", "../components/Sidebar.tsx"]);
    expect(TOKEN).not.toContain("warn");
  });
});
