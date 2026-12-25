/**
 * Penjaga gaya (R-U1 sampai R-U4) sebagai aturan STRUKTURAL, bukan daftar hitam:
 *  - warna di kelas hanya token; semua nilai sembarang (`x-[...]`, `x-(--...)`, `[prop:val]`) dilarang kecuali untuk
 *    utilitas tata letak bernama dengan nilai px kelipatan 4, persen, atau calc dari itu;
 *  - gaya sebaris hanya untuk properti bernama (posisi dan ukuran hasil hitung), tidak pernah warna, tebal, atau jarak;
 *  - kunci properti CSS (warna, tebal, jarak, bayangan, filter, ...) tidak boleh muncul di objek kode;
 *  - CSS di luar token: tidak ada warna bernama atau literal, tebal paling 600.
 * Dipakai oleh `tokens.test.ts` untuk seluruh src dan untuk contoh pelanggaran yang harus tertangkap.
 */
import appCss from "../styles/app.css?raw";

/** Token warna yang punya kelas Tailwind: diturunkan dari `@theme` di app.css, jadi token baru cukup ditambah di tema. */
export const tokenDariTema = (css: string): string[] => Array.from(css.matchAll(/--color-([a-z0-9-]+)\s*:/g), (m) => m[1]);
export const TOKEN = tokenDariTema(appCss);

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
  border: /^((t|r|b|l|x|y|s|e)(-\d+)?|solid|dashed|dotted|double|hidden|none|collapse|separate|spacing(-.+)?)$/,
  ring: /^(inset|offset-\d+)$/,
  outline: /^(none|hidden|offset-\d+|solid|dashed|dotted|double)$/,
  fill: /^none$/,
  stroke: /^none$/,
  divide: /^((x|y)(-\d+|-reverse)?|solid|dashed)$/,
  shadow: /^(pop|none)$/,
  decoration: /^(solid|double|dotted|dashed|wavy|auto|from-font)$/,
  placeholder: /^$/,
  caret: /^$/,
  accent: /^auto$/,
  from: /^$/,
  via: /^$/,
  to: /^$/,
};

/** Awalan sisi atau jarak sebelum warna: `border-t-line`, `ring-offset-card`. */
const SISI: Record<string, RegExp> = { border: /^(t|r|b|l|x|y|s|e)-/, divide: /^(x|y)-/, ring: /^offset-/, outline: /^offset-/ };

const kelas = (isi: string, awalan: string) => {
  const re = new RegExp(`(?<![\\w-])((?:[a-z0-9-]+:)*!?${awalan})-([a-z][a-z0-9-]*)(?:/\\d+)?(?![\\w[-])`, "g");
  return Array.from(isi.matchAll(re), (m) => ({ kelas: m[0], nilai: m[2] }));
};

