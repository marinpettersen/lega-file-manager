/**
 * State pencarian duplikat (R-13 sampai R-17). Disimpan di luar komponen supaya pencarian, tandaan, dan salinan yang
 * disimpan tetap ada saat pengguna berpindah layar.
 *
 * Aturan yang dipegang di sini:
 * - Grup yang terbuka, ditandai, dan salinan yang disimpan hanya diubah oleh pengguna, dan diikat ke id grup. Event,
 *   urutan ulang, atau jawaban yang terlambat tidak pernah menggantinya. Satu-satunya pengecualian: yang sudah tidak ada
 *   di backend dilepas (dan tandaannya ikut lepas, bukan dipindah ke salinan lain).
 * - `pilihanHapus` adalah satu-satunya sumber untuk penghapusan (Tugas 18). Ia `null` setiap kali isinya tidak pasti.
 */
import { useMemo } from "react";
import { create } from "zustand";
import { api, createJobTracker, isErrorKode, on, toAppError } from "./api";
import { usePindai } from "./scan";
import { useApp } from "./store";
import type { DupGroup, Events, ScanInfo } from "./types";

export type FasaDup = "awal" | "berjalan" | "selesai" | "dibatalkan" | "gagal" | "basi";
export type AturanSimpan = keyof DupGroup["keep"];

/** Ambang kandidat bawaan backend (R-13); layar menyebutnya, tidak mengubahnya. */
export const AMBANG_BAWAAN = 1024 ** 2;

export interface PilihanHapus {
  /** Argumen `delete_duplicates`: tepat satu salinan disimpan per grup yang ditandai. */
  pilihan: { group: string; keep: string }[];
  /** File yang akan ke Recycle Bin, termasuk salinan di luar yang dikirim backend ke layar. */
  berkas: number;
  bytes: number;
  /** Path yang diketahui layar. Lebih pendek dari `berkas` bila ada grup dengan lebih dari 500 salinan. */
  paths: string[];
}

export interface DupState {
  fasa: FasaDup;
  jeda: boolean;
  progres: Events["dupes://progress"] | null;
  grup: ReadonlyMap<string, DupGroup>;
  /** Urutan tampil: penghematan terbesar dulu (R-16), kecuali selagi ditahan. */
  urutan: string[];
  ditahan: boolean;
  /** Grup baru yang menunggu di bawah daftar selagi urutan ditahan. */
  baru: number;
  buka: string | null;
  tandai: ReadonlySet<string>;
  /** Salinan yang dipilih pengguna untuk disimpan; tanpa entri berarti saran Terlama. */
  simpan: ReadonlyMap<string, string>;
  /** Aturan yang dipilih lewat chip; dilepas begitu salinan dipilih sendiri. */
  aturan: ReadonlyMap<string, AturanSimpan>;
  /** File yang dilewati menurut `done`; `null` = tidak diketahui. */
  dilewati: number | null;
  pesan: string | null;
  /** Daftar grup sedang dibaca ulang dari backend: belum boleh menjadi dasar penghapusan. */
  menyelaraskan: boolean;
  galatSelaras: string | null;
  /** Tandaan yang dilepas karena salinan yang akan disimpan sudah tidak ada. */
  dilepas: number;
  mulai: () => void;
  batal: () => void;
  jedaLanjut: (jeda: boolean) => void;
  bukaGrup: (id: string) => void;
  setTanda: (id: string, ya: boolean) => void;
  pilihSalinan: (id: string, path: string) => void;
  pilihAturan: (id: string, aturan: AturanSimpan) => void;
  lewati: () => void;
  tahanUrutan: (ya: boolean) => void;
  selaraskan: () => Promise<void>;
  /** Mengikuti lagi pencarian yang masih berjalan di backend (halaman dimuat ulang). */
  sambung: () => void;
}

/** Salinan yang akan disimpan di grup ini: pilihan pengguna, atau saran Terlama. */
export const simpanan = (s: Pick<DupState, "simpan">, g: DupGroup): string => s.simpan.get(g.id) ?? g.keep.terlama;

