/** Backend tiruan untuk alur hapus, Riwayat, dan urungkan. Semua nama sintetis. */
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import { act, fireEvent, screen, within } from "@testing-library/react";
import { resetRapikan } from "../lib/rapikan";
import { resetPindai, usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import { resetDup } from "../lib/dupes";
import { resetPeta } from "../screens/PetaDisk";
import { susunTampilan, type Permintaan } from "../dev/tampilan";
import type { BigFile, Child, HistoryRow, OpItem, OpReport, ScanInfo } from "../lib/types";
import { DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "./fixtures";

export const GB = 1024 ** 3;
export const anak = (o: Partial<Child> & { id: number; name: string }): Child => ({
  is_dir: false, size: GB, files: 1, mtime: 1_797_000_000, category: "doc", share: 0.2, other_count: 0, link: false, unreadable: false, protected: false, tidak_lengkap: false, alasan: null, indeks: null, ...o,
});
export const ISI: Child[] = [
  anak({ id: 2, name: "Proyek Aurora", is_dir: true, files: 12_000, size: 6 * GB, share: 0.6 }),
  anak({ id: 3, name: "rekaman.mp4", size: 3 * GB, share: 0.3, category: "media" }),
  anak({ id: 4, name: "Sistem Contoh", is_dir: true, size: GB, share: 0.1, protected: true }),
];
export const BESAR: BigFile[] = [
  { root: "C:\\", id: 1, path: "C:\\Contoh\\rekaman.mp4", size: 3 * GB, kind: "video", mtime: null, protected: false },
  { root: "C:\\", id: 2, path: "C:\\Contoh\\cakram.iso", size: 2 * GB, kind: "imagedisk", mtime: null, protected: false },
  { root: "C:\\", id: 3, path: "C:\\Contoh\\halaman.sys", size: GB, kind: "lainnya", mtime: null, protected: true },
];

export const item = (from: string, o: Partial<OpItem> = {}): OpItem => ({ from, to: null, size: GB, ok: true, error: null, dipulihkan: null, ...o });
export const lapor = (paths: string[], o: Partial<OpReport> = {}): OpReport => ({
  op_id: 7, done: paths.map((p) => item(p)), skipped: [], bytes: paths.length * GB, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: [], pohon_dibuang: [], ...o,
});
export const entri = (id: number, o: Partial<HistoryRow> = {}): HistoryRow => ({
  id, time: 1_797_000_000 + id, jenis: "recycle", tujuan: null, status: "selesai", alasan: null, size: GB, item_total: 1, item_ok: 1,
  bisa_diurungkan: true, bisa_dikosongkan: false, sampel: [item(`C:\\Contoh\\berkas-${id}.txt`)], ...o,
});

export const tb = {
  panggilan: [] as [string, Record<string, unknown>][],
  timpa: {} as Record<string, (a: Record<string, unknown>) => unknown>,
  riwayat: [] as HistoryRow[],
  scans: [] as ScanInfo[],
  dipanggil: (cmd: string) => tb.panggilan.filter(([c]) => c === cmd).map(([, a]) => a),
};
/** Perintah yang mengubah disk. */
export const UBAH = ["delete_items", "delete_duplicates", "quarantine_items", "undo", "empty_recycle_bin", "empty_quarantine", "move_items"];
export const perubahan = () => tb.panggilan.filter(([c]) => UBAH.includes(c));

export function pasang() {
  tb.panggilan = [];
  tb.timpa = {};
  tb.riwayat = [];
  tb.scans = [{ root: "C:\\", versi: 1, files: 100, bytes: 10 * GB, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 0, waktu: 1_797_000_000 }];
  resetPindai();
  resetPeta();
  resetRapikan();
  resetDup();
  useApp.setState({ drives: null, drivesError: null, selectedDrive: null, screen: "peta", status: null, statusError: null, historyCount: null, toasts: [], scanRequest: null });
  mockConvertFileSrc("windows");
  mockIPC(
    (cmd, args?: InvokeArgs) => {
      const a = (args ?? {}) as Record<string, unknown>;
      tb.panggilan.push([cmd, a]);
      if (tb.timpa[cmd]) return tb.timpa[cmd](a);
      switch (cmd) {
        case "list_drives":
        case "refresh_drives": return [DRIVE_SIAP, DRIVE_TANPA_RECYCLE];
        case "app_status": return { versi: "t", riwayat_tersedia: true, riwayat_pesan: null };
        case "history": {
          const offset = Number(a.offset ?? 0);
          return { total: tb.riwayat.length, items: tb.riwayat.slice(offset, offset + Number(a.limit ?? 100)) };
        }
        case "operation_contents": {
          const e = tb.riwayat.find((x) => x.id === a.op_id);
          if (!e) throw { kode: "entri_tidak_ada", pesan: "Entri riwayat tidak ditemukan" };
          return { jumlah: e.item_total, berkas: e.item_total, bytes: e.size, sampel: e.sampel, sidik: `${e.id}-${e.item_total}`, tak_terbaca: [], ditambah: 0, hilang: 0, ubah_di: null, ukuran_beda: false };
        }
        case "history_items": return { total: 2, items: [item("C:\\Contoh\\satu.txt"), item("C:\\Contoh\\dua.txt", { ok: false, error: "Sedang dipakai" })] };
        case "list_scans": return tb.scans;
        case "view_children":
          return { root: "C:\\", versi: 1, crumbs: [[1, "C:\\"]], node: 1, unreadable: 0, node_unreadable: false, sebab_tak_terbaca: null, ...susunTampilan(ISI, { sort: "size", desc: true, ...(a as unknown as Partial<Permintaan>) }) };
        case "top_files": return { total: BESAR.length, items: BESAR };
        case "delete_items":
        case "quarantine_items": return lapor(a.paths as string[]);
        case "undo": return lapor(["C:\\Contoh\\berkas.txt"]);
        case "empty_recycle_bin": return { freed: 2_500_000_000, bytes: 2_469_606_195, peringatan: null };
        case "empty_quarantine": return { freed: null, bytes: GB, peringatan: null };
        default: throw { kode: "gagal", pesan: cmd };
      }
    },
    { shouldMockEvents: true },
  );
  usePindai.setState({ scans: tb.scans });
}

export const jeda = (ms = 20) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
export const klik = async (el: Element, init?: MouseEventInit) => {
  await act(async () => void fireEvent.click(el, init));
};
export const tekan = async (key: string, o: KeyboardEventInit = {}, target: Element | null = null) => {
  await act(async () => void fireEvent.keyDown(target ?? document.activeElement ?? document.body, { key, ...o }));
};
export const bilah = () => screen.getByRole("contentinfo");
export const tombolHapus = () => within(bilah()).getByRole("button", { name: /^Hapus/ });
export const adaDialog = () => screen.queryByRole("dialog") ?? screen.queryByRole("alertdialog");
export const toastAkhir = () => useApp.getState().toasts.at(-1)!;
