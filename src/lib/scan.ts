/**
 * State pindaian (R-5, R-6): daftar hasil yang ada di backend, pindaian yang sedang berjalan, dan hasil mana yang
 * sedang dilihat. Disimpan di luar komponen supaya pindaian tetap diikuti saat pengguna berpindah layar.
 */
import { create } from "zustand";
import { api, createJobTracker, isErrorKode, on, toAppError } from "./api";
import { driveRoot } from "./path";
import { useApp } from "./store";
import type { AppError, Events, OpReport, ScanInfo } from "./types";

export interface Berjalan {
  kunci: number;
  path: string;
  id: number | null;
  files: number;
  bytes: number;
  current: string;
  elapsedMs: number;
  mulaiMs: number;
  /** Drive yang dipilih saat pindaian dimulai: bila pengguna berpindah, hasil tidak merebut layarnya. */
  driveSaatMulai: string | null;
}

interface PindaiState {
  /** null = belum dimuat. */
  scans: ScanInfo[] | null;
  galatDaftar: AppError | null;
  /** `list_scans` sedang dibaca karena isi pohon mungkin berubah: baris yang tampil tidak boleh jadi sasaran aksi. */
  memuatDaftar: boolean;
  berjalan: Berjalan | null;
  gagal: { path: string; pesan: string } | null;
  /** Root hasil pindaian yang sedang dilihat di Peta Disk. */
  lihatRoot: string | null;
  /** Naik tiap isi pohon mungkin berubah: tampilan membaca ulang. */
  revisi: number;
  /** `dariTampilan`: diminta karena tampilan sendiri gagal dibaca; bila daftarnya juga gagal, tampilan tidak dimuat lagi. */
  muat: (dariTampilan?: boolean) => Promise<void>;
  lihat: (root: string) => void;
  mulai: (path: string) => Promise<void>;
  batal: () => void;
  tutupGagal: () => void;
  /** Dipanggil setelah operasi berkas (Tugas 18): menyesuaikan daftar hasil dengan laporannya. */
  terapkanLaporan: (laporan: OpReport) => Promise<void>;
}

const samaRoot = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** Hasil terbaru milik drive yang dipilih; tanpa pilihan, hasil terbaru dari semuanya. */
function pilihRoot(scans: ScanInfo[], drive: string | null): string | null {
  const milik = drive ? scans.filter((s) => driveRoot(s.root) === drive) : scans;
  return milik.reduce<ScanInfo | null>((a, b) => (!a || b.waktu >= a.waktu ? b : a), null)?.root ?? null;
}

type Kejadian = ({ jenis: "progres" } & Events["scan://progress"]) | ({ jenis: "selesai" } & Events["scan://done"]);

let nomor = 0;
let nomorMuat = 0;
/** Ada pembatalan yang slot backend-nya mungkin belum lepas. */
let adaBatal = false;

const pelacak = createJobTracker<Kejadian>((e) => {
  const s = usePindai.getState();
  const b = s.berjalan;
  if (!b) return;
  if (e.jenis === "progres") {
    usePindai.setState({ berjalan: { ...b, files: e.files, bytes: e.bytes, current: e.current, elapsedMs: e.elapsed_ms } });
  } else if (e.ok) {
    void selesai(b, e.root);
  } else {
    usePindai.setState({ berjalan: null, gagal: e.dibatalkan ? null : { path: b.path, pesan: e.pesan ?? "Pemindaian gagal." } });
  }
});

async function selesai(b: Berjalan, root: string) {
  await usePindai.getState().muat();
  if (usePindai.getState().berjalan?.kunci !== b.kunci) return; // dibatalkan atau digantikan selagi memuat
  adaBatal = false;
  const app = useApp.getState();
  const drive = driveRoot(root);
  const pindah = app.selectedDrive !== b.driveSaatMulai && app.selectedDrive !== drive;
  usePindai.setState((s) => ({ berjalan: null, revisi: s.revisi + 1 }));
  if (pindah) {
    app.pushToast({ message: `Pemindaian ${root} selesai.` });
    return;
  }
  if (drive && app.drives?.some((d) => d.root === drive)) app.selectDrive(drive);
  usePindai.setState({ lihatRoot: root });
}

/** `start_scan`; sesudah pembatalan, slot backend bisa masih terisi sebentar, jadi dicoba lagi. */
async function mulaiDiBackend(path: string, kunci: number) {
  for (let i = 0; ; i++) {
    try {
      return await api.startScan({ path });
    } catch (e) {
      if (!adaBatal || !isErrorKode(e, "pindai_berjalan") || i >= 50 || usePindai.getState().berjalan?.kunci !== kunci) throw e;
      await new Promise((r) => setTimeout(r, 100));
    }
  }
}