export const banding = (a: DupGroup, b: DupGroup): number =>
  b.savings - a.savings || b.size - a.size || (a.files[0].path < b.files[0].path ? -1 : a.files[0].path > b.files[0].path ? 1 : 0);

const urutkan = (ids: Iterable<string>, grup: ReadonlyMap<string, DupGroup>) => [...ids].sort((a, b) => banding(grup.get(a)!, grup.get(b)!));

const KOSONG = {
  jeda: false,
  progres: null,
  grup: new Map<string, DupGroup>(),
  urutan: [] as string[],
  ditahan: false,
  baru: 0,
  buka: null,
  tandai: new Set<string>(),
  simpan: new Map<string, string>(),
  aturan: new Map<string, AturanSimpan>(),
  dilewati: null,
  pesan: null,
  menyelaraskan: false,
  galatSelaras: null,
  dilepas: 0,
};

// --- Pekerjaan backend ---

let generasi = 0;
let nomorSelaras = 0;
/** Perintah mulai, jeda, dan batal dijalankan berurutan, sehingga batal tidak pernah mendahului mulai yang dibatalkannya. */
let antre: Promise<unknown> = Promise.resolve();
/** Hasil pindaian yang dipakai pencarian: root ke versinya. Berubah berarti hasil duplikat usang. */
let jejak: Map<string, number> | null = null;
/** Grup yang sudah dinyatakan hilang oleh backend; event lamanya tidak boleh menghidupkannya lagi. */
let dibuang = new Set<string>();
let tertunda: DupGroup[] = [];
let pewaktu: ReturnType<typeof setTimeout> | null = null;

/** Event grup datang satu per satu (bisa ribuan): dikumpulkan sebentar supaya daftar diurutkan sekali per gelombang. */
const JEDA_GABUNG_MS = 60;

const galatToast = (e: unknown) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });

function antrekan<T>(f: () => Promise<T>): Promise<T> {
  const p = antre.then(f);
  antre = p.catch(() => {});
  return p;
}

/** `start_dupes`; sesudah pembatalan, thread lama bisa belum selesai sebentar, jadi dicoba lagi. */
async function mulaiDiBackend(tiket: number) {
  for (let i = 0; ; i++) {
    if (tiket !== generasi) throw new Error("digantikan");
    try {
      return await api.startDupes();
    } catch (e) {
      if (!isErrorKode(e, "duplikat_berjalan") || i >= 50) throw e;
      await new Promise((r) => setTimeout(r, 100));
    }
  }
}

function buangTertunda() {
  if (pewaktu) clearTimeout(pewaktu);
  pewaktu = null;
  tertunda = [];
}

function tanamTertunda() {
  const masuk = tertunda.filter((g) => !dibuang.has(g.id));
  buangTertunda();
  if (masuk.length === 0) return;
  useDup.setState((s) => {
    const grup = new Map(s.grup);
    const baru: string[] = [];
    for (const g of masuk) {
      // Grup yang sudah ada dipertahankan: isinya hanya diganti oleh pembacaan ulang dari backend.
      if (grup.has(g.id)) continue;
      grup.set(g.id, g);
      baru.push(g.id);
    }
    if (baru.length === 0) return {};
    return s.ditahan
      ? { grup, urutan: [...s.urutan, ...urutkan(baru, grup)], baru: s.baru + baru.length }
      : { grup, urutan: urutkan(grup.keys(), grup), baru: 0 };
  });
}

type Kejadian =
  | ({ jenis: "progres" } & Events["dupes://progress"])
  | ({ jenis: "grup" } & Events["dupes://group"])
  | ({ jenis: "selesai" } & Events["dupes://done"]);

