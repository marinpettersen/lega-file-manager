/**
 * Mock API Tauri untuk dev di browser (`npm run dev` tanpa Tauri). Dipasang hanya dari `main.tsx` di balik
 * `import.meta.env.DEV && !isTauri()`, jadi tidak ikut bundel produksi (`npm run cek:bundel`). Semua data sintetis;
 * tidak ada berkas nyata yang disentuh.
 *
 * Parameter URL:
 *   ?tema=gelap|terang   paksa tema (tanpa ini mengikuti pengaturan sistem)
 *   ?riwayat=mati        app_status melaporkan Riwayat tidak tersedia
 *   ?layar=besar|duplikat|rapikan   buka File Besar, Duplikat, atau Rapikan
 *   ?rapikan=...         keadaan layar Rapikan (lihat src/dev/rapikan.ts)
 *   ?duplikat=...        keadaan pencarian duplikat (lihat src/dev/dup.ts)
 *   ?pindaian=kosong     belum ada hasil pindaian
 *   ?pindaian=usang      hasil ditandai perlu dipindai ulang (dan ada hasil folder kedua)
 *   ?pindai=lama|gagal|cabut   pindaian yang tidak selesai sendiri, gagal, atau drive-nya dicabut di tengah jalan
 *   ?drive=D:|F:|Z:      drive terpilih saat mulai (F: memeriksa 8 detik, Z: tidak tersedia)
 *   ?galeri              tampilkan galeri komponen (src/dev/Galeri.tsx) alih-alih layar
 */
import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import type { BigFile, ChildrenView, OpReport, ScanInfo } from "../lib/types";
import { useDup } from "../lib/dupes";
import { setKataKunci, useRapikan } from "../lib/rapikan";
import { usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import { alamatContoh, mockDuplikat, pratinjauContoh } from "./dup";
import { mockRapikan } from "./rapikan";
import { susunTampilan, type Permintaan } from "./tampilan";
import { MOCK_SENTINEL, bigFilesSample, FOLDER, driveSample, historySample, longPath, opSample } from "./data";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const galat = (kode: string, pesan: string) => ({ kode, pesan });
const tidur = (ms: number) => new Promise((r) => setTimeout(r, ms));

let nomorPekerjaan = 100;
let fSiap = false;
let pindaiBatal = false;
let cabut = false;

const hasil = (root: string, o: Partial<ScanInfo> = {}): ScanInfo => ({
  root, versi: 1, files: 412_380, bytes: 142 * 1024 ** 3, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 3, waktu: Math.floor(Date.now() / 1000) - 130, ...o,
});
const usang = params.get("pindaian") === "usang";
let pindaian: ScanInfo[] =
  params.get("pindaian") === "kosong" ? [] : [...(usang ? [hasil("C:\\Contoh\\Folder Kerja", { waktu: 1 })] : []), hasil("C:\\", { perlu_pindai_ulang: usang })];
const daftarDrive = () => driveSample(fSiap).filter((d) => !cabut || d.root !== "C:\\");

function isiFolder(root: string, node: number, q: Permintaan): ChildrenView {
  const f = FOLDER[node];
  if (!f) throw galat("node_tidak_ada", "Folder ini sudah tidak ada di hasil pindaian.");
  const crumbs: [number, string][] = [];
  for (let n: number | null = node; n !== null; n = FOLDER[n].induk) crumbs.unshift([n, n === 1 ? root : FOLDER[n].nama]);
  return { root, versi: 1, crumbs, node, unreadable: node === 1 || node === 5 ? 3 : node === 52 ? 2 : node === 521 ? 1 : 0, node_unreadable: false, sebab_tak_terbaca: node === 1 || node === 5 || node === 52 || node === 521 ? "Akses ditolak" : null, ...susunTampilan(f.anak, q) };
}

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
  const cara = params.get("pindai");
  const langkah = cara === "lama" ? 100_000 : 30;
  for (let i = 1; i <= langkah && !pindaiBatal; i++) {
    await tidur(100);
    files += 14_000 + i * 37;
    bytes += 1_900_000_000;
    if (cara === "gagal" && i === 8) {
      void emit("scan://done", { id, ok: false, dibatalkan: false, pesan: "Folder tidak bisa dibuka (akses ditolak).", root: path, files: null, bytes: null });
      return;
    }
    if (cara === "cabut" && i === 8) {
      cabut = true;
      void emit("drives://changed", daftarDrive());
    }
    if (cara === "lama" && i > 30) {
      await tidur(60_000);
    }
    void emit("scan://progress", { id, files, bytes, current: i % 5 === 0 ? longPath(path, i) : `${path.replace(/\\+$/, "")}\\Contoh\\Folder ${i}\\Subfolder é ${i}`, elapsed_ms: i * 100 });
  }
  await tidur(100);
  if (!pindaiBatal) pindaian = [...pindaian.filter((s) => s.root !== path), hasil(path, { waktu: Math.floor(Date.now() / 1000) })];
  void emit("scan://done", { id, ok: !pindaiBatal, dibatalkan: pindaiBatal, pesan: null, root: path, files: pindaiBatal ? null : files, bytes: pindaiBatal ? null : bytes });
}

