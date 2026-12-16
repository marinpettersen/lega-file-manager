/**
 * Mock API Tauri untuk dev di browser (`npm run dev` tanpa Tauri). Dipasang hanya dari `main.tsx` di balik
 * `import.meta.env.DEV && !isTauri()`, jadi tidak ikut bundel produksi (`npm run cek:bundel`). Semua data sintetis;
 * tidak ada berkas nyata yang disentuh.
 *
 * Parameter URL:
 *   ?tema=gelap|terang   paksa tema (tanpa ini mengikuti pengaturan sistem)
 *   ?riwayat=mati        app_status melaporkan Riwayat tidak tersedia
 *   ?galeri              tampilkan galeri komponen (src/dev/Galeri.tsx) alih-alih layar
 */
import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import type { OpReport, Preview } from "../lib/types";
import { MOCK_SENTINEL, bigFilesSample, childrenSample, driveSample, dupGroupsSample, hitsSample, historySample, longPath, opSample } from "./data";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const galat = (kode: string, pesan: string) => ({ kode, pesan });
const tidur = (ms: number) => new Promise((r) => setTimeout(r, ms));

let nomorPekerjaan = 100;
let fSiap = false;
let pindaiBatal = false;
let dupesBatal = false;

function laporan(paths: string[], extra: Partial<OpReport> = {}): OpReport {
  return {
    op_id: 5, done: paths.slice(0, 3).map((_, i) => opSample(i)), skipped: paths.length > 3 ? [{ path: paths[3], kode: "dipakai", pesan: "Sedang dipakai aplikasi lain." }] : [],
    bytes: 4_509_715_660, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: [], pohon_dibuang: [], ...extra,
  };
}

async function jalankanPindai(id: number, path: string) {
  pindaiBatal = false;
  let files = 0;
  let bytes = 0;
  for (let i = 1; i <= 30 && !pindaiBatal; i++) {
    await tidur(100);
    files += 14_000 + i * 37;
    bytes += 1_900_000_000;
    void emit("scan://progress", { id, files, bytes, current: i % 5 === 0 ? longPath(path, i) : `${path}Contoh\\Folder ${i}\\Subfolder é ${i}`, elapsed_ms: i * 100 });
  }
  await tidur(100);
  void emit("scan://done", { id, ok: !pindaiBatal, dibatalkan: pindaiBatal, pesan: null, root: path, files: pindaiBatal ? null : files, bytes: pindaiBatal ? null : bytes });
}

async function jalankanDupes(id: number) {
  dupesBatal = false;
  const grup = dupGroupsSample(120);
  for (let i = 0; i < grup.length && !dupesBatal; i += 10) {
    await tidur(150);
    void emit("dupes://progress", { id, done: i, total: 120, skipped: 0, files_done: i * 3, files_total: 360, fraction: i / 120 });
    grup.slice(i, i + 10).forEach((g) => void emit("dupes://group", { id, group: g }));
  }
  void emit("dupes://done", { id, ok: !dupesBatal, dibatalkan: dupesBatal, basi: false, groups: dupesBatal ? 0 : 120, pesan: null });
}

function pratinjau(path: string): { preview: Preview; ukuran: number; mtime: number | null; jenis: string } {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  const meta = { ukuran: 3_400_000, mtime: 1_797_000_000, jenis: ext || "berkas" };
  if (["jpg", "png"].includes(ext)) return { ...meta, preview: { kind: "Gambar", path, exif: { width: 4032, height: 3024, taken: "2026-03-14 19:12", camera: "Kamera Contoh" } } };
  if (ext === "pdf") return { ...meta, preview: { kind: "Pdf", path } };
  if (ext === "txt") return { ...meta, preview: { kind: "Teks", content: "Rapat mingguan Zéta\nAgenda: anggaran, jadwal, risiko.\nCatatan zeta kedua ada di baris ini.", truncated: false, hits: 2, ranges: [[13, 17], [62, 66]] } };
  if (ext === "docx") return { ...meta, preview: { kind: "Docx", paragraphs: ["Laporan Zéta", "Ringkasan zeta untuk semester ini."], hits: 2, ranges: [[[8, 12]], [[10, 14]]], truncated: false } };
  if (ext === "zip") return { ...meta, preview: { kind: "Arsip", listing: { status: "Ok", total: 2, entries: [{ path: "x/zeta/a.json", size: 1200, is_dir: false }, { path: "x/zeta", size: 0, is_dir: true }] }, truncated: false } };
  return { ...meta, preview: { kind: "Meta", note: "Pratinjau tidak tersedia untuk jenis ini." } };
}

