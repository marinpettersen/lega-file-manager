/** State aplikasi (zustand): layar aktif, drive, status backend, toast, dan permintaan pindai dari toolbar. */
import { create } from "zustand";
import { api, on, setErrorHook, toAppError } from "./api";
import { bytesOrNA, formatCount } from "./format";
import type { AppError, DriveDto, Status } from "./types";

export type Screen = "peta" | "besar" | "duplikat" | "rapikan" | "riwayat";

export type ToastTone = "success" | "info" | "error";

/** Toast biasa. Angka besar "dibebaskan" tidak bisa dibuat dari sini: pakai `notify.dibebaskan`. */
export interface ToastInput {
  tone?: ToastTone;
  message: string;
  detail?: string;
  action?: { label: string; onClick: () => void };
  /** Milidetik sebelum hilang sendiri. 0 = tetap sampai ditutup. Bawaan 8000 (galat: tetap). */
  duration?: number;
}
export interface ToastItem extends ToastInput {
  id: string;
  tone: ToastTone;
  /** Hanya diisi `notify.dibebaskan`: angka hijau besar. */
  figure?: string;
}

export interface ScanRequest {
  path: string;
  /** Naik tiap permintaan, supaya permintaan ke path yang sama tetap terbaca sebagai permintaan baru. */
  seq: number;
}

interface AppState {
  screen: Screen;
  setScreen: (s: Screen) => void;

  drives: DriveDto[] | null;
  drivesError: AppError | null;
  /** Root drive yang dipilih (sisi kiri dan toolbar memakai nilai yang sama), mis. `C:\`. Tidak pernah berpindah sendiri. */
  selectedDrive: string | null;
  selectDrive: (root: string | null) => void;
  /** Mengganti daftar drive dan, bila belum ada pilihan, memilih drive siap pertama (sekali). */
  applyDrives: (drives: DriveDto[]) => void;
  loadDrives: () => Promise<void>;
  refreshDrives: (drive?: string) => Promise<void>;

  status: Status | null;
  statusError: AppError | null;
  loadStatus: () => Promise<void>;

  /** Jumlah entri Riwayat (lencana di menu); null = belum diketahui atau tidak tersedia. */
  historyCount: number | null;
  loadHistoryCount: () => Promise<void>;

  toasts: ToastItem[];
  pushToast: (t: ToastInput) => string;
  dismissToast: (id: string) => void;

  /** Toolbar meminta pindai; layar Memindai (Tugas 17) membacanya dan memulai `start_scan`. */
  scanRequest: ScanRequest | null;
  requestScan: (path: string) => void;
}

let nomorToast = 0;
let nomorPindai = 0;

export const useApp = create<AppState>((set, get) => ({
  screen: "peta",
  setScreen: (screen) => set({ screen }),

  drives: null,
  drivesError: null,
  selectedDrive: null,
  selectDrive: (selectedDrive) => set({ selectedDrive }),
  applyDrives: (drives) => {
    const s = get();
    const pilih = s.selectedDrive ?? drives.find((d) => d.status === "siap")?.root ?? null;
    set({ drives, drivesError: null, selectedDrive: pilih });
  },
  loadDrives: async () => {
    try {
      get().applyDrives(await api.listDrives());
    } catch (e) {
      set({ drivesError: toAppError(e) });
    }
  },
  refreshDrives: async (drive) => {
    try {
      const drives = await api.refreshDrives(drive ? { drive } : undefined);
      if (Array.isArray(drives)) get().applyDrives(drives);
    } catch (e) {
      set({ drivesError: toAppError(e) });
    }
  },

  status: null,
  statusError: null,
  loadStatus: async () => {
    try {
      set({ status: await api.appStatus(), statusError: null });
    } catch (e) {
      set({ statusError: toAppError(e) });
    }
  },

  historyCount: null,
  loadHistoryCount: async () => {
    try {
      set({ historyCount: (await api.history({ limit: 1 })).total });
    } catch {
      set({ historyCount: null });
    }
  },

  toasts: [],
  pushToast: (t) => {
    // "dibebaskan" hanya milik notify.dibebaskan (R-30): angka itu datang dari Recycle Bin yang sudah kosong dan tidak bisa
    // diurungkan. Toast biasa yang menyebutnya kehilangan tombol aksinya (gagal aman) dan dicatat; tidak pernah melempar,
    // karena pemanggil bisa berada di dalam `catch` yang galat aslinya tidak boleh tertutup.
    let action = t.action;
    if (action && (/dibebaskan/i.test(t.message) || /dibebaskan/i.test(t.detail ?? ""))) {
      console.error('pushToast: kata "dibebaskan" hanya lewat notify.dibebaskan (R-30); tombol aksi dibuang.');
      action = undefined;
    }
    const id = `toast-${++nomorToast}`;
    const { tone, message, detail, duration } = t; // `figure` dan sisa bidang liar dibuang
    set({ toasts: [...get().toasts, { id, tone: tone ?? "success", message, detail, action, duration }] });
    return id;
  },
  dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),

  scanRequest: null,
  requestScan: (path) => set({ scanRequest: { path, seq: ++nomorPindai } }),
}));

