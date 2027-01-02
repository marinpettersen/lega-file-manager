/**
 * Bagian mock untuk layar Duplikat: berperilaku seperti backend (satu pencarian sekali jalan, jeda, batal membuang
 * grup, `dup_groups` mengikuti keadaan) dan menyediakan contoh setiap jenis pratinjau. Semua sintetis.
 *
 * `?duplikat=` memulai pencarian sendiri dan membawanya ke satu keadaan:
 *   jalan (berhenti di 41%) · jeda · batal · selesai · kosong · gagal · basi · dilewati · banyak (10.000 grup) ·
 *   seribu (satu grup berisi 1.000 salinan) · muatulang (pencarian sudah berjalan saat halaman dibuka) ·
 *   mirip (path yang hanya beda di tengah)
 */
import { emit } from "@tauri-apps/api/event";
import type { DupGroup, Preview, PreviewResult } from "../lib/types";

const MB = 1024 ** 2;
const galat = (kode: string, pesan: string) => ({ kode, pesan });
const tidur = (ms: number) => new Promise((r) => setTimeout(r, ms));

const FOLDER = ["C:\\Contoh\\Foto Liburan\\2025", "D:\\Contoh\\Cadangan Ponsel\\Kamera\\2025", "C:\\Contoh\\Unduhan Lama", "D:\\Contoh\\Arsip Kampus\\Foto"];

function grup(id: string, nama: string, size: number, n: number, folder: (k: number) => string = (k) => FOLDER[k % FOLDER.length], kirim = 500): DupGroup {
  const files = Array.from({ length: Math.min(n, kirim) }, (_, k) => ({
    path: `${folder(k)}\\${k === 2 ? `Salinan ${nama}` : nama}`,
    size,
    mtime: 1_790_000_000 + k * 86400 * 9,
    created: k === 3 ? null : 1_755_400_000 + k * 86400 * 40,
    protected: false,
  }));
  files.sort((a, b) => (a.path < b.path ? -1 : 1));
  const tertua = [...files].sort((a, b) => (a.created ?? Infinity) - (b.created ?? Infinity));
  const terpendek = [...files].sort((a, b) => a.path.length - b.path.length);
  return { id, size, savings: size * (n - 1), files_total: n, files, keep: { terlama: tertua[0].path, terbaru: [...files].sort((a, b) => b.mtime! - a.mtime!)[0].path, path_terpendek: terpendek[0].path } };
}

const DALAM = "C:\\Contoh\\Kumpulan Dokumen Sangat Panjang Sekali Untuk Test\\Bagian Kedua Yang Juga Panjang";

const CONTOH: DupGroup[] = [
  grup("g-video", "rekaman_pantai.mp4", 1900 * MB, 2),
  grup("g-iso", "cadangan_sistem.zip", 1400 * MB, 2),
  grup("g-foto", "IMG_2041.jpg", Math.round(8.1 * MB), 4),
  grup("g-pdf", "panduan_alat.pdf", 42 * MB, 2),
  grup("g-docx", "laporan_semester.docx", 12 * MB, 3),
  grup("g-teks", "notulen_rapat.txt", 3 * MB, 2, (k) => `${DALAM}\\${k ? "Salinan Kerja" : "Cadangan Lama"}\\Rincian Tambahan Yang Panjang`),
  grup("g-xlsx", "rekap_nilai.xlsx", Math.round(2.5 * MB), 2),
  grup("g-audio", "wawancara.wav", Math.round(2.2 * MB), 2),
  grup("g-lain", "proyek_contoh.psd", Math.round(1.8 * MB), 2),
  grup("g-besar", "foto_besar.jpg", Math.round(1.2 * MB), 2),
];

function isiGrup(cara: string | null): DupGroup[] {
  if (cara === "kosong") return [];
  if (cara === "banyak") return Array.from({ length: 10_000 }, (_, i) => grup(`g${i}`, `berkas_${i}.txt`, (20_000 - i) * 1024, 2));
  // Path yang hanya berbeda di tengah: tahunnya harus tetap terbaca di tiap kartu.
  if (cara === "mirip") return [grup("g-mirip", "IMG_0001.jpg", 4 * MB, 3, (k) => `D:\\Contoh\\Dokumentasi kegiatan ${2023 + k} semester pertama gelombang akhir`)];
  if (cara === "seribu") return [grup("g-seribu", "sampul.jpg", 3 * MB, 1000, (k) => `C:\\Contoh\\Ekspor\\Folder ${String(k + 1).padStart(4, "0")}`), ...CONTOH];
  return CONTOH;
}

const banding = (a: DupGroup, b: DupGroup) => b.savings - a.savings || b.size - a.size;