const pelacak = createJobTracker<Kejadian>((e) => {
  if (useDup.getState().fasa !== "berjalan") return;
  if (e.jenis === "progres") {
    const { jenis: _, ...progres } = e;
    useDup.setState({ progres });
  } else if (e.jenis === "grup") {
    tertunda.push(e.group);
    pewaktu ??= setTimeout(tanamTertunda, JEDA_GABUNG_MS);
  } else if (e.ok) {
    tanamTertunda();
    useDup.setState({ fasa: "selesai", jeda: false, dilewati: e.skipped ?? null });
    void useDup.getState().selaraskan();
  } else {
    akhiri(e.basi ? "basi" : e.dibatalkan ? "dibatalkan" : "gagal", e.pesan);
  }
});

/** Pencarian berakhir tanpa hasil yang boleh dipakai: grup, tandaan, dan pilihan dibuang (R-15). */
function akhiri(fasa: "dibatalkan" | "gagal" | "basi", pesan: string | null) {
  generasi++;
  pelacak.reset();
  buangTertunda();
  useDup.setState({ ...KOSONG, fasa, pesan });
}

const masihMencari = (s: DupState) => s.fasa === "berjalan" || s.fasa === "selesai";

/** Salinan itu masih ada di grup versi baru? Yang di luar 500 pertama hanya diketahui lewat saran. */
function masihAda(path: string, lama: DupGroup, baru: DupGroup): boolean {
  if (baru.files.some((f) => f.path === path)) return true;
  return !lama.files.some((f) => f.path === path) && Object.values(baru.keep).includes(path);
}

/** `dikenal`: grup yang sudah ada saat pembacaan diminta. Yang ditemukan sesudahnya belum tentu ada di potretnya. */
function terapkan(groups: DupGroup[], dikenal: ReadonlySet<string>) {
  tanamTertunda();
  useDup.setState((s) => {
    const grup = new Map(groups.map((g) => [g.id, g]));
    const tandai = new Set(s.tandai);
    const simpan = new Map(s.simpan);
    const aturan = new Map(s.aturan);
    let dilepas = 0;
    for (const [id, lama] of s.grup) {
      const baru = grup.get(id);
      if (!baru && !dikenal.has(id)) {
        grup.set(id, lama);
        continue;
      }
      if (!baru) {
        dibuang.add(id);
        tandai.delete(id);
        simpan.delete(id);
        aturan.delete(id);
        continue;
      }
      const dipilih = aturan.get(id);
      // Aturan yang kini menunjuk salinan lain tidak boleh tetap menyala.
      if (dipilih && baru.keep[dipilih] !== simpan.get(id)) aturan.delete(id);
      const pilih = simpan.get(id);
      if (pilih !== undefined && !masihAda(pilih, lama, baru)) {
        simpan.delete(id);
        if (tandai.delete(id)) dilepas++;
      }
    }
    const tetap = s.urutan.filter((id) => grup.has(id));
    const tambahan = [...grup.keys()].filter((id) => !s.grup.has(id));
    return {
      grup,
      urutan: s.ditahan ? [...tetap, ...urutkan(tambahan, grup)] : urutkan(grup.keys(), grup),
      baru: s.ditahan ? s.baru + tambahan.length : 0,
      tandai,
      simpan,
      aturan,
      buka: s.buka !== null && grup.has(s.buka) ? s.buka : null,
      dilepas: s.dilepas + dilepas,
      menyelaraskan: false,
    };
  });
}

