/**
 * Penjaga gaya (R-U1 sampai R-U4) sebagai aturan STRUKTURAL, bukan daftar hitam:
 *  - warna di kelas hanya token; semua nilai sembarang (`x-[...]`, `x-(--...)`, `[prop:val]`) dilarang kecuali untuk
 *    utilitas tata letak bernama dengan nilai px kelipatan 4, persen, atau calc dari itu;
 *  - gaya sebaris hanya untuk properti bernama (posisi dan ukuran hasil hitung), tidak pernah warna, tebal, atau jarak;
 *  - kunci properti CSS (warna, tebal, jarak, bayangan, filter, ...) tidak boleh muncul di objek kode;
 *  - CSS di luar token: tidak ada warna bernama atau literal, tebal paling 600.
 * Dipakai oleh `tokens.test.ts` untuk seluruh src dan untuk contoh pelanggaran yang harus tertangkap.
 */

export const TOKEN = ["bg", "side", "card", "raised", "line", "text", "sec", "muted", "accent", "on-accent", "accent-ink", "pos", "pos-ink", "neg", "on-neg", "scrim"];

const WARNA_BERNAMA = [
  "aliceblue", "antiquewhite", "aqua", "aquamarine", "azure", "beige", "bisque", "black", "blanchedalmond", "blue", "blueviolet", "brown", "burlywood", "cadetblue",
  "chartreuse", "chocolate", "coral", "cornflowerblue", "cornsilk", "crimson", "cyan", "darkblue", "darkcyan", "darkgoldenrod", "darkgray", "darkgreen", "darkgrey",
  "darkkhaki", "darkmagenta", "darkolivegreen", "darkorange", "darkorchid", "darkred", "darksalmon", "darkseagreen", "darkslateblue", "darkslategray", "darkturquoise",
  "darkviolet", "deeppink", "deepskyblue", "dimgray", "dodgerblue", "firebrick", "floralwhite", "forestgreen", "fuchsia", "gainsboro", "ghostwhite", "gold", "goldenrod",
  "gray", "green", "greenyellow", "grey", "honeydew", "hotpink", "indianred", "indigo", "ivory", "khaki", "lavender", "lavenderblush", "lawngreen", "lemonchiffon",
  "lightblue", "lightcoral", "lightcyan", "lightgoldenrodyellow", "lightgray", "lightgreen", "lightgrey", "lightpink", "lightsalmon", "lightseagreen", "lightskyblue",
  "lightslategray", "lightsteelblue", "lightyellow", "lime", "limegreen", "linen", "magenta", "maroon", "mediumaquamarine", "mediumblue", "mediumorchid", "mediumpurple",
  "mediumseagreen", "mediumslateblue", "mediumspringgreen", "mediumturquoise", "mediumvioletred", "midnightblue", "mintcream", "mistyrose", "moccasin", "navajowhite",
  "navy", "oldlace", "olive", "olivedrab", "orange", "orangered", "orchid", "palegoldenrod", "palegreen", "paleturquoise", "palevioletred", "papayawhip", "peachpuff",
  "peru", "pink", "plum", "powderblue", "purple", "rebeccapurple", "red", "rosybrown", "royalblue", "saddlebrown", "salmon", "sandybrown", "seagreen", "seashell",
  "sienna", "silver", "skyblue", "slateblue", "slategray", "snow", "springgreen", "steelblue", "tan", "teal", "thistle", "tomato", "turquoise", "violet", "wheat", "white",
  "whitesmoke", "yellow", "yellowgreen",
];

/** Utilitas tata letak yang boleh memakai nilai sembarang. */
const TATA_LETAK = ["w", "h", "min-w", "min-h", "max-w", "max-h", "size", "top", "left", "right", "bottom", "inset", "inset-x", "inset-y", "z", "basis", "grid-cols", "grid-rows", "translate-x", "translate-y"];

/** Properti gaya sebaris yang boleh: posisi dan ukuran hasil hitung (mis. jendela virtual, lebar bilah). */
export const GAYA_SEBARIS_BOLEH = ["position", "top", "left", "right", "bottom", "width", "height", "minWidth", "minHeight", "maxWidth", "maxHeight", "transform", "display", "gridTemplateColumns"];

const SPASI = "p|px|py|pt|pb|pl|pr|ps|pe|m|mx|my|mt|mb|ml|mr|ms|me|gap|gap-x|gap-y|space-x|space-y|size|w|h|min-w|min-h|max-w|max-h|top|right|bottom|left|inset|inset-x|inset-y|translate-x|translate-y|basis";

