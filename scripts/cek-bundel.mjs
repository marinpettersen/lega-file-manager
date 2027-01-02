// Membuktikan mock Tauri dan data sintetisnya tidak ada di bundel produksi.
//
// Pemakaian:
//   node scripts/cek-bundel.mjs [folder]            periksa folder build (bawaan: dist); gagal (1) bila ada penanda mock
//   node scripts/cek-bundel.mjs [folder] --kontrol  periksa folder, lalu KONTROL POSITIF: bangun salinan dengan
//                                                   `import.meta.env.DEV` dipaksa true ke folder sementara dan pastikan
//                                                   pemeriksa MENEMUKAN penanda di sana (gagal bila tidak: pemeriksa buta).
// `npm run build` menjalankan keduanya. (`vite build --mode development` tidak bisa jadi kontrol: DEV selalu false saat build.)
import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";

const args = process.argv.slice(2);
const kontrol = args.includes("--kontrol");
const folder = args.find((a) => !a.startsWith("--")) ?? "dist";
const PENANDA = ["LEGA-MOCK-DATA-SINTETIS", "Mock Tauri aktif", "Proyek Aurora", "Kumpulan Dokumen Sangat Panjang", "__LEGA_MOCK__"];

function* berkas(d) {
  for (const n of readdirSync(d)) {
    const p = join(d, n);
    if (statSync(p).isDirectory()) yield* berkas(p);
    else if (/\.(js|mjs|css|html|map)$/.test(n)) yield p;
  }
}

function periksa(dir) {
  const ditemukan = [];
  let jumlah = 0;
  for (const f of berkas(dir)) {
    jumlah++;
    const isi = readFileSync(f, "utf8");
    for (const t of PENANDA) if (isi.includes(t)) ditemukan.push(`${f}: ${t}`);
  }
  return { jumlah, ditemukan };
}

const hasil = periksa(folder);
if (hasil.jumlah === 0) {
  console.error(`Tidak ada berkas di ${folder}: jalankan build dulu.`);
  process.exit(2);
}
if (hasil.ditemukan.length) {
  console.error("Penanda mock ditemukan di bundel produksi:\n" + hasil.ditemukan.join("\n"));
  process.exit(1);
}
console.log(`Bersih: ${hasil.jumlah} berkas di ${folder} tanpa penanda mock.`);

if (kontrol) {
  const { build } = await import("vite");
  const react = (await import("@vitejs/plugin-react")).default;
  const tailwindcss = (await import("@tailwindcss/vite")).default;
  const tmp = mkdtempSync(join(tmpdir(), "lega-kontrol-"));
  try {
    await build({
      configFile: false,
      logLevel: "silent",
      plugins: [react(), tailwindcss()],
      define: { "import.meta.env.DEV": "true" },
      build: { outDir: tmp, emptyOutDir: true },
    });
    const k = periksa(tmp);
    if (k.ditemukan.length === 0) {
      console.error("Kontrol positif GAGAL: build dengan DEV=true tidak memuat penanda mock, jadi pemeriksa tidak bisa dipercaya.");
      process.exit(3);
    }
    console.log(`Kontrol positif lulus: build dengan DEV=true memuat ${k.ditemukan.length} penanda (pemeriksa bisa mendeteksi).`);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}
