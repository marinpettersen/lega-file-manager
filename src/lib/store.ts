/** State aplikasi (zustand): layar aktif, drive, status backend, toast, dan permintaan pindai dari toolbar. */
import { create } from "zustand";
import { api, on, toAppError } from "./api";
import type { AppError, DriveDto, Status } from "./types";

export type Screen = "peta" | "besar" | "duplikat" | "rapikan" | "riwayat";

export type ToastTone = "success" | "info" | "error";
export interface ToastInput {
  tone?: ToastTone;
  /** Angka besar berwarna positif, mis. "4,2 GB" untuk "dibebaskan" (R-30). */
  figure?: string;
  message: string;
  detail?: string;
  actionLabel?: string;
  onAction?: () => void;
  /** Milidetik sebelum hilang sendiri. 0 = tetap sampai ditutup. Bawaan 8000 (galat: tetap). */
  duration?: number;
}
export interface ToastItem extends ToastInput {
  id: string;
  tone: ToastTone;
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
  /** Root drive yang dipilih di toolbar, mis. `C:\`. */
  selectedDrive: string | null;
  selectDrive: (root: string | null) => void;
  loadDrives: () => Promise<void>;
  refreshDrives: () => Promise<void>;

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
  loadDrives: async () => {
    try {
      set({ drives: await api.listDrives(), drivesError: null });
    } catch (e) {
      set({ drivesError: toAppError(e) });
    }
  },
  refreshDrives: async () => {
    try {
      const drives = await api.refreshDrives();
      if (Array.isArray(drives)) set({ drives, drivesError: null });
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
    const id = `toast-${++nomorToast}`;
    set({ toasts: [...get().toasts, { ...t, id, tone: t.tone ?? "success" }] });
    return id;
  },
  dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),

  scanRequest: null,
  requestScan: (path) => set({ scanRequest: { path, seq: ++nomorPindai } }),
}));

/** Pilihan drive di toolbar: yang dipilih bila masih siap, jika tidak drive siap pertama. */
export function effectiveDrive(drives: DriveDto[] | null, selected: string | null): DriveDto | null {
  if (!drives) return null;
  const pilih = drives.find((d) => d.root === selected && d.status === "siap");
  return pilih ?? drives.find((d) => d.status === "siap") ?? null;
}

/** Memuat daftar drive, status, dan jumlah Riwayat, lalu mengikuti `drives://changed`. Mengembalikan fungsi pelepas. */
export function startAppSync(): () => void {
  const s = useApp.getState();
  void s.loadDrives();
  void s.loadStatus();
  void s.loadHistoryCount();
  return on("drives://changed", (drives) => useApp.setState({ drives, drivesError: null }));
}