const STRUKTUR: Record<string, RegExp> = {
  bg: /^(none|fixed|local|scroll|clip|origin|repeat|no|cover|contain|center|top|bottom|left|right)\b/,
  text: /^(left|center|right|justify|start|end|wrap|nowrap|balance|pretty|ellipsis|clip|title|panel|body|small|meta)$/,
  border: /^(t|b|l|r|x|y|s|e|solid|dashed|dotted|double|hidden|none|collapse|separate|spacing)$/,
  ring: /^(inset|offset-\d+)$/,
  outline: /^(none|hidden|offset-\d+|solid|dashed|dotted|double)$/,
  fill: /^none$/,
  stroke: /^none$/,
  divide: /^(x|y|solid|dashed)$/,
  shadow: /^(pop|none)$/,
  decoration: /^(solid|double|dotted|dashed|wavy|auto|from-font)$/,
  placeholder: /^$/,
  caret: /^$/,
  accent: /^auto$/,
  from: /^$/,
  via: /^$/,
  to: /^$/,
};

const kelas = (isi: string, awalan: string) => {
  const re = new RegExp(`(?<![\\w-])((?:[a-z0-9-]+:)*!?${awalan})-([a-z][a-z0-9-]*)(?:/\\d+)?(?![\\w[-])`, "g");
  return Array.from(isi.matchAll(re), (m) => ({ kelas: m[0], nilai: m[2] }));
};

/** Kelas warna yang bukan token: `text-white`, `bg-red-500`, `ring-offset-red-500`, dst. */
export function kelasWarnaBukanToken(isi: string): string[] {
  const out: string[] = [];
  for (const [awalan, boleh] of Object.entries(STRUKTUR)) {
    for (const { kelas: k, nilai } of kelas(isi, awalan)) {
      if (TOKEN.includes(nilai) || ["transparent", "current", "inherit"].includes(nilai) || boleh.test(nilai)) continue;
      out.push(k);
    }
  }
  return out;
}

function nilaiSembarangBoleh(nilai: string): boolean {
  const px = (s: string) => {
    const n = Number(s);
    return n % 4 === 0 || n === 1 || n === 2;
  };
  if (/^\d+$/.test(nilai)) return true; // z-[60]
  if (/^\d+(\.\d+)?px$/.test(nilai)) return px(nilai.slice(0, -2));
  if (/^\d+%$/.test(nilai)) return true;
  const calc = /^calc\((.*)\)$/.exec(nilai);
  if (calc) return calc[1].split(/[-+*/]/).every((p) => /^\d+%$/.test(p) || (/^\d+px$/.test(p) && px(p.slice(0, -2))));
  return false;
}

function hapusKomentar(isi: string): string {
  return isi.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:])\/\/[^\n]*/g, "$1");
}