const duplikat = mockDuplikat(params.get("duplikat"));
const rapikan = mockRapikan(params.get("rapikan"));

async function tangani(cmd: string, a: InvokeArgs | undefined): Promise<unknown> {
  const args = (a ?? {}) as Record<string, unknown>;
  switch (cmd) {
    case "list_drives":
    case "refresh_drives":
      return daftarDrive();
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
      return pindaian;
    case "view_children":
      return isiFolder(String(args.root), Number(args.node ?? 1), args as unknown as Permintaan);
    case "unreadable_list":
      return {
        total: 3,
        items: [
          { path: "C:\\Contoh\\Folder Terkunci", reason: "Akses ditolak" },
          { path: "C:\\Contoh\\Basis Data\\indeks.db", reason: "Sedang dipakai" },
          { path: longPath("C:\\", 4), reason: "Akses ditolak" },
        ],
      };
    case "top_files": {
      const kind = args.kind as BigFile["kind"] | null;
      const semua = pindaian.length ? bigFilesSample(600).filter((f) => f.size >= Number(args.min_size) && (!kind || f.kind === kind)) : [];
      return { total: semua.length, items: semua.slice(0, Math.min(Number(args.limit ?? 500), 500)) };
    }
    case "start_dupes":
      return duplikat.mulai();
    case "pause_dupes":
      return duplikat.jeda(Boolean(args.paused));
    case "cancel_dupes":
      return duplikat.batal();
    case "dup_groups":
      return duplikat.halaman(Number(args.offset ?? 0), Number(args.limit ?? 50));
    case "delete_duplicates":
      return laporan(["a", "b", "c"]);
    case "search":
    case "start_archive_search":
    case "cancel_archive_search":
    case "plan_move":
    case "move_items":
    case "cancel_move":
      return rapikan.tangani(cmd, args);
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
      return rapikan.tangani(cmd, args);
    case "preview": {
      const path = String(args.path);
      const entry = args.entry ? String(args.entry) : undefined;
      return useApp.getState().screen === "rapikan" ? rapikan.pratinjau(path, args.kw ? String(args.kw) : undefined, entry) : pratinjauContoh(path, entry);
    }
    case "open_path":
      if (/\.(exe|bat|msi)$/i.test(String(args.path)) && !args.konfirmasi) throw galat("perlu_konfirmasi", "File ini bisa menjalankan kode. Buka tetap?");
      return null;
    case "reveal_path":
      return null;
    default:
      throw galat("gagal", `Perintah belum ada di mock: ${cmd}`);
  }
}

