/**
 * Pembungkus bertipe untuk semua perintah dan event backend (kontrak final Tugas 14).
 *
 * - Argumen `invoke` memakai nama snake_case persis seperti kontrak.
 * - Galat perintah selalu menjadi `LegaError` dengan `{ kode, pesan }`.
 * - Event dari pekerjaan lama mudah diabaikan lewat `createJobTracker`.
 * - Foto, PDF, video, audio dimuat lewat `fileSrc` (skema `lega`); isi arsip (`Inline`) lewat `inlineToBlobUrl`.
 */
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppError, ChildrenView, Dest, DriveDto, DupPage, Events, Freed, HistoryRow, Id, IsiOperasi, MovePlan, OpItem, OpReport, PreviewInline,
  PreviewResult, ScanInfo, SearchOpts, SearchResult, SortKey, Status, TopFiles, UnreadableList,
} from "./types";

// --- Galat ---

/** Galat perintah backend. Bentuk `{ kode, pesan }` tetap terbaca lewat properti `kode` dan `pesan`. */
export class LegaError extends Error implements AppError {
  readonly kode: string;
  readonly pesan: string;
  constructor(e: AppError) {
    super(e.pesan);
    this.name = "LegaError";
    this.kode = e.kode;
    this.pesan = e.pesan;
  }
}

/** Mengubah apa pun yang dilempar menjadi `{ kode, pesan }`. */
export function toAppError(e: unknown): AppError {
  if (e && typeof e === "object") {
    const o = e as Record<string, unknown>;
    if (typeof o.kode === "string" && typeof o.pesan === "string") return { kode: o.kode, pesan: o.pesan };
    if (e instanceof Error) return { kode: "gagal", pesan: e.message };
  }
  if (typeof e === "string") return { kode: "gagal", pesan: e };
  return { kode: "gagal", pesan: "Terjadi kesalahan yang tidak dikenal." };
}

/** Apakah galat ini punya kode tertentu (mis. `perlu_konfirmasi`)? */
export const isErrorKode = (e: unknown, kode: string): boolean => toAppError(e).kode === kode;

type PengaitGalat = (e: AppError) => void;
let pengaitGalat: PengaitGalat | null = null;

/** Mendaftarkan satu pemantau semua galat perintah (mis. store membaca ulang status saat galat Riwayat). `null` mencabut. */
export function setErrorHook(fn: PengaitGalat | null): void {
  pengaitGalat = fn;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    const galat = new LegaError(toAppError(e));
    try {
      pengaitGalat?.({ kode: galat.kode, pesan: galat.pesan });
    } catch {
      /* pemantau tidak boleh menutupi galat aslinya */
    }
    throw galat;
  }
}

// --- Perintah ---

export const api = {
  listDrives: () => call<DriveDto[]>("list_drives"),
  /** Dengan `drive`: menunggu jawaban drive itu, bukan jawaban drive mana pun yang pertama. */
  refreshDrives: (a?: { drive: string }) => call<DriveDto[]>("refresh_drives", a),

  startScan: (a: { path: string }) => call<Id>("start_scan", a),
  cancelScan: () => call<boolean>("cancel_scan"),
  listScans: () => call<ScanInfo[]>("list_scans"),
  viewChildren: (a: { root: string; node?: number | null; versi?: number; sort: SortKey; desc: boolean; offset?: number; limit?: number; pilih?: string }) => call<ChildrenView>("view_children", a),
  unreadableList: (a: { root: string; node?: number | null; versi?: number }) => call<UnreadableList>("unreadable_list", a),
  topFiles: (a: { min_size: number; kind?: string | null; limit?: number | null }) => call<TopFiles>("top_files", a),

  startDupes: (a: { min_size?: number | null } = {}) => call<Id>("start_dupes", a),
  pauseDupes: (a: { paused: boolean }) => call<boolean>("pause_dupes", a),
  cancelDupes: () => call<boolean>("cancel_dupes"),
  dupGroups: (a: { offset?: number; limit?: number } = {}) => call<DupPage>("dup_groups", a),
  deleteDuplicates: (a: { selections: { group: string; keep: string }[] }) => call<OpReport>("delete_duplicates", a),

  search: (a: { kw: string; opts: SearchOpts; offset?: number; limit?: number }) => call<SearchResult>("search", a),
  startArchiveSearch: (a: { kw: string; opts: SearchOpts }) => call<Id>("start_archive_search", a),
  cancelArchiveSearch: () => call<boolean>("cancel_archive_search"),

  planMove: (a: { paths: string[]; dest: Dest }) => call<MovePlan>("plan_move", a),
  moveItems: (a: { paths: string[]; dest: Dest }) => call<OpReport>("move_items", a),
  cancelMove: () => call<boolean>("cancel_move"),
  recentDestinations: () => call<string[]>("recent_destinations"),
  pickFolder: (a: { judul?: string | null } = {}) => call<string | null>("pick_folder", a),

  deleteItems: (a: { paths: string[] }) => call<OpReport>("delete_items", a),
  quarantineItems: (a: { paths: string[] }) => call<OpReport>("quarantine_items", a),
  /** `volume`, `bytes`, `items` = yang disebut dialog; bila berbeda dari isi sekarang: galat `isi_berubah`. */
  emptyRecycleBin: (a: { drive: string; volume: string | null; bytes: number | null; items: number | null }) => call<Freed>("empty_recycle_bin", a),
  /** `sidik` dari `operationContents`; bila isinya sudah berubah: galat `isi_berubah`. */
  emptyQuarantine: (a: { op_id: number; sidik: string }) => call<Freed>("empty_quarantine", a),
  operationContents: (a: { op_id: number; token: number }) => call<IsiOperasi>("operation_contents", a),
  cancelOperationContents: (a: { token: number }) => call<void>("cancel_operation_contents", a),

  history: (a: { offset?: number; limit?: number } = {}) => call<{ total: number; items: HistoryRow[] }>("history", a),
  historyItems: (a: { op_id: number; offset?: number; limit?: number }) => call<{ total: number; items: OpItem[] }>("history_items", a),
  undo: (a: { op_id?: number | null } = {}) => call<OpReport>("undo", a),

  preview: (a: { path: string; kw?: string | null; entry?: string | null }) => call<PreviewResult>("preview", a),
  /** Galat `perlu_konfirmasi` bila jenis file bisa menjalankan kode: tanyakan pengguna, lalu ulangi dengan `konfirmasi: true`. */
  openPath: (a: { path: string; konfirmasi?: boolean }) => call<void>("open_path", a),
  revealPath: (a: { path: string }) => call<void>("reveal_path", a),
  appStatus: () => call<Status>("app_status"),
};