export function mockDuplikat(cara: string | null) {
  let nomor = 500;
  let job: { id: number; jeda: boolean; batal: boolean } | null = null;
  let mengalir: DupGroup[] = [];
  let akhir: DupGroup[] = [];

  async function jalankan(j: { id: number; jeda: boolean; batal: boolean }) {
    const semua = isiGrup(cara);
    // Urutan temuan acak, seperti backend: daftar di layar yang mengurutkan.
    const temuan = [...semua].sort((a, b) => ((a.id.length * 31 + a.size) % 97) - ((b.id.length * 31 + b.size) % 97));
    const langkah = 12;
    const per = Math.max(1, Math.ceil(temuan.length / langkah));
    const dilewati = cara === "dilewati" ? 7 : 0;
    const progres = (i: number) => ({ id: j.id, done: i, total: langkah, skipped: dilewati, files_done: Math.round((3880 * i) / langkah), files_total: 3880, fraction: i / langkah });
    for (let i = 0; i < langkah; i++) {
      await tidur(cara === "banyak" ? 20 : 250);
      while (j.jeda && !j.batal) await tidur(100);
      if (j.batal) break;
      if (cara === "gagal" && i === 4) break;
      if (cara === "basi" && i === 4) break;
      for (const g of temuan.slice(i * per, (i + 1) * per)) {
        mengalir.push(g);
        void emit("dupes://group", { id: j.id, group: g });
      }
      void emit("dupes://progress", progres(i + 1));
      // "jalan" dan "jeda" berhenti di tengah: menunggu sampai dibatalkan.
      if (((cara === "jalan" || cara === "muatulang") || cara === "jeda" || cara === "batal") && i === 4) {
        void emit("dupes://progress", { ...progres(i + 1), files_done: 1604, fraction: 0.41 });
        while (!j.batal) await tidur(200);
      }
    }
    const beres = !j.batal && cara !== "gagal" && cara !== "basi";
    if (beres) akhir = semua;
    mengalir = [];
    if (job === j) job = null;
    void emit("dupes://done", {
      id: j.id,
      ok: beres,
      dibatalkan: j.batal,
      basi: !j.batal && cara === "basi",
      groups: beres ? semua.length : 0,
      skipped: beres ? (cara === "dilewati" ? 7 : 0) : null,
      pesan: j.batal ? "Pencarian duplikat dibatalkan" : cara === "basi" ? "Hasil pindaian berubah selama pencarian. Cari duplikat lagi." : cara === "gagal" ? "Pencarian duplikat berhenti tak terduga" : null,
    });
  }

  return {
    mulai() {
      if (job) throw galat("duplikat_berjalan", "Pencarian duplikat sedang berjalan.");
      mengalir = [];
      akhir = [];
      job = { id: ++nomor, jeda: false, batal: false };
      void jalankan(job);
      return { id: job.id };
    },
    jeda(paused: boolean) {
      if (job) job.jeda = paused;
      return job !== null;
    },
    batal() {
      if (job) job.batal = true;
      return job !== null;
    },
    halaman(offset: number, limit: number) {
      const semua = [...(job ? mengalir : akhir)].sort(banding);
      return { total: semua.length, total_savings: semua.reduce((n, g) => n + g.savings, 0), berjalan: job !== null, id: job?.id ?? null, dijeda: job?.jeda ?? false, groups: semua.slice(offset, offset + Math.min(limit, 200)) };
    },
  };
}

// --- Pratinjau ---

/** Pemandangan sintetis digambar piksel demi piksel (hijau dan biru), sebagai pengganti foto. */
const gambarCache = new Map<string, string>();
function pemandangan(benih: number): string {
  const kunci = String(benih);
  let url = gambarCache.get(kunci);
  if (url) return url;
  const w = 480;
  const h = 360;
  const k = document.createElement("canvas");
  k.width = w;
  k.height = h;
  const ctx = k.getContext("2d");
  if (!ctx) return "";
  const d = ctx.createImageData(w, h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const bukit = h * 0.62 + Math.sin((x + benih * 90) / 70) * 34 + Math.sin(x / 23) * 6;
      const jauh = h * 0.5 + Math.sin((x + benih * 40) / 120) * 40;
      const t = y / h;
      const [r, g, b] = y > bukit ? [38 + t * 20, 92 + (1 - t) * 50, 66] : y > jauh ? [78, 124, 138] : [150 - t * 70, 196 - t * 40, 232 - t * 10];
      const i = (y * w + x) * 4;
      d.data[i] = r;
      d.data[i + 1] = g;
      d.data[i + 2] = b;
      d.data[i + 3] = 255;
    }
  }
  ctx.putImageData(d, 0, 0);
  url = k.toDataURL("image/png");
  gambarCache.set(kunci, url);
  return url;
}