/** Membawa layar Rapikan ke keadaan yang diminta, seperti tindakan pengguna. */
function siapkanRapikan(cara: string | null): void {
  const tunggu = async (ya: () => boolean) => {
    for (let i = 0; i < 200 && !ya(); i++) await tidur(50);
  };
  void (async () => {
    await tunggu(() => Boolean(usePindai.getState().scans?.length));
    const kw = params.get("kw") ?? "zeta";
    if (!kw) return;
    if (["arsip", "memeriksa", "batal", "arsipdibuka"].includes(cara ?? "")) useRapikan.setState({ arsipOn: true });
    setKataKunci(kw);
    await tunggu(() => useRapikan.getState().nama.length > 0 && useRapikan.getState().arsip.status !== "jalan");
    const s = useRapikan.getState();
    if (cara === "pratinjau") s.pilihBaris("C:\\Contoh\\Unduhan\\zeta catatan.txt");
    if (cara === "arsip") s.pilihBaris("C:\\Contoh\\Unduhan\\zeta cadangan.zip");
    if (cara === "arsipdibuka") s.pilihBaris("C:\\Contoh\\Cadangan\\surel.tar");
    if (["dialog", "salin", "ruang", "tidaktahu", "blokir", "progres", "ringkasan", "adafolder"].includes(cara ?? "")) {
      s.setTujuan({ induk: "D:\\Contoh\\Tujuan" });
      s.bukaDialog();
      if (cara === "progres" || cara === "ringkasan") {
        const t = useRapikan.getState();
        void t.pindahkan(t.dialog!, { jenis: "baru", induk: "D:\\Contoh\\Tujuan", nama: kw });
      }
    }
  })();
}

/** Memasang mock. Dipanggil sebelum React dirender. */
export function installMock(): void {
  const tema = params.get("tema");
  if (tema === "gelap") document.documentElement.dataset.theme = "dark";
  if (tema === "terang") document.documentElement.dataset.theme = "light";
  mockConvertFileSrc("windows");
  // Skema `lega` tidak ada di browser: foto dan PDF diganti contoh sintetis.
  (window as unknown as { __TAURI_INTERNALS__: { convertFileSrc: (p: string) => string } }).__TAURI_INTERNALS__.convertFileSrc = alamatContoh;
  mockIPC((cmd, args) => tangani(cmd, args), { shouldMockEvents: true });
  const layar = params.get("layar");
  if (layar === "besar" || layar === "duplikat" || layar === "rapikan") useApp.getState().setScreen(layar);
  if (layar === "rapikan") siapkanRapikan(params.get("rapikan"));
  const cara = params.get("duplikat");
  // Seperti halaman yang dimuat ulang: pekerjaan sudah ada di backend, layar menyambungnya sendiri.
  if (cara === "muatulang") duplikat.mulai();
  else if (cara) {
    // Sesudah daftar pindaian ada, seperti pengguna menekan "Cari duplikat".
    const lepas = usePindai.subscribe((p) => {
      if (!p.scans?.length) return;
      lepas();
      void tidur(100).then(() => {
        useDup.getState().mulai();
        if (cara === "jeda") void tidur(2000).then(() => useDup.getState().jedaLanjut(true));
        if (cara === "batal") void tidur(2000).then(() => useDup.getState().batal());
      });
    });
  }
  const drive = params.get("drive");
  if (drive) useApp.getState().selectDrive(`${drive}\\`);
  // Drive F: "Memeriksa" beberapa detik lalu siap, supaya perubahan lewat drives://changed terlihat.
  setTimeout(() => {
    fSiap = true;
    void emit("drives://changed", daftarDrive());
  }, 8000);
  (window as unknown as Record<string, unknown>).__LEGA_MOCK__ = MOCK_SENTINEL;
  console.info("[Lega] Mock Tauri aktif: data sintetis, tidak ada berkas nyata yang disentuh.");
}
