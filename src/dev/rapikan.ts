/**
 * Backend tiruan untuk layar Rapikan. Meniru perilaku backend (halaman, kelompok, area terlindungi, urungkan); semua data
 * sintetis dan TIDAK ada berkas nyata yang dipindahkan.
 *
 *   ?layar=rapikan              buka Rapikan dengan kata kunci contoh
 *   &kw=...                     kata kunci lain ("" = belum mengetik)
 *   &rapikan=mencari|gagal|kosong|banyak|terpotong|arsip|memeriksa|batal|pratinjau|arsipdibuka
 *   &rapikan=dialog|salin|ruang|tidaktahu|blokir|progres|ringkasan|adafolder
 */
import { emit } from "@tauri-apps/api/event";
import { normalisasi, rentangCocok } from "../lib/cocok";
import { cekNamaFolder } from "../lib/namaFolder";
import type { Dest, Hit, MovePlan, OpReport, PreviewResult, SearchOpts } from "../lib/types";
import { pratinjauContoh } from "./dup";

const MB = 1024 ** 2;
const galat = (kode: string, pesan: string) => ({ kode, pesan });
const tidur = (ms: number) => new Promise((r) => setTimeout(r, ms));
const nama = (p: string) => p.slice(p.lastIndexOf("\\") + 1);

let id = 500;

function item(path: string, size: number, o: Partial<Hit> = {}): Hit {
  return { root: `${path.slice(0, 2)}\\`, id: ++id, path, is_dir: false, size: Math.round(size * MB), group: "nama", score: 1, archive_hits: 0, archive_note: null, relevant: (o.group ?? "nama") === "nama", protected: false, unreadable: false, tidak_lengkap: false, ...o };
}

const DASAR: Hit[] = [
  item("C:\\Contoh\\Proyek Zeta", 612, { is_dir: true }),
  item("C:\\Contoh\\Proyek Zeta\\zeta rencana.docx", 0.4),
  item("C:\\Contoh\\Laporan\\zeta_notulen rapat koordinasi (revisi 2).docx", 1.2),
  item("C:\\Contoh\\Arsip 2024\\zeta_notulen rapat koordinasi (revisi 2).docx", 1.1),
  item("C:\\Contoh\\Unduhan\\Zéta anggaran.xlsx", 2.4),
  item("C:\\Contoh\\Unduhan\\zeta catatan.txt", 0.02),
  item("C:\\Contoh\\Unduhan\\zeta cadangan.zip", 184),
  item("C:\\Windows\\Temp\\zeta.log", 3, { protected: true }),
  item("C:\\Contoh\\Aplikasi\\node_modules\\penata\\normalizeTailwind.js", 0.003, { relevant: false }),
  item("C:\\Contoh\\Aplikasi\\node_modules\\rumus\\zeta.js", 0.005, { relevant: false }),
  item("C:\\Contoh\\Media\\zetta.pdf", 8, { group: "mirip", score: 0.93 }),
  item("C:\\Contoh\\Media\\ze-ta rekap.xlsx", 0.9, { group: "mirip", score: 0.95 }),
];

const ARSIP: Hit[] = [
  item("C:\\Contoh\\Unduhan\\zeta cadangan.zip", 184, { group: "arsip", archive_hits: 3, relevant: false }),
  item("C:\\Contoh\\Cadangan\\ekspor lama.zip", 420, { group: "arsip", archive_hits: 12, relevant: false }),
  item("C:\\Contoh\\Cadangan\\foto kegiatan.7z", 260, { group: "arsip", archive_hits: 1, relevant: false }),
  item("C:\\Contoh\\Cadangan\\rahasia.zip", 12, { group: "arsip", archive_note: "Terkunci", relevant: false }),
  item("C:\\Contoh\\Cadangan\\unduhan putus.zip", 4, { group: "arsip", archive_note: "Rusak", relevant: false }),
  item("C:\\Contoh\\Cadangan\\surel.tar", 96, { group: "arsip", archive_note: "Tidak bisa dibuka", relevant: false }),
  item("C:\\Contoh\\Cadangan\\mesin virtual.7z", 2048, { group: "arsip", archive_note: "Tidak bisa dibuka", relevant: false }),
];

const banyak = (n: number): Hit[] => Array.from({ length: n }, (_, i) => item(`C:\\Contoh\\Data ${Math.floor(i / 100)}\\zeta ${String(i).padStart(5, "0")}.txt`, 0.1));

/** Item itu sendiri atau folder yang memuatnya sudah dipindahkan. */
const ikutPergi = (pergi: Set<string>, path: string) => pergi.has(path) || [...pergi].some((p) => path.startsWith(`${p}\\`));