function pdfContoh(): string {
  const isi = "BT /F1 18 Tf 40 740 Td (Panduan contoh: dokumen sintetis) Tj ET";
  const pdf = `%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj
4 0 obj<</Length ${isi.length}>>stream
${isi}
endstream endobj
5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj
trailer<</Root 1 0 R>>
%%EOF`;
  return `data:application/pdf;base64,${btoa(pdf)}`;
}

/** Satu detik hening, supaya pemutar audio punya sesuatu untuk dimuat. */
function heningWav(): string {
  const n = 8000;
  const b = new Uint8Array(44 + n);
  const v = new DataView(b.buffer);
  const teks = (i: number, t: string) => [...t].forEach((c, k) => (b[i + k] = c.charCodeAt(0)));
  teks(0, "RIFF");
  v.setUint32(4, 36 + n, true);
  teks(8, "WAVEfmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, n, true);
  v.setUint32(28, n, true);
  v.setUint16(32, 1, true);
  v.setUint16(34, 8, true);
  teks(36, "data");
  v.setUint32(40, n, true);
  b.fill(128, 44);
  return `data:audio/wav;base64,${btoa(String.fromCharCode(...b))}`;
}

/** Pengganti skema `lega` di browser. */
export function alamatContoh(path: string): string {
  if (/\.(jpe?g|png)$/i.test(path)) return /rusak/i.test(path) ? "data:image/png;base64,AAAA" : pemandangan(/foto_besar/.test(path) ? 3 : 1);
  if (/\.pdf$/i.test(path)) return pdfContoh();
  if (/\.wav$/i.test(path)) return heningWav();
  return "data:application/octet-stream;base64,AAAA";
}

export function pratinjauContoh(path: string, entry?: string): PreviewResult {
  // Satu salinan di contoh "mirip" tidak terbaca, untuk melihat keadaan gagal di kartu.
  if (path.includes("Dokumentasi kegiatan 2024")) throw galat("tidak_ada", "File tidak ditemukan.");
  const ext = (entry ?? path).split(".").pop()?.toLowerCase() ?? "";
  const jenis = /^(jpe?g|png)$/.test(ext) ? "gambar" : /^(mp4|webm)$/.test(ext) ? "video" : /^(mp3|wav|m4a)$/.test(ext) ? "audio" : /^(zip|7z)$/.test(ext) ? "arsip" : ext === "txt" ? "teks" : /^(pdf|docx|xlsx)$/.test(ext) ? "dokumen" : "lainnya";
  const r = (preview: Preview): PreviewResult => ({ preview, ukuran: Math.round(3.4 * MB), mtime: 1_790_000_000, jenis });
  if (entry) return r({ kind: "Teks", content: "Isi entri arsip sintetis.", truncated: false, hits: 0, ranges: [] });
  if (jenis === "gambar") return r({ kind: "Gambar", path, exif: { width: 4032, height: 3024, taken: "2026-03-14 19:12:00", camera: "Kamera Contoh" } });
  if (ext === "pdf") return r({ kind: "Pdf", path });
  if (jenis === "video" || jenis === "audio") return r({ kind: "Media", path });
  if (ext === "txt") return r({ kind: "Teks", content: "Rapat mingguan\nAgenda: anggaran, jadwal, dan risiko.\n\n1. Anggaran semester depan disetujui.\n2. Jadwal pameran dimajukan satu minggu.\n3. Tidak ada risiko baru.", truncated: true, hits: 0, ranges: [] });
  if (ext === "docx") return r({ kind: "Docx", paragraphs: ["Laporan Semester", "Ringkasan kegiatan selama satu semester.", "Semua angka di dokumen ini contoh."], hits: 0, ranges: [[], [], []], truncated: false });
  if (ext === "xlsx") return r({ kind: "Sheet", rows: [["Nama", "Nilai", "Keterangan"], ["Peserta A", "88", "Lulus"], ["Peserta B", "73", "Lulus"], ["Peserta C", "91", "Lulus"]], truncated: true });
  if (ext === "zip") return r({ kind: "Arsip", listing: { status: "Ok", total: 3, entries: [{ path: "data/", size: 0, is_dir: true }, { path: "data/catatan.txt", size: 1200, is_dir: false }, { path: "data/gambar.png", size: 48_000, is_dir: false }] }, truncated: false });
  return r({ kind: "Meta", note: "Tidak ada pratinjau untuk jenis file ini." });
}