/**
 * Toast bermakna (R-30). Kedua bentuk dipisah supaya tidak bisa tercampur:
 * - `dipindahkan`: "N GB dipindahkan ke Recycle Bin" dengan Urungkan, tanpa kata "dibebaskan".
 * - `dibebaskan`: angka hijau setelah Recycle Bin/karantina dikosongkan; tanpa Urungkan karena tidak bisa diurungkan.
 */
export const notify = {
  dipindahkan(a: { bytes: number | null; items: number; tidakLengkap?: boolean; onUndo: () => void; duration?: number }): string {
    const jumlah = `${formatCount(a.items)} item`;
    const apa = a.bytes == null ? jumlah : `${a.tidakLengkap ? "Minimal " : ""}${bytesOrNA(a.bytes)}`;
    return useApp.getState().pushToast({
      message: `${apa} dipindahkan ke Recycle Bin`,
      detail: a.bytes == null ? undefined : jumlah,
      action: { label: "Urungkan", onClick: a.onUndo },
      duration: a.duration ?? 10_000,
    });
  },
  dibebaskan(a: { freed: number | null; tempat?: string; detail?: string; duration?: number }): string {
    const id = `toast-${++nomorToast}`;
    const dasar = { id, tone: "success" as const, duration: a.duration ?? 10_000 };
    const item: ToastItem =
      a.freed == null
        ? { ...dasar, message: `${a.tempat ?? "Recycle Bin"} dikosongkan. Ruang yang dibebaskan Tidak tersedia.`, detail: a.detail }
        : { ...dasar, figure: bytesOrNA(a.freed), message: "dibebaskan", detail: a.detail };
    useApp.setState({ toasts: [...useApp.getState().toasts, item] });
    return id;
  },
};

/** Drive yang dipilih sesuai daftar sekarang: `drive` null bila sudah dicabut. Tidak pernah memilihkan drive lain. */
export function selectedDriveOf(drives: DriveDto[] | null, selected: string | null): { root: string | null; drive: DriveDto | null } {
  if (!selected) return { root: null, drive: null };
  return { root: selected, drive: drives?.find((d) => d.root === selected) ?? null };
}

export function useSelectedDrive(): { root: string | null; drive: DriveDto | null } {
  const drives = useApp((s) => s.drives);
  const selected = useApp((s) => s.selectedDrive);
  return selectedDriveOf(drives, selected);
}

/**
 * Memuat daftar drive, status, dan jumlah Riwayat, lalu mengikuti `drives://changed`. Status dibaca ulang saat
 * sebuah perintah gagal dengan galat Riwayat dan saat jendela mendapat fokus. Mengembalikan fungsi pelepas.
 */
export function startAppSync(): () => void {
  const s = useApp.getState();
  void s.loadDrives();
  void s.loadStatus();
  void s.loadHistoryCount();
  const lepasEvent = on("drives://changed", (drives) => useApp.getState().applyDrives(drives));
  setErrorHook((e) => {
    if (e.kode.startsWith("riwayat_")) void useApp.getState().loadStatus();
  });
  const saatFokus = () => void useApp.getState().loadStatus();
  window.addEventListener("focus", saatFokus);
  return () => {
    lepasEvent();
    setErrorHook(null);
    window.removeEventListener("focus", saatFokus);
  };
}