/** Kelas warna yang bukan token: `text-white`, `bg-red-500`, `ring-offset-red-500`, dst. */
export function kelasWarnaBukanToken(isi: string): string[] {
  const out: string[] = [];
  for (const [awalan, boleh] of Object.entries(STRUKTUR)) {
    for (const { kelas: k, nilai } of kelas(isi, awalan)) {
      const warna = SISI[awalan] ? nilai.replace(SISI[awalan], "") : nilai;
      if (TOKEN.includes(warna) || ["transparent", "current", "inherit"].includes(warna) || boleh.test(nilai)) continue;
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
  if (/^\d+(%|vh|vw|dvh|dvw)$/.test(nilai)) return true;
  const calc = /^calc\((.*)\)$/.exec(nilai);
  if (calc) return calc[1].split(/[-+*/]/).every((p) => /^\d+%$/.test(p) || (/^\d+px$/.test(p) && px(p.slice(0, -2))));
  return false;
}

/** Daftar trek kisi: `1fr_120px_96px`, `auto_minmax(0,1fr)`, `repeat(3,1fr)`. */
function trekBoleh(nilai: string): boolean {
  return nilai
    .split(/[_,()]/)
    .filter((p) => p !== "" && !["minmax", "repeat", "fit-content"].includes(p))
    .every((p) => /^(\d+(\.\d+)?fr|auto|min-content|max-content|auto-fill|auto-fit)$/.test(p) || nilaiSembarangBoleh(p));
}

const PROP_BEBAS = ["fontWeight", "fontSize", "fontFamily", "backgroundColor", "borderColor", "borderTopColor", "borderRightColor", "borderBottomColor", "borderLeftColor", "borderRadius", "outlineColor", "boxShadow", "textShadow", "textDecorationColor", "caretColor", "accentColor", "letterSpacing", "lineHeight", "padding", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "margin", "marginTop", "marginRight", "marginBottom", "marginLeft", "backdropFilter"];
/** Kunci yang lazim dipakai untuk hal lain (saringan, nama kelas): dilarang hanya bila nilainya warna atau efek CSS. */
const PROP_GANDA = ["color", "background", "border", "borderTop", "borderRight", "borderBottom", "borderLeft", "outline", "filter", "fill", "stroke", "textDecoration", "opacity"];

const NILAI_CSS = new RegExp(`#[0-9a-fA-F]{3,8}\\b|var\\(--|\\b(rgba?|hsla?|hwb|lab|lch|oklab|oklch|color-mix|hue-rotate|sepia|saturate|brightness|contrast|invert|grayscale|blur|drop-shadow|linear-gradient|radial-gradient)\\(|(?<![\\w-])(${WARNA_BERNAMA.join("|")})(?![\\w-])`);

/** Isi `{ ... }` yang dibuka di `mulai`, menghormati kurung bersarang. */
function seimbang(s: string, mulai: number): string {
  let dalam = 0;
  for (let i = mulai; i < s.length; i++) {
    if (s[i] === "{") dalam++;
    else if (s[i] === "}" && --dalam === 0) return s.slice(mulai + 1, i);
  }
  return s.slice(mulai + 1);
}

/** Memecah pada koma di tingkat teratas. */
function bagian(s: string): string[] {
  const out: string[] = [];
  let dalam = 0;
  let awal = 0;
  let kutip = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (kutip) {
      if (c === kutip && s[i - 1] !== "\\") kutip = "";
    } else if (c === '"' || c === "'" || c === "`") kutip = c;
    else if ("{[(".includes(c)) dalam++;
    else if ("}])".includes(c)) dalam--;
    else if (c === "," && dalam === 0) {
      out.push(s.slice(awal, i));
      awal = i + 1;
    }
  }
  out.push(s.slice(awal));
  return out.map((p) => p.trim()).filter(Boolean);
}

/** Properti objek gaya: hanya posisi dan ukuran; angka literal kelipatan 4. Sebaran (`...x`) diperiksa di deklarasinya. */
function periksaObjekGaya(isi: string, catat: (apa: string) => void) {
  for (const p of bagian(isi)) {
    if (p.startsWith("...")) continue;
    const m = /^["']?([A-Za-z-]+)["']?\s*(?::\s*([\s\S]*))?$/.exec(p);
    if (!m || !GAYA_SEBARIS_BOLEH.includes(m[1])) catat(`gaya sebaris ${m ? m[1] : p}`);
    else if (m[2] && /^-?\d+(\.\d+)?$/.test(m[2]) && Number(m[2]) % 4 !== 0) catat(`gaya sebaris ${m[1]}: ${m[2]} bukan kelipatan 4`);
  }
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

  // 3. Kelas Tailwind (hanya berkas kode). Varian bersyarat (`data-[state=open]:`) bukan nilai sembarang.
  const tw = kode.replace(/(?<![\w-])(group-|peer-)?(data|aria)-\[[a-z-]+(=[^\]\s]*)?\](\/[a-z-]+)?:/g, "on:");
  for (const k of kelasWarnaBukanToken(tw)) catat(`kelas warna bukan token ${k}`);
  for (const m of tw.matchAll(/(?<![\w-])((?:[a-z0-9-]+:)*)!?(-?)([a-z]+(?:-[a-z]+)*)-\[([^\]]*)\]/g)) {
    const util = m[3];
    const boleh = util === "grid-cols" || util === "grid-rows" ? trekBoleh(m[4]) : TATA_LETAK.includes(util) && nilaiSembarangBoleh(m[4]);
    if (!boleh) catat(`nilai sembarang ${m[0]}`);
  }
  for (const m of kode.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*[a-z]+(?:-[a-z]+)*-\(--[^)]*\)/g)) catat(`variabel CSS di kelas ${m[0]}`);
  for (const m of tw.matchAll(/(?<![\w-])(?:[a-z0-9-]+:)*\[[a-z-]+:[^\s\]]+\]/g)) catat(`properti sembarang ${m[0]}`);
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

  // 4. Gaya sebaris: objek literal (boleh bersyarat) dengan properti posisi dan ukuran saja.
  if (/\bstyle="/.test(kode)) catat("atribut style berupa string");
  for (const m of kode.matchAll(/\bstyle=\{/g)) {
    const ekspresi = seimbang(kode, m.index + m[0].length - 1);
    let sisa = "";
    for (let i = 0; i < ekspresi.length; i++) {
      if (ekspresi[i] !== "{") {
        sisa += ekspresi[i];
        continue;
      }
      const isiObjek = seimbang(ekspresi, i);
      periksaObjekGaya(isiObjek, catat);
      i += isiObjek.length + 1;
    }
    // Selain objek literal hanya syaratnya dan undefined/null: variabel tidak bisa diperiksa.
    if (!/^\s*$|(\?|&&)\s*(undefined|null)?\s*:?\s*(undefined|null)?\s*$/.test(sisa)) catat(`style dari variabel ${ekspresi.trim()} (pakai objek literal agar properti bisa diperiksa)`);
  }
  // Objek bertipe CSSProperties adalah gaya sebaris yang ditulis terpisah.
  for (const m of kode.matchAll(/:\s*(?:React\.)?CSSProperties\s*=\s*\{/g)) periksaObjekGaya(seimbang(kode, m.index + m[0].length - 1), catat);
  for (const m of kode.matchAll(/\}\s*\)?\s*(?:as|satisfies)\s+(?:React\.)?CSSProperties/g)) {
    let dalam = 0;
    for (let i = m.index; i >= 0; i--) {
      if (kode[i] === "}") dalam++;
      else if (kode[i] === "{" && --dalam === 0) {
        periksaObjekGaya(seimbang(kode, i), catat);
        break;
      }
    }
  }
  // Perubahan gaya lewat DOM.
  for (const m of kode.matchAll(/\.style\.([A-Za-z]+)\s*(?:=(?!=)|\()/g)) if (!GAYA_SEBARIS_BOLEH.includes(m[1])) catat(`gaya DOM ${m[1]}`);
  for (const m of kode.matchAll(/setAttribute\(\s*["']style["']/g)) catat(`gaya DOM ${m[0]}`);
  // Kunci properti CSS di objek mana pun dengan nilai literal.
  for (const m of kode.matchAll(/(?<![\w.-])["']?([A-Za-z]+)["']?\s*:\s*("[^"\n]*"|'[^'\n]*'|`[^`]*`|-?\d[\d.]*)/g)) {
    if (PROP_BEBAS.includes(m[1]) || (PROP_GANDA.includes(m[1]) && NILAI_CSS.test(m[2]))) catat(`properti CSS ${m[1]} di objek`);
  }
  // Atribut SVG dan prop warna.
  for (const m of kode.matchAll(/(?<![\w-])(fontWeight|fontSize|fontFamily)=["{]/g)) catat(`atribut ${m[1]}`);
  for (const m of kode.matchAll(/(?<![\w-])(fill|stroke|stopColor|floodColor|lightingColor)=(?:"([^"]*)"|\{([^}]*)\})/g)) {
    const nilai = (m[2] ?? m[3]).trim().replace(/^["'](.*)["']$/, "$1");
    if (!/^(none|currentColor|inherit|transparent|url\(#[^)]*\))$/.test(nilai)) catat(`atribut ${m[0]}`);
  }
  for (const m of kode.matchAll(/(?<![\w-])color=(?:"([^"]*)"|\{([^}]*)\})/g)) if (NILAI_CSS.test(m[1] ?? m[2])) catat(`atribut ${m[0]}`);
  return salah;
}

/** Rona amber dan oranye-cokelat (derajat HSL) yang ditolak pemilik. Merah (sampai 12) dan hijau kekuningan (di atas 55) boleh. */
const RONA_DITOLAK = [12, 55] as const;

function amber(r: number, g: number, b: number): boolean {
  const mx = Math.max(r, g, b);
  const d = mx - Math.min(r, g, b);
  if (d / 255 < 0.08) return false; // netral (selisih kanal hampir nol)
  let h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h = (h * 60 + 360) % 360;
  return h >= RONA_DITOLAK[0] && h <= RONA_DITOLAK[1];
}

function hslKeRgb(h: number, s: number, l: number): [number, number, number] {
  const k = (n: number) => (n + h / 30) % 12;
  const f = (n: number) => 255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1)));
  return [f(0), f(8), f(4)];
}

/**
 * Setiap warna di berkas token: tidak boleh amber atau oranye-cokelat, apa pun sintaksnya. Yang bisa diperiksa: hex,
 * rgb(), hsl(), dan color-mix satu warna dengan transparent. Sintaks lain (nama warna, oklch, dan seterusnya) ditolak
 * karena tidak bisa diperiksa.
 */
export function periksaWarnaToken(css: string): string[] {
  const salah: string[] = [];
  for (const m of hapusKomentar(css).matchAll(/(--[a-z0-9-]+)\s*:\s*([^;{}]+)/g)) {
    const [, nama, asli] = m;
    const catat = (apa: string) => salah.push(`${nama}: ${apa}`);
    let nilai = asli.replace(/var\(--[a-z0-9-]+\)/g, " VAR ");
    // Campuran dua warna bisa menghasilkan rona terlarang (merah + hijau = cokelat).
    for (const c of nilai.matchAll(/color-mix\(\s*in [a-z]+\s*,((?:[^()]|\([^()]*\))*)\)/g)) {
      if (bagian(c[1]).filter((p) => !/^transparent\b/.test(p)).length > 1) catat("color-mix dua warna");
    }
    nilai = nilai.replace(/#([0-9a-fA-F]{3,8})\b/g, (semua, hex: string) => {
      const penuh = hex.length <= 4 ? hex.replace(/./g, "$&$&") : hex;
      const [r, g, b] = [0, 2, 4].map((i) => parseInt(penuh.slice(i, i + 2), 16));
      if (amber(r, g, b)) catat(`rona amber ${semua}`);
      return " ";
    });
    nilai = nilai.replace(/\b(rgba?|hsla?)\(([^()]*)\)/g, (semua, fn: string, isi: string) => {
      const n = isi.split(/[\s,/]+/).filter(Boolean);
      if (n.length < 3 || n.slice(0, 3).some((x) => Number.isNaN(parseFloat(x)))) {
        catat(`tidak bisa diperiksa ${semua}`);
        return " ";
      }
      const [a, b, c] = n.map((x) => parseFloat(x));
      const rgb = fn.startsWith("hsl") ? hslKeRgb(((a % 360) + 360) % 360, b / 100, c / 100) : ([a, b, c].map((v, i) => (n[i].endsWith("%") ? v * 2.55 : v)) as [number, number, number]);
      if (amber(...rgb)) catat(`rona amber ${semua}`);
      return " ";
    });
    for (const kata of nilai.toLowerCase().match(/[a-z][a-z-]*/g) ?? []) {
      if (WARNA_BERNAMA.includes(kata) || /^(hwb|lab|lch|oklab|oklch|color|from|device-cmyk)$/.test(kata)) catat(`sintaks warna tidak bisa diperiksa: ${kata}`);
    }
  }
  return salah;
}