// --- Event ---

/**
 * Mendengarkan event backend. Mengembalikan fungsi pelepas yang aman dipanggil kapan saja, termasuk
 * sebelum pendaftaran selesai (mis. komponen dilepas lebih cepat dari `listen`).
 */
export function on<K extends keyof Events>(event: K, cb: (payload: Events[K]) => void): () => void {
  let lepas = false;
  let un: UnlistenFn | null = null;
  listen<Events[K]>(event, (e) => {
    if (!lepas) cb(e.payload);
  })
    .then((f) => {
      if (lepas) f();
      else un = f;
    })
    .catch((err) => console.error(`Tidak bisa mendengarkan ${event}:`, err));
  return () => {
    lepas = true;
    un?.();
    un = null;
  };
}

export interface JobTracker<E extends { id: number }> {
  /** Mulai pekerjaan: event yang datang sebelum `start_*` kembali ditampung, lalu diteruskan bila id-nya cocok. */
  begin(start: Promise<Id>): Promise<number>;
  /** Teruskan event dari `on(...)`. Yang bukan milik pekerjaan sekarang dibuang. */
  feed(e: E): void;
  isCurrent(id: number): boolean;
  /** Lupakan pekerjaan sekarang (mis. layar ditutup): semua event berikutnya dibuang. */
  reset(): void;
}

/**
 * Menyaring event berdasarkan id pekerjaan. Backend menjalankan satu pekerjaan sejenis sekali jalan, tetapi
 * sisa event pekerjaan lama (mis. `archive://done` yang digantikan) bisa tiba sesudah yang baru dimulai.
 */
export function createJobTracker<E extends { id: number }>(handler: (e: E) => void): JobTracker<E> {
  let current: number | null = null;
  let starting = false;
  let buffer: E[] = [];
  let generasi = 0;
  return {
    async begin(start) {
      const g = ++generasi;
      current = null;
      starting = true;
      buffer = [];
      try {
        const { id } = await start;
        if (g !== generasi) return id; // sudah digantikan atau di-reset
        current = id;
        starting = false;
        const tertahan = buffer.filter((e) => e.id === id);
        buffer = [];
        tertahan.forEach(handler);
        return id;
      } catch (e) {
        if (g === generasi) {
          starting = false;
          buffer = [];
        }
        throw e;
      }
    },
    feed(e) {
      if (starting) buffer.push(e);
      else if (current !== null && e.id === current) handler(e);
    },
    isCurrent: (id) => current === id,
    reset() {
      generasi++;
      current = null;
      starting = false;
      buffer = [];
    },
  };
}

// --- Memuat file ---

/** URL untuk `<img>`, `<video>`, `<audio>`, `<iframe>` (tanpa `crossorigin`). Jangan `fetch()` ke skema ini. */
export const fileSrc = (path: string): string => convertFileSrc(path, "lega");

function dariBase64(b64: string): Uint8Array<ArrayBuffer> {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export interface BlobUrl {
  url: string;
  /** Mencabut URL. Aman dipanggil berulang. */
  revoke: () => void;
}

/** Isi entri arsip (base64) menjadi Blob URL. Panggil `revoke()` setelah selesai dipakai; jangan memakai `data:`. */
export function inlineToBlobUrl(inline: PreviewInline): BlobUrl {
  const url = URL.createObjectURL(new Blob([dariBase64(inline.data)], { type: inline.mime }));
  let dicabut = false;
  return {
    url,
    revoke: () => {
      if (!dicabut) {
        dicabut = true;
        URL.revokeObjectURL(url);
      }
    },
  };
}
