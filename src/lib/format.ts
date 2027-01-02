/** Format angka, ukuran, path, dan waktu (SPEC R-U2, R-U5). Satu format Indonesia untuk seluruh UI. */

/** Teks untuk data yang tidak diketahui. Jangan pernah menampilkan 0 sebagai pengganti (R-U5). */
export const NA = "Tidak tersedia";

const LOKAL = "id-ID";
const satuDesimal = new Intl.NumberFormat(LOKAL, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const bulat = new Intl.NumberFormat(LOKAL, { maximumFractionDigits: 0 });

const SATUAN = ["KB", "MB", "GB", "TB"] as const;

/** `61,2 GB`, `512 B`. Satuan biner (1024), satu desimal, label KB/MB/GB/TB. */
export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n < 0) return NA;
  if (n < 1024) {
    const r = Math.round(n);
    if (r < 1024) return `${bulat.format(r)} B`; // 1023,6 B dibulatkan ke 1024: naik ke "1 KB", bukan "1.024 B"
    return `1 ${SATUAN[0]}`;
  }
  let nilai = n / 1024;
  let i = 0;
  // Pembulatan ke 1 desimal tidak boleh menghasilkan "1.024,0 MB": naik satu satuan bila sudah 1024.
  while (i < SATUAN.length - 1 && Math.round(nilai * 10) / 10 >= 1024) {
    nilai /= 1024;
    i++;
  }
  // Satu desimal, tetapi ",0" tidak ditulis: `270 GB`, `1 MB`, `61,2 GB` (SPEC R-U2).
  const bulatSatuDesimal = Math.round(nilai * 10) / 10;
  return `${Number.isInteger(bulatSatuDesimal) ? bulat.format(bulatSatuDesimal) : satuDesimal.format(bulatSatuDesimal)} ${SATUAN[i]}`;
}

/** `412.380`. */
export function formatCount(n: number): string {
  if (!Number.isFinite(n)) return NA;
  return bulat.format(Math.round(n));
}

/** Pecahan 0..1 menjadi persen: `0.43` -> `43%`. Lebih dari nol tetapi di bawah 0,5% ditulis `<1%`. */
export function formatPct(x: number): string {
  if (!Number.isFinite(x)) return NA;
  const p = x * 100;
  if (p > 0 && Math.round(p) === 0) return "<1%";
  return `${bulat.format(Math.round(p))}%`;
}

/** Ukuran, atau "Tidak tersedia" bila `null`/`undefined` (bukan 0 B). */
export const bytesOrNA = (n: number | null | undefined): string => (n == null ? NA : formatBytes(n));
/** Jumlah, atau "Tidak tersedia" bila `null`/`undefined`. */
export const countOrNA = (n: number | null | undefined): string => (n == null ? NA : formatCount(n));

let pemisah: { segment(s: string): Iterable<{ segment: string }> } | null | undefined;

/** Satu karakter yang terlihat (grapheme): emoji gabungan, bendera, dan huruf + tanda aksen tidak terbelah. */
export function karakter(teks: string): string[] {
  if (pemisah === undefined) {
    pemisah = typeof Intl !== "undefined" && "Segmenter" in Intl ? new Intl.Segmenter("id", { granularity: "grapheme" }) : null;
  }
  return pemisah ? Array.from(pemisah.segment(teks), (x) => x.segment) : Array.from(teks);
}

/**
 * Memotong teks di tengah dengan `…`: 40% dari awal, 60% dari akhir, paling banyak `maxChars` karakter yang terlihat.
 * Dihitung per grapheme sehingga emoji gabungan dan tanda aksen tidak terbelah.
 */
export function midTruncate(path: string, maxChars: number): string {
  if (!Number.isFinite(maxChars)) return path;
  const huruf = karakter(path);
  if (huruf.length <= maxChars) return path;
  const sisa = Math.max(Math.floor(maxChars) - 1, 0); // satu tempat untuk "…"
  const awal = Math.floor(sisa * 0.4);
  const akhir = sisa - awal;
  return huruf.slice(0, awal).join("") + "…" + (akhir > 0 ? huruf.slice(huruf.length - akhir).join("") : "");
}

const BULAN = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
const HARI_MS = 86_400_000;

function tanggal(d: Date): string {
  return `${d.getDate()} ${BULAN[d.getMonth()]} ${d.getFullYear()}`;
}

const jam = (j: number, m: number) => `${String(j).padStart(2, "0")}.${String(m).padStart(2, "0")}`;

/** `17 Agu 2025, 14.02` menurut jam lokal; "Tidak tersedia" bila tidak diketahui. */
export function formatWaktu(epochSec: number | null | undefined): string {
  if (epochSec == null || !Number.isFinite(epochSec)) return NA;
  const d = new Date(epochSec * 1000);
  return `${tanggal(d)}, ${jam(d.getHours(), d.getMinutes())}`;
}

/** Waktu EXIF `2025-08-17 14:02:00` (jam kamera, tanpa zona) menjadi `17 Agu 2025, 14.02`. */
export function formatExif(taken: string | null | undefined): string {
  const m = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2})/.exec(taken ?? "");
  if (!m) return NA;
  const [, t, b, h, j, mnt] = m;
  const bulan = BULAN[Number(b) - 1];
  return bulan ? `${Number(h)} ${bulan} ${t}, ${jam(Number(j), Number(mnt))}` : NA;
}

/**
 * Waktu relatif dari detik epoch: "Hari ini", "Kemarin", "3 hari lalu", "2 bulan lalu", lalu `12 Mar 2026`.
 * Hari dihitung menurut kalender lokal. Tanggal di masa depan (jam komputer maju) ditulis lengkap.
 */
export function relTime(epochSec: number, now: number): string {
  if (!Number.isFinite(epochSec) || !Number.isFinite(now)) return NA;
  const d = new Date(epochSec * 1000);
  const n = new Date(now * 1000);
  const hari = Math.round(
    (Date.UTC(n.getFullYear(), n.getMonth(), n.getDate()) - Date.UTC(d.getFullYear(), d.getMonth(), d.getDate())) / HARI_MS,
  );
  if (hari < 0) return tanggal(d);
  if (hari === 0) return "Hari ini";
  if (hari === 1) return "Kemarin";
  if (hari < 30) return `${hari} hari lalu`;
  if (hari < 365) return `${Math.floor(hari / 30)} bulan lalu`;
  return tanggal(d);
}

/** Waktu relatif, atau "Tidak tersedia" bila waktunya tidak diketahui. */
export const relTimeOrNA = (epochSec: number | null | undefined, now: number): string =>
  epochSec == null ? NA : relTime(epochSec, now);

/** "baru saja", "2 menit lalu", "3 jam lalu", lalu sama dengan `relTime` mulai satu hari. */
export function formatLalu(epochSec: number, now: number): string {
  if (!Number.isFinite(epochSec) || !Number.isFinite(now)) return NA;
  const d = now - epochSec;
  if (d >= 86_400 || d < -60) return relTime(epochSec, now);
  if (d < 60) return "baru saja";
  if (d < 3600) return `${Math.floor(d / 60)} menit lalu`;
  return `${Math.floor(d / 3600)} jam lalu`;
}

/** Waktu berjalan: `1:05` atau `1:02:05`. */
export function formatClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const j = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const dua = (x: number) => String(x).padStart(2, "0");
  return j > 0 ? `${j}:${dua(m)}:${dua(s)}` : `${m}:${dua(s)}`;
}