export const useDup = create<DupState>((set, get) => ({
  fasa: "awal",
  ...KOSONG,

  mulai: () => {
    if (get().fasa === "berjalan") return;
    const tiket = ++generasi;
    buangTertunda();
    dibuang = new Set();
    jejak = potret(usePindai.getState().scans);
    set({ ...KOSONG, fasa: "berjalan" });
    pelacak.begin(antrekan(() => mulaiDiBackend(tiket))).catch((e) => {
      if (tiket === generasi) akhiri("gagal", toAppError(e).pesan);
    });
  },

  batal: () => {
    if (get().fasa !== "berjalan") return;
    akhiri("dibatalkan", null);
    antrekan(() => api.cancelDupes()).catch(galatToast);
  },

  jedaLanjut: (jeda) => {
    if (get().fasa !== "berjalan") return;
    const tiket = generasi;
    set({ jeda });
    antrekan(() => api.pauseDupes({ paused: jeda })).catch((e) => {
      if (tiket === generasi && get().jeda === jeda) set({ jeda: !jeda });
      galatToast(e);
    });
  },

  bukaGrup: (id) => {
    if (get().grup.has(id)) set({ buka: id });
  },

  setTanda: (id, ya) =>
    set((s) => {
      const g = s.grup.get(id);
      if (!g) return {};
      const tandai = new Set(s.tandai);
      if (!ya) {
        tandai.delete(id);
        return { tandai };
      }
      tandai.add(id);
      // Saran yang berlaku saat ditandai dipegang: pembacaan ulang tidak boleh menggantinya diam-diam.
      return { tandai, simpan: s.simpan.has(id) ? s.simpan : new Map(s.simpan).set(id, g.keep.terlama) };
    }),

  pilihSalinan: (id, path) => {
    if (!get().grup.has(id)) return;
    set((s) => {
      const aturan = new Map(s.aturan);
      aturan.delete(id);
      return { simpan: new Map(s.simpan).set(id, path), aturan };
    });
    get().setTanda(id, true);
  },

  pilihAturan: (id, aturan) => {
    const g = get().grup.get(id);
    if (!g) return;
    get().pilihSalinan(id, g.keep[aturan]);
    set((s) => ({ aturan: new Map(s.aturan).set(id, aturan) }));
  },

  lewati: () => {
    const { buka, urutan, setTanda } = get();
    if (buka === null) return;
    setTanda(buka, false);
    const berikut = urutan[urutan.indexOf(buka) + 1];
    if (berikut !== undefined) set({ buka: berikut });
  },

  tahanUrutan: (ya) =>
    set((s) => {
      if (ya === s.ditahan) return {};
      return ya ? { ditahan: true } : { ditahan: false, baru: 0, urutan: urutkan(s.urutan, s.grup) };
    }),

  selaraskan: async () => {
    if (!masihMencari(get())) return;
    const n = ++nomorSelaras;
    const tiket = generasi;
    const basi = () => n !== nomorSelaras || tiket !== generasi;
    set({ menyelaraskan: true, galatSelaras: null });
    tanamTertunda();
    const dikenal = new Set(get().grup.keys());
    const groups: DupGroup[] = [];
    try {
      for (let offset = 0; ; ) {
        const hal = await api.dupGroups({ offset, limit: 200 });
        if (basi()) return;
        groups.push(...hal.groups);
        offset += hal.groups.length;
        if (hal.groups.length === 0 || offset >= hal.total) break;
      }
    } catch (e) {
      if (!basi()) set({ menyelaraskan: false, galatSelaras: toAppError(e).pesan });
      return;
    }
    terapkan(groups, dikenal);
  },

  sambung: () => {
    if (get().fasa !== "awal") return;
    const tiket = generasi;
    const pertama = api.dupGroups({ offset: 0, limit: 200 });
    // `begin` dipanggil sebelum jawaban datang: event yang tiba lebih dulu ditahan, bukan hilang.
    pelacak
      .begin(
        pertama.then((hal) => {
          if (tiket !== generasi || !hal.berjalan || hal.id == null) throw new Error("tidak ada");
          jejak = potret(usePindai.getState().scans);
          set({ ...KOSONG, fasa: "berjalan", jeda: hal.dijeda });
          tertunda.push(...hal.groups);
          tanamTertunda();
          return { id: hal.id };
        }),
      )
      .then(async () => {
        let offset = (await pertama).groups.length;
        for (let total = (await pertama).total; offset < total; ) {
          const hal = await api.dupGroups({ offset, limit: 200 });
          if (tiket !== generasi || get().fasa !== "berjalan" || hal.groups.length === 0) return;
          tertunda.push(...hal.groups);
          tanamTertunda();
          offset += hal.groups.length;
          total = hal.total;
        }
      })
      // Tidak ada yang berjalan, atau status tidak terbaca: layar tetap menawarkan pencarian baru.
      .catch(() => {});
  },
}));

