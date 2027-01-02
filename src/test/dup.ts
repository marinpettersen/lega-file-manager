/** Backend tiruan yang dikendalikan test untuk layar Duplikat. Semua nama sintetis. */
import { act } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockConvertFileSrc } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import { resetPindai, usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import { resetDup } from "../lib/dupes";
import type { DupGroup, PreviewResult, ScanInfo } from "../lib/types";
import { DRIVE_SIAP } from "./fixtures";

export const MB = 1024 ** 2;

export function grup(id: string, n = 3, size = 10 * MB, ext = "txt", o: Partial<DupGroup> = {}): DupGroup {
  const files = Array.from({ length: n }, (_, k) => ({
    path: `C:\\Contoh\\Folder ${String(k + 1).padStart(4, "0")}\\${id}.${ext}`,
    size,
    mtime: 1_790_000_000 - k * 86400,
    created: 1_780_000_000 + k * 86400,
    protected: false,
  }));
  return {
    id, size, savings: size * (n - 1), files_total: n, files,
    keep: { terlama: files[0].path, terbaru: files[n - 1].path, path_terpendek: files[Math.min(1, n - 1)].path },
    ...o,
  };
}

export const pindaian = (root: string, o: Partial<ScanInfo> = {}): ScanInfo => ({
  root, versi: 1, files: 100, bytes: 100 * MB, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 0, waktu: 1_797_000_000, ...o,
});

export const meta = (note = "Tidak ada pratinjau untuk jenis file ini"): PreviewResult => ({ preview: { kind: "Meta", note }, ukuran: 10 * MB, mtime: 1_790_000_000, jenis: "teks" });

export function tunda<T>() {
  let selesai!: (v: T) => void;
  let gagal!: (e: unknown) => void;
  const janji = new Promise<T>((a, b) => ((selesai = a), (gagal = b)));
  return { janji, selesai, gagal };
}

export const tb = {
  panggilan: [] as [string, Record<string, unknown>][],
  scans: [] as ScanInfo[],
  timpa: {} as Record<string, (a: Record<string, unknown>) => unknown>,
  /** Isi yang dijawab `dup_groups` (seperti backend: terurut penghematan). */
  server: [] as DupGroup[],
  berjalan: false,
  nomor: 0,
  dipanggil: (cmd: string) => tb.panggilan.filter(([c]) => c === cmd).map(([, a]) => a),
};

export function pasang() {
  tb.panggilan = [];
  tb.timpa = {};
  tb.server = [];
  tb.berjalan = false;
  tb.nomor = 0;
  tb.scans = [pindaian("C:\\")];
  resetPindai();
  resetDup();
  useApp.setState({ drives: [DRIVE_SIAP], drivesError: null, selectedDrive: "C:\\", screen: "duplikat", status: null, statusError: null, historyCount: null, toasts: [], scanRequest: null });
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
        case "start_dupes": return { id: ++tb.nomor };
        case "pause_dupes":
        case "cancel_dupes": return true;
        case "dup_groups": {
          const semua = [...tb.server].sort((x, y) => y.savings - x.savings || y.size - x.size);
          const offset = Number(a.offset ?? 0);
          return { total: semua.length, total_savings: semua.reduce((s, g) => s + g.savings, 0), berjalan: tb.berjalan, id: tb.berjalan ? tb.nomor : null, dijeda: false, groups: semua.slice(offset, offset + Math.min(Number(a.limit ?? 50), 200)) };
        }
        case "preview": return meta();
        case "open_path":
        case "reveal_path": return null;
        case "start_scan": return { id: 900 };
        default: throw { kode: "gagal", pesan: cmd };
      }
    },
    { shouldMockEvents: true },
  );
  usePindai.setState({ scans: tb.scans });
}

/** Menunggu mikrotask dan timer pendek (penggabungan event grup). */
export const jeda = (ms = 120) => act(() => new Promise<void>((r) => setTimeout(r, ms)));

export async function kirim(nama: string, payload: unknown) {
  await act(async () => {
    await emit(nama, payload);
  });
}
export const kirimGrup = async (id: number, ...g: DupGroup[]) => {
  for (const x of g) await kirim("dupes://group", { id, group: x });
  await jeda();
};
export const progres = (id: number, o: Record<string, number> = {}) =>
  kirim("dupes://progress", { id, done: 1, total: 2, skipped: 0, files_done: 1604, files_total: 3880, fraction: 0.41, ...o });
export const selesai = async (id: number, o: Record<string, unknown> = {}) => {
  await kirim("dupes://done", { id, ok: true, dibatalkan: false, basi: false, groups: tb.server.length, skipped: null, pesan: null, ...o });
  await jeda();
};