/** Semua pelanggaran gaya pada satu berkas sumber (ts, tsx, atau css). Kosong = bersih. */
export function periksaSumber(file: string, isi: string): string[] {
  const salah: string[] = [];
  const css = /\.css$/.test(file);
  const kode = hapusKomentar(isi);
  const catat = (apa: string) => salah.push(`${file}: ${apa}`);

  // 1. Warna literal di mana pun.
  for (const m of kode.matchAll(/#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|device-cmyk)\(/g)) catat(`warna literal ${m[0]}`);
  for (const m of kode.matchAll(/color-mix\([^)]*\)/g)) if (!/var\(--/.test(m[0]) || /#|\b(?:white|black|red|blue|green)\b/.test(m[0].replace(/var\(--[a-z-]+\)/g, ""))) catat(`color-mix tanpa token ${m[0]}`);

  if (css) {
    // 2. CSS: nilai warna hanya var(--token), color-mix dengan token, transparent, currentColor, inherit, initial; tebal paling 600.
    for (const m of kode.matchAll(/([a-z-]+)\s*:\s*([^;{}]+)/g)) {
      const prop = m[1];
      const nilai = m[2].replace(/var\(--[a-z-]+\)/g, "").replace(/color-mix\([^)]*\)/g, "");
      for (const kata of nilai.toLowerCase().match(/[a-z]+/g) ?? []) if (WARNA_BERNAMA.includes(kata)) catat(`warna bernama "${kata}" di ${prop}`);
      if (prop === "font-weight" && (/\b(bold|bolder)\b/.test(nilai) || Number(nilai.trim()) > 600)) catat(`tebal ${nilai.trim()}`);
    }
    return salah;
  }

  // 3. Kelas Tailwind (hanya berkas kode).
  for (const k of kelasWarnaBukanToken(kode)) catat(`kelas warna bukan token ${k}`);
  for (const m of kode.matchAll(/(?<![\w-])((?:[a-z0-9-]+:)*)!?(-?)([a-z]+(?:-[a-z]+)*)-\[([^\]]*)\]/g)) {
    const util = m[3];
    if (!(TATA_LETAK.includes(util) && nilaiSembarangBoleh(m[4]))) catat(`nilai sembarang ${m[0]}`);
  }
  for (const m of kode.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*[a-z]+(?:-[a-z]+)*-\(--[^)]*\)/g)) catat(`variabel CSS di kelas ${m[0]}`);
  for (const m of kode.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*\[[a-z-]+:[^\s\]]+\]/g)) catat(`properti sembarang ${m[0]}`);
  for (const m of kode.matchAll(/\bfont-(bold|extrabold|black|heavy|thin|extralight|light)\b/g)) catat(`tebal ${m[0]}`);
  for (const m of kode.matchAll(/\b(uppercase|capitalize|lowercase)\b|text-transform:\s*(uppercase|capitalize)/g)) catat(`huruf kapital paksa ${m[0]}`);
  for (const m of kode.matchAll(/<(b|strong)[\s>]/g)) catat(`tag tebal bawaan ${m[0]}`);
  // Spasi: langkah desimal dilarang.
  for (const m of kode.matchAll(new RegExp(`(?<![\\w-])(?:[a-z0-9-]+:)*-?(?:${SPASI})-(\\d+\\.\\d+)(?![\\w./-])`, "g"))) catat(`langkah desimal ${m[0]}`);
  // Sudut: control, card, dialog, full, none (+ pengecualian dicek pemanggil).
  for (const m of kode.matchAll(/(?<![\w-])((?:[a-z0-9-]+:)*rounded(?:-(?:t|b|l|r|s|e|tl|tr|bl|br|ss|se|es|ee))?)(?:-([a-z0-9[\]./%-]+))?(?![\w-])/g)) {
    if (m[2] && ["control", "card", "dialog", "full", "none"].includes(m[2])) continue;
    catat(`sudut ${m[0].replace(/^.*:/, "")}`);
  }
  for (const m of kode.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*text-(xs|sm|base|lg|xl|[2-9]xl)(?![\w-])/g)) catat(`ukuran huruf ${m[0]}`);

  // 4. Gaya sebaris: hanya properti bernama; angka literal kelipatan 4.
  if (/\bstyle="/.test(kode)) catat("atribut style berupa string");
  for (const m of kode.matchAll(/style=\{([A-Za-z_][\w.]*)\}/g)) catat(`style dari variabel ${m[1]} (pakai objek literal agar properti bisa diperiksa)`);
  for (const m of kode.matchAll(/style=\{\{([\s\S]*?)\}\}/g)) {
    for (const p of m[1].matchAll(/(?:^|,)\s*([A-Za-z]+)\s*:\s*([^,]*)/g)) {
      if (!GAYA_SEBARIS_BOLEH.includes(p[1])) catat(`gaya sebaris ${p[1]}`);
      else if (/^-?\d+(\.\d+)?$/.test(p[2].trim()) && Number(p[2]) % 4 !== 0) catat(`gaya sebaris ${p[1]}: ${p[2].trim()} bukan kelipatan 4`);
    }
  }
  // Kunci properti CSS di objek mana pun (mis. `const gaya = { color: ... }`) dan SVG berwarna.
  for (const m of kode.matchAll(/(?<![\w.])(fontWeight|fontSize|fontFamily|color|backgroundColor|background|border[A-Za-z]*|outline[A-Za-z]*|padding[A-Za-z]*|margin[A-Za-z]*|filter|backdropFilter|boxShadow|textShadow|textDecoration[A-Za-z]*|opacity|fill|stroke|caretColor|accentColor|letterSpacing|lineHeight)\s*:/g)) catat(`properti CSS ${m[1]} di objek`);
  for (const m of kode.matchAll(/\b(fill|stroke|color)=["{](?!currentColor)[^}\s>]*/g)) catat(`atribut ${m[0]}`);
  return salah;
}