export function mockRapikan(cara: string | null) {
  let pindah: { op: number; paths: string[] }[] = [];
  let batalArsip = false;
  let batalPindah = false;
  let nomor = 0;
  const data = cara === "banyak" ? banyak(10_000) : cara === "terpotong" ? banyak(20_500) : DASAR;
  const hilang = () => new Set(pindah.flatMap((p) => p.paths));

  function cari(kw: string, o: SearchOpts): Hit[] {
    const k = normalisasi(kw.trim());
    // Contoh hanya berisi "zeta" dan variannya.
    const cocok = k && (cara === "kosong" ? false : "zeta".includes(k));
    if (!cocok) return [];
    const pergi = hilang();
    return data
      .filter((h) => !ikutPergi(pergi, h.path))
      .filter((h) => (o.fuzzy || h.group !== "mirip") && (o.kind === "semua" || (o.kind === "folder") === h.is_dir))
      .filter((h) => !o.drives || o.drives.includes(h.root))
      .sort((a, b) => a.group.localeCompare(b.group) * -1 || Number(b.relevant) - Number(a.relevant) || b.score - a.score || a.path.localeCompare(b.path));
  }

  function rencana(paths: string[], dest: Dest): MovePlan {
    const dir = dest.jenis === "ada" ? dest.path : `${dest.induk.replace(/\\+$/, "")}\\${dest.nama}`;
    const salahNama = dest.jenis === "baru" ? cekNamaFolder(dest.nama) : null;
    const blocked = salahNama ?? (cara === "blokir" ? "Folder tujuan tidak ditemukan" : paths.some((p) => dir.toLowerCase().startsWith(`${p.toLowerCase()}\\`)) ? "Folder tujuan berada di dalam item yang dipindahkan" : null);
    const kosong = { dest_dir: dir, instant: 0, copy: 0, copy_bytes: 0, est_secs: 0, space_ok: null, blocked, dest_exists: dest.jenis === "ada" || cara === "adafolder" };
    if (blocked) return kosong;
    const perlu = paths.filter((p) => p.slice(0, p.lastIndexOf("\\")).toLowerCase() !== dir.toLowerCase());
    const antarDrive = cara === "salin" || cara === "ruang" || cara === "tidaktahu";
    const salin = perlu.filter((p) => antarDrive || p[0].toLowerCase() !== dir[0].toLowerCase());
    const bytes = salin.reduce((n, p) => n + (data.find((h) => h.path === p)?.size ?? 0), 0);
    const space_ok = salin.length === 0 ? true : cara === "tidaktahu" ? null : cara !== "ruang";
    return { ...kosong, instant: perlu.length - salin.length, copy: salin.length, copy_bytes: bytes, est_secs: Math.ceil(bytes / (60 * MB)), space_ok };
  }

  async function pindahkan(paths: string[]): Promise<OpReport> {
    if (paths.some((p) => data.find((h) => h.path === p)?.protected)) throw galat("terlindungi", "Area terlindungi tidak bisa dihapus atau dipindahkan. Tidak ada yang diubah.");
    batalPindah = false;
    const ukuran = (p: string) => data.find((h) => h.path === p)?.size ?? 0;
    const total = paths.reduce((n, p) => n + ukuran(p), 0);
    let byte = 0;
    let i = 0;
    for (; i < paths.length && !batalPindah; i++) {
      // "progres" berhenti di tengah item pertama supaya dialognya bisa dilihat.
      if (cara === "progres") {
        void emit("move://progress", { selesai: Math.floor(total / 2), total, item_selesai: 0, item_total: paths.length });
        await tidur(600_000);
      }
      await tidur(Math.min(150, 2000 / paths.length));
      byte += ukuran(paths[i]);
      void emit("move://progress", { selesai: byte, total, item_selesai: i + 1, item_total: paths.length });
    }
    const gagal = cara === "ringkasan" ? paths.slice(1, 2) : [];
    const sisa = cara === "ringkasan" ? paths.slice(-1) : paths.slice(i);
    const beres = paths.slice(0, i).filter((p) => !gagal.includes(p) && !sisa.includes(p));
    const op = ++nomor;
    pindah.push({ op, paths: beres });
    return {
      op_id: op,
      done: beres.map((p) => ({ from: p, to: `D:\\Contoh\\Tujuan\\${nama(p)}`, size: data.find((h) => h.path === p)?.size ?? 0, ok: true, error: null, dipulihkan: null })),
      skipped: [
        ...gagal.map((path) => ({ path, kode: "dipakai" as const, pesan: "Sedang dipakai aplikasi lain." })),
        ...sisa.map((path) => ({ path, kode: "gagal" as const, pesan: "Dibatalkan" })),
      ],
      bytes: beres.reduce((n, p) => n + (data.find((h) => h.path === p)?.size ?? 0), 0),
      renamed: [], journal_error: null, dibatalkan: sisa.length > 0, perlu_pindai_ulang: [], pohon_dibuang: [],
    };
  }

  return {
    async tangani(cmd: string, a: Record<string, unknown>): Promise<unknown> {
      switch (cmd) {
        case "search": {
          if (cara === "mencari") await tidur(3_600_000);
          if (cara === "gagal") throw galat("gagal", "Pencarian tidak bisa dijalankan.");
          const hits = cari(String(a.kw), a.opts as SearchOpts);
          const offset = Number(a.offset ?? 0);
          return { id: ++id, hasil: nomor + 1, total: hits.length, per_kelompok: { nama: 0, mirip: 0, arsip: 0 }, offset, hits: hits.slice(offset, offset + Math.min(Number(a.limit ?? 500), 2000)) };
        }
        case "start_archive_search": {
          const n = ++id;
          batalArsip = false;
          const pergi = hilang();
          const hits = cari(String(a.kw), a.opts as SearchOpts).length ? ARSIP.filter((h) => !ikutPergi(pergi, h.path)) : [];
          void (async () => {
            for (let i = 1; i <= 12 && !batalArsip; i++) {
              await tidur(cara === "memeriksa" ? 200 : 40);
              void emit("archive://progress", { id: n, selesai: i, total: 12 });
              if (cara === "memeriksa" && i === 5) while (!batalArsip) await tidur(100);
            }
            const batal = batalArsip || cara === "batal";
            void emit("archive://hit", { id: n, hits: batal ? hits.slice(0, 2) : hits });
            void emit("archive://done", { id: n, ok: !batal, dibatalkan: batal, tidak_lengkap: batal, total: hits.length, pesan: null });
          })();
          return { id: n };
        }
        case "cancel_archive_search":
          batalArsip = true;
          return true;
        case "plan_move":
          return rencana(a.paths as string[], a.dest as Dest);
        case "move_items":
          return pindahkan(a.paths as string[]);
        case "cancel_move":
          batalPindah = true;
          return true;
        case "undo": {
          const e = pindah.find((p) => p.op === a.op_id);
          pindah = pindah.filter((p) => p !== e);
          return {
            op_id: ++nomor,
            done: (e?.paths ?? []).map((p) => ({ from: p, to: p, size: 0, ok: true, error: null, dipulihkan: null })),
            skipped: [], bytes: 0, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: [], pohon_dibuang: [],
          } satisfies OpReport;
        }
        default:
          throw galat("gagal", `Perintah belum ada di mock: ${cmd}`);
      }
    },
    /** Pratinjau contoh dengan kata kunci tersorot; arsip berisi entri yang cocok. */
    pratinjau(path: string, kw?: string, entry?: string): PreviewResult {
      const teks = (content: string): PreviewResult => {
        const ranges = kw ? rentangCocok(content, kw) : [];
        return { preview: { kind: "Teks", content, truncated: false, hits: ranges.length, ranges }, ukuran: 2048, mtime: 1_790_000_000, jenis: "teks" };
      };
      if (entry) return teks(`Catatan untuk ${entry}\nRapat zeta membahas jadwal.\nTindak lanjut zeta minggu depan.`);
      if (/\.(zip|7z|tar)$/i.test(path)) {
        const status = path.includes("rahasia") ? "Terkunci" : path.includes("putus") ? "Rusak" : /surel|mesin/.test(path) ? "TidakBisaDibuka" : "Ok";
        const entries = ["data/", "data/anggaran.csv", "data/foto/", "data/foto/kegiatan.png", "data/zeta/a.json", "data/zeta/notulen zeta.txt"].map((p) => ({ path: p, size: p.endsWith("/") ? 0 : 4096, is_dir: p.endsWith("/") }));
        return { preview: { kind: "Arsip", listing: { status, total: status === "Ok" ? entries.length : 0, entries: status === "Ok" ? entries : [] }, truncated: false }, ukuran: 184 * MB, mtime: 1_790_000_000, jenis: "arsip" };
      }
      if (path.endsWith(".txt")) return teks("Rapat mingguan zeta\nAgenda: anggaran, jadwal, dan risiko.\n\n1. Anggaran Zeta disetujui.\n2. Jadwal dimajukan satu minggu.");
      return pratinjauContoh(path, entry);
    },
  };
}