const potret = (scans: ScanInfo[] | null) => (scans ? new Map(scans.map((s) => [s.root, s.versi])) : null);

/** Pindaian baru atau pindai ulang membuang hasil duplikat di backend. Yang hilang saja cukup dibaca ulang. */
const berubah = (scans: ScanInfo[]) => {
  // Disambung sebelum daftar pindaian terbaca: daftar pertama menjadi acuan.
  if (jejak === null) {
    jejak = potret(scans);
    return false;
  }
  return scans.some((s) => jejak!.get(s.root) !== s.versi);
};

/** Nilai untuk `delete_duplicates` (Tugas 18), tepat pada setiap saat. `null` = tidak ada yang boleh dihapus sekarang. */
export function pilihanHapus(
  d: DupState = useDup.getState(),
  p: { scans: ScanInfo[] | null; memuatDaftar: boolean; galatDaftar?: unknown } = usePindai.getState(),
): PilihanHapus | null {
  if (!masihMencari(d) || d.menyelaraskan || d.galatSelaras !== null || d.tandai.size === 0) return null;
  if (p.memuatDaftar || p.galatDaftar || !p.scans || p.scans.some((s) => s.perlu_pindai_ulang)) return null;
  const hasil: PilihanHapus = { pilihan: [], berkas: 0, bytes: 0, paths: [] };
  for (const id of d.tandai) {
    const g = d.grup.get(id);
    if (!g) continue;
    const keep = simpanan(d, g);
    hasil.pilihan.push({ group: id, keep });
    hasil.berkas += g.files_total - 1;
    hasil.bytes += g.size * (g.files_total - 1);
    for (const f of g.files) if (f.path !== keep) hasil.paths.push(f.path);
  }
  return hasil.pilihan.length > 0 ? hasil : null;
}

export function usePilihanHapus(): PilihanHapus | null {
  const d = useDup();
  const scans = usePindai((s) => s.scans);
  const memuatDaftar = usePindai((s) => s.memuatDaftar);
  const galatDaftar = usePindai((s) => s.galatDaftar);
  return useMemo(() => pilihanHapus(d, { scans, memuatDaftar, galatDaftar }), [d.fasa, d.menyelaraskan, d.galatSelaras, d.tandai, d.grup, d.simpan, scans, memuatDaftar, galatDaftar]);
}

/** Mengikuti event pencarian dan perubahan hasil pindaian. Mengembalikan pelepas. */
export function startDupSync(): () => void {
  const lepas = [
    on("dupes://progress", (p) => pelacak.feed({ jenis: "progres", ...p })),
    on("dupes://group", (p) => pelacak.feed({ jenis: "grup", ...p })),
    on("dupes://done", (p) => pelacak.feed({ jenis: "selesai", ...p })),
    usePindai.subscribe((s, lama) => {
      if (!masihMencari(useDup.getState())) return;
      if (s.scans && s.scans !== lama.scans && berubah(s.scans)) {
        const berjalan = useDup.getState().fasa === "berjalan";
        akhiri("basi", "Hasil pindaian berubah sesudah pencarian ini.");
        if (berjalan) antrekan(() => api.cancelDupes()).catch(galatToast);
      } else if (s.revisi !== lama.revisi) {
        // Langsung di sini, bukan di efek komponen: nilai untuk penghapusan harus mati pada saat yang sama.
        void useDup.getState().selaraskan();
      }
    }),
  ];
  useDup.getState().sambung();
  return () => lepas.forEach((f) => f());
}

/** Hanya untuk test. */
export function resetDup(): void {
  generasi++;
  nomorSelaras++;
  pelacak.reset();
  buangTertunda();
  antre = Promise.resolve();
  jejak = null;
  dibuang = new Set();
  useDup.setState({ ...KOSONG, fasa: "awal" });
}
