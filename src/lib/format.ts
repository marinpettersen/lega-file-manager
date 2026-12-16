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
  if (n < 1024) return `${bulat.format(Math.round(n))} B`;
  let nilai = n / 1024;
  let i = 0;
  // Pembulatan ke 1 desimal tidak boleh menghasilkan "1.024,0 MB": naik satu satuan bila sudah 1024.
  while (i < SATUAN.length - 1 && Math.round(nilai * 10) / 10 >= 1024) {
    nilai /= 1024;
    i++;
  }
  return `${satuDesimal.format(nilai)} ${SATUAN[i]}`;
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

/**
 * Memotong teks di tengah dengan `…`: 40% dari awal, 60% dari akhir, paling banyak `maxChars` karakter.
 * Dihitung per code point sehingga emoji tidak terbelah.
 */
export function midTruncate(path: string, maxChars: number): string {
  const huruf = Array.from(path);
  if (huruf.length <= maxChars) return path;
  const sisa = Math.max(maxChars - 1, 2); // satu tempat untuk "…"
  const awal = Math.max(1, Math.floor(sisa * 0.4));
  const akhir = Math.max(1, sisa - awal);
  return huruf.slice(0, awal).join("") + "…" + huruf.slice(huruf.length - akhir).join("");
}

const BULAN = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
const HARI_MS = 86_400_000;

function tanggal(d: Date): string {
  return `${d.getDate()} ${BULAN[d.getMonth()]} ${d.getFullYear()}`;
}

/**
 * Waktu relatif dari detik epoch: "Hari ini", "Kemarin", "3 hari lalu", "2 bulan lalu", lalu `12 Mar 2026`.
 * Hari dihitung menurut kalender lokal. Tanggal di masa depan (jam komputer maju) ditulis lengkap.
 */
export function relTime(epochSec: number, now: number): string {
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

/** Waktu berjalan: `1:05` atau `1:02:05`. */
export function formatClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const j = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const dua = (x: number) => String(x).padStart(2, "0");
  return j > 0 ? `${j}:${dua(m)}:${dua(s)}` : `${m}:${dua(s)}`;
}