const batalkanDiBackend = () => {
  api.cancelScan().catch((e) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan }));
};

export const usePindai = create<PindaiState>((set, get) => ({
  scans: null,
  galatDaftar: null,
  memuatDaftar: false,
  berjalan: null,
  gagal: null,
  lihatRoot: null,
  revisi: 0,

  muat: async (dariTampilan = false) => {
    const n = ++nomorMuat;
    set({ memuatDaftar: true });
    try {
      const scans = await api.listScans();
      if (n !== nomorMuat) return;
      const lihat = get().lihatRoot;
      const masihAda = lihat !== null && scans.some((s) => samaRoot(s.root, lihat));
      set((s) => ({
        scans,
        galatDaftar: null,
        memuatDaftar: false,
        lihatRoot: masihAda ? lihat : pilihRoot(scans, useApp.getState().selectedDrive),
        revisi: s.revisi + 1,
      }));
    } catch (e) {
      // Daftarnya gagal dibaca, tetapi isi pohon tetap mungkin berubah: tampilan tetap membaca ulang.
      if (n === nomorMuat) set((s) => ({ galatDaftar: toAppError(e), memuatDaftar: false, revisi: s.revisi + (dariTampilan ? 0 : 1) }));
    }
  },

  lihat: (lihatRoot) => set({ lihatRoot }),

  mulai: async (path) => {
    const app = useApp.getState();
    if (get().berjalan) {
      app.pushToast({ tone: "info", message: "Pemindaian lain sedang berjalan. Batalkan dulu atau tunggu sampai selesai." });
      return;
    }
    const kunci = ++nomor;
    set({
      gagal: null,
      berjalan: { kunci, path, id: null, files: 0, bytes: 0, current: "", elapsedMs: 0, mulaiMs: Date.now(), driveSaatMulai: app.selectedDrive },
    });
    app.setScreen("peta");
    let id: number;
    try {
      id = await pelacak.begin(
        mulaiDiBackend(path, kunci).then((r) => {
          const b = get().berjalan;
          if (b?.kunci === kunci) set({ berjalan: { ...b, id: r.id } });
          return r;
        }),
      );
    } catch (e) {
      if (get().berjalan?.kunci === kunci) set({ berjalan: null, gagal: { path, pesan: toAppError(e).pesan } });
      return;
    }
    // Dibatalkan sebelum id diketahui: baru sekarang pekerjaannya pasti terdaftar di backend.
    if (id && get().berjalan?.kunci !== kunci && idBatal.delete(kunci)) batalkanDiBackend();
  },

  batal: () => {
    const b = get().berjalan;
    if (!b) return;
    adaBatal = true;
    pelacak.reset();
    set({ berjalan: null });
    if (b.id === null) idBatal.add(b.kunci);
    else batalkanDiBackend();
  },

  tutupGagal: () => set({ gagal: null }),

  // Backend sudah membuang `pohon_dibuang` dan menandai `perlu_pindai_ulang`: daftarnya cukup dibaca ulang.
  terapkanLaporan: () => get().muat(),
}));

const idBatal = new Set<number>();

/** Hanya untuk test. */
export function resetPindai(): void {
  pelacak.reset();
  idBatal.clear();
  adaBatal = false;
  nomorMuat++;
  usePindai.setState({ scans: null, galatDaftar: null, memuatDaftar: false, berjalan: null, gagal: null, lihatRoot: null, revisi: 0 });
}

/** Memuat hasil yang ada, mengikuti event pindai, permintaan pindai, dan pilihan drive. Mengembalikan pelepas. */
export function startScanSync(): () => void {
  void usePindai.getState().muat();
  const lepas = [
    on("scan://progress", (p) => pelacak.feed({ jenis: "progres", ...p })),
    on("scan://done", (p) => {
      // Pindaian yang sudah dibatalkan bisa saja keburu selesai dan mengganti pohon: daftar tetap dibaca ulang.
      if (p.ok && !pelacak.isCurrent(p.id)) void usePindai.getState().muat();
      pelacak.feed({ jenis: "selesai", ...p });
    }),
    useApp.subscribe((s, lama) => {
      if (s.scanRequest && s.scanRequest !== lama.scanRequest) void usePindai.getState().mulai(s.scanRequest.path);
      if (s.selectedDrive !== lama.selectedDrive) {
        const scans = usePindai.getState().scans;
        if (scans) usePindai.setState({ lihatRoot: pilihRoot(scans, s.selectedDrive) });
      }
    }),
  ];
  return () => lepas.forEach((f) => f());
}