async function tangani(cmd: string, a: InvokeArgs | undefined): Promise<unknown> {
  const args = (a ?? {}) as Record<string, unknown>;
  switch (cmd) {
    case "list_drives":
    case "refresh_drives":
      return driveSample(fSiap);
    case "app_status":
      return { versi: "0.1.0-mock", riwayat_tersedia: params.get("riwayat") !== "mati", riwayat_pesan: params.get("riwayat") === "mati" ? "Folder data Lega tidak bisa ditulis (akses ditolak)." : null };
    case "start_scan": {
      const id = ++nomorPekerjaan;
      void jalankanPindai(id, String(args.path));
      return { id };
    }
    case "cancel_scan":
      pindaiBatal = true;
      return true;
    case "list_scans":
      return [{ root: "C:\\", files: 412_380, bytes: 142 * 1024 ** 3, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 3, waktu: 1_797_395_000 }];
    case "view_children": {
      const node = Number(args.node ?? 1);
      const items = childrenSample(node);
      return { root: String(args.root), crumbs: [[1, "C:\\"], ...(node > 1 ? [[node, "Contoh"] as [number, string]] : [])], node, total: 142 * 1024 ** 3, unreadable: 3, node_unreadable: false, items, items_total: items.length, terpotong: false };
    }
    case "top_files": {
      const semua = bigFilesSample(600);
      const limit = Math.min(Number(args.limit ?? 500), 500);
      return { total: semua.length, items: semua.slice(0, limit) };
    }
    case "start_dupes": {
      const id = ++nomorPekerjaan;
      void jalankanDupes(id);
      return { id };
    }
    case "pause_dupes":
      return true;
    case "cancel_dupes":
      dupesBatal = true;
      return true;
    case "dup_groups": {
      const semua = dupGroupsSample(120);
      const offset = Number(args.offset ?? 0);
      const limit = Math.min(Number(args.limit ?? 50), 200);
      return { total: semua.length, total_savings: semua.reduce((x, g) => x + g.savings, 0), berjalan: false, groups: semua.slice(offset, offset + limit) };
    }
    case "delete_duplicates":
      return laporan(["a", "b", "c"]);
    case "search": {
      const hits = hitsSample(String(args.kw));
      return { id: ++nomorPekerjaan, total: hits.length, per_kelompok: { nama: 3, mirip: 1, arsip: 1 }, offset: 0, hits };
    }
    case "start_archive_search": {
      const id = ++nomorPekerjaan;
      void tidur(300).then(() => {
        void emit("archive://hit", { id, hits: hitsSample(String((args as { kw?: string }).kw ?? "")).slice(4) });
        void emit("archive://done", { id, ok: true, dibatalkan: false, tidak_lengkap: false, total: 40, pesan: null });
      });
      return { id };
    }
    case "cancel_archive_search":
    case "cancel_move":
      return true;
    case "plan_move":
      return { dest_dir: "E:\\Arsip Kerja\\Contoh", instant: 0, copy: 6, copy_bytes: 1_181_116_006, est_secs: 14, space_ok: true, blocked: null };
    case "move_items":
    case "quarantine_items":
      void emit("move://progress", { selesai: 3, total: 3 });
      return laporan(args.paths as string[]);
    case "delete_items": {
      const paths = args.paths as string[];
      if (paths.some((p) => /\\windows(\\|$)/i.test(p))) throw galat("terlindungi", "Area terlindungi: item ini tidak bisa dihapus atau dipindahkan.");
      if (!fSiap && false) await tidur(0);
      return laporan(paths);
    }
    case "recent_destinations":
      return ["E:\\Arsip Kerja\\Contoh", "D:\\Contoh\\Cadangan"];
    case "pick_folder":
      return "D:\\Contoh\\Folder Pilihan";
    case "empty_recycle_bin":
      await tidur(400);
      return { freed: Math.round(2.4 * 1024 ** 3), bytes: Math.round(2.3 * 1024 ** 3), peringatan: null };
    case "empty_quarantine":
      return { freed: null, bytes: 1_181_116_006, peringatan: "Ruang kosong drive tidak bisa diukur ulang." };
    case "history": {
      const semua = historySample();
      return { total: semua.length, items: semua.slice(Number(args.offset ?? 0), Number(args.offset ?? 0) + Number(args.limit ?? 100)) };
    }
    case "history_items":
      return { total: 6, items: Array.from({ length: 6 }, (_, i) => opSample(i)) };
    case "undo":
      return laporan(["a"]);
    case "preview":
      return pratinjau(String(args.path));
    case "open_path":
      if (/\.(exe|bat|msi)$/i.test(String(args.path)) && !args.konfirmasi) throw galat("perlu_konfirmasi", "File ini bisa menjalankan kode. Buka tetap?");
      return null;
    case "reveal_path":
      return null;
    default:
      throw galat("gagal", `Perintah belum ada di mock: ${cmd}`);
  }
}

/** Memasang mock. Dipanggil sebelum React dirender. */
export function installMock(): void {
  const tema = params.get("tema");
  if (tema === "gelap") document.documentElement.dataset.theme = "dark";
  if (tema === "terang") document.documentElement.dataset.theme = "light";
  mockConvertFileSrc("windows");
  mockIPC((cmd, args) => tangani(cmd, args), { shouldMockEvents: true });
  // Drive F: "Memeriksa" beberapa detik lalu siap, supaya perubahan lewat drives://changed terlihat.
  setTimeout(() => {
    fSiap = true;
    void emit("drives://changed", driveSample(true));
  }, 8000);
  (window as unknown as Record<string, unknown>).__LEGA_MOCK__ = MOCK_SENTINEL;
  console.info("[Lega] Mock Tauri aktif: data sintetis, tidak ada berkas nyata yang disentuh.");
}
