// Membuktikan mock Tauri dan data sintetisnya tidak ada di bundel produksi.
// Pemakaian: `npm run build && npm run cek:bundel [folder]` (bawaan: dist).
// Kontrol positif: `vite build --mode development --outDir <tmp>` harus MENEMUKAN penanda (skrip ini keluar dengan 1).
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";

const folder = process.argv[2] ?? "dist";
const PENANDA = ["LEGA-MOCK-DATA-SINTETIS", "Mock Tauri aktif", "Proyek Aurora", "Kumpulan Dokumen Sangat Panjang", "__LEGA_MOCK__"];

function* berkas(d) {
  for (const n of readdirSync(d)) {
    const p = join(d, n);
    if (statSync(p).isDirectory()) yield* berkas(p);
    else if (/\.(js|mjs|css|html|map)$/.test(n)) yield p;
  }
}

const ditemukan = [];
let jumlah = 0;
for (const f of berkas(folder)) {
  jumlah++;
  const isi = readFileSync(f, "utf8");
  for (const t of PENANDA) if (isi.includes(t)) ditemukan.push(`${f}: ${t}`);
}
if (jumlah === 0) {
  console.error(`Tidak ada berkas di ${folder}: jalankan build dulu.`);
  process.exit(2);
}
if (ditemukan.length) {
  console.error("Penanda mock ditemukan di bundel:\n" + ditemukan.join("\n"));
  process.exit(1);
}
console.log(`Bersih: ${jumlah} berkas di ${folder} tanpa penanda mock.`);
