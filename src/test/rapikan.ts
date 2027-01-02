/** Backend tiruan yang dikendalikan test untuk layar Rapikan. Semua nama sintetis. */
import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import { act } from "@testing-library/react";
import { resetRapikan } from "../lib/rapikan";
import { resetPindai, usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import type { Hit, MovePlan, OpReport, PreviewResult, ScanInfo, SearchOpts } from "../lib/types";
import { DRIVE_SIAP } from "./fixtures";

export const MB = 1024 ** 2;

export function hit(path: string, o: Partial<Hit> = {}): Hit {
  return { root: "C:\\", id: 2, path, is_dir: false, size: 10 * MB, group: "nama", score: 1, archive_hits: 0, archive_note: null, relevant: (o.group ?? "nama") === "nama", protected: false, unreadable: false, tidak_lengkap: false, ...o };
}
export const arsip = (path: string, o: Partial<Hit> = {}): Hit => hit(path, { group: "arsip", archive_hits: 2, relevant: false, ...o });

export const pindaian = (root: string): ScanInfo => ({ root, versi: 1, files: 100, bytes: 100 * MB, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 0, waktu: 1_797_000_000 });

export const meta = (): PreviewResult => ({ preview: { kind: "Meta", note: "Tidak ada pratinjau untuk jenis file ini" }, ukuran: 10 * MB, mtime: 1_790_000_000, jenis: "teks" });

export const rencana = (o: Partial<MovePlan> = {}): MovePlan => ({ dest_dir: "D:\\Tujuan", instant: 0, copy: 0, copy_bytes: 0, est_secs: 0, space_ok: true, blocked: null, dest_exists: false, ...o });

export const laporan = (paths: string[], o: Partial<OpReport> = {}): OpReport => ({
  op_id: 7,
  done: paths.map((p) => ({ from: p, to: `D:\\Tujuan\\${p.slice(p.lastIndexOf("\\") + 1)}`, size: MB, ok: true, error: null, dipulihkan: null })),
  skipped: [], bytes: paths.length * MB, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: [], pohon_dibuang: [], ...o,
});

export const tb = {
  panggilan: [] as [string, Record<string, unknown>][],
  scans: [] as ScanInfo[],
  timpa: {} as Record<string, (a: Record<string, unknown>) => unknown>,
  /** Hasil nama yang dijawab `search`, sudah terurut seperti backend. */
  nama: (() => []) as (kw: string, o: SearchOpts) => Hit[],
  nomor: 0,
  /** id pemeriksaan arsip terakhir. */
  arsip: 0,
  dipanggil: (cmd: string) => tb.panggilan.filter(([c]) => c === cmd).map(([, a]) => a),
};

export function pasang() {
  tb.panggilan = [];
  tb.timpa = {};
  tb.nama = () => [];
  tb.nomor = 0;
  tb.arsip = 0;
  tb.scans = [pindaian("C:\\")];
  resetPindai();
  resetRapikan();
  useApp.setState({ drives: [DRIVE_SIAP], drivesError: null, selectedDrive: "C:\\", screen: "rapikan", status: null, statusError: null, historyCount: null, toasts: [], scanRequest: null });
  mockConvertFileSrc("windows");
  mockIPC(
    (cmd, args?: InvokeArgs) => {
      const a = (args ?? {}) as Record<string, unknown>;
      tb.panggilan.push([cmd, a]);
      if (tb.timpa[cmd]) return tb.timpa[cmd](a);
      switch (cmd) {
        case "list_drives": return [DRIVE_SIAP];
        case "app_status": return { versi: "t", riwayat_tersedia: true, riwayat_pesan: null };
        case "history": return { total: 0, items: [] };
        case "list_scans": return tb.scans;
        case "search": {
          const semua = tb.nama(String(a.kw), a.opts as SearchOpts);
          const offset = Number(a.offset ?? 0);
          return { id: ++tb.nomor, hasil: 1, total: semua.length, per_kelompok: { nama: 0, mirip: 0, arsip: 0 }, offset, hits: semua.slice(offset, offset + Math.min(Number(a.limit ?? 500), 2000)) };
        }
        case "start_archive_search": return { id: (tb.arsip = ++tb.nomor) };
        case "cancel_archive_search": return true;
        case "preview": return meta();
        case "recent_destinations": return [];
        case "pick_folder": return "D:\\Induk";
        case "plan_move": return rencana({ instant: (a.paths as string[]).length });
        case "move_items": return laporan(a.paths as string[]);
        case "cancel_move": return true;
        case "undo": return laporan(["C:\\x"]);
        case "open_path":
        case "reveal_path": return null;
        default: throw { kode: "gagal", pesan: cmd };
      }
    },
    { shouldMockEvents: true },
  );
  usePindai.setState({ scans: tb.scans });
}

export const jeda = (ms = 20) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
export async function kirim(nama: string, payload: unknown) {
  await act(async () => {
    await emit(nama, payload);
  });
}
/** Pemeriksaan arsip selesai: batch hit lalu `done`. */
export async function arsipSelesai(hits: Hit[], o: Record<string, unknown> = {}, id = tb.arsip) {
  if (hits.length) await kirim("archive://hit", { id, hits });
  await kirim("archive://done", { id, ok: true, dibatalkan: false, tidak_lengkap: false, total: hits.length, pesan: null, ...o });
  await jeda();
}
