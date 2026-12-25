/**
 * Audit kontras berbasis kelas untuk DOM yang benar-benar dirender: untuk setiap elemen yang memuat teks, tentukan
 * token warna teks (kelas `text-*` terdekat ke atas) dan token permukaan (kelas `bg-*` terdekat ke atas), lalu
 * periksa rasio WCAG AA di terang dan gelap. jsdom tidak punya CSS, jadi yang dibaca adalah nama kelasnya.
 */
import tokensCss from "../styles/tokens.css?raw";

const TEKS = new Set(["text", "sec", "muted", "accent", "accent-ink", "on-accent", "on-neg", "pos", "pos-ink", "neg"]);
const PERMUKAAN = new Set(["bg", "side", "card", "raised", "accent", "neg", "pos", "cat-app", "cat-doc", "cat-media", "cat-arsip", "cat-kode", "cat-lainnya"]);

export function tokenHex(): Record<string, [string, string]> {
  const out: Record<string, [string, string]> = {};
  for (const m of tokensCss.matchAll(/--([a-z-]+):\s*light-dark\(\s*(#[0-9a-fA-F]{6})\s*,\s*(#[0-9a-fA-F]{6})\s*\)/g)) out[m[1]] = [m[2].toLowerCase(), m[3].toLowerCase()];
  return out;
}

const lum = (hex: string) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
};
export const rasio = (a: string, b: string) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};

/** Kelas tanpa varian (hover:, focus:, dst.): hanya keadaan diam yang diaudit di sini. */
const kelasDiam = (el: Element) => (el.getAttribute("class") ?? "").split(/\s+/).filter((k) => k && !k.includes(":"));

function cari(el: Element | null, awalan: string, daftar: Set<string>, alfa: "abaikan" | "lewati"): string | null {
  for (let e = el; e; e = e.parentElement) {
    for (const k of kelasDiam(e)) {
      const m = new RegExp(`^${awalan}-([a-z-]+)(/\\d+)?$`).exec(k);
      if (!m || !daftar.has(m[1])) continue;
      if (m[2] && alfa === "lewati") continue; // permukaan transparan sebagian: pakai permukaan di atasnya
      return m[1];
    }
  }
  return null;
}

export interface Pelanggaran {
  teks: string;
  token: string;
  permukaan: string;
  tema: "terang" | "gelap";
  rasio: number;
  perlu: number;
}

export function auditKontras(wadah: ParentNode = document.body): Pelanggaran[] {
  const t = tokenHex();
  const hasil: Pelanggaran[] = [];
  const semua = Array.from(wadah.querySelectorAll("*"));
  for (const el of semua) {
    const punyaTeks = Array.from(el.childNodes).some((n) => n.nodeType === 3 && (n.textContent ?? "").trim() !== "");
    if (!punyaTeks) continue;
    if (el.closest(".sr-only, [disabled], [aria-disabled='true'], [hidden]")) continue; // tidak terlihat atau nonaktif (dikecualikan WCAG)
    const token = cari(el, "text", TEKS, "abaikan") ?? "text";
    const permukaan = cari(el, "bg", PERMUKAAN, "lewati") ?? "bg";
    const besar = kelasDiam(el).includes("text-title"); // 24 px: teks besar cukup 3:1
    const perlu = besar ? 3 : 4.5;
    for (const idx of [0, 1] as const) {
      const r = rasio(t[token][idx], t[permukaan][idx]);
      if (r < perlu) hasil.push({ teks: (el.textContent ?? "").trim().slice(0, 40), token, permukaan, tema: idx ? "gelap" : "terang", rasio: Math.round(r * 100) / 100, perlu });
    }
  }
  return hasil;
}
