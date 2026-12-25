/**
 * State layar Rapikan (R-19 sampai R-27). Disimpan di luar komponen: pencarian, pemeriksaan arsip, dan pemindahan tetap
 * diikuti saat pengguna berpindah layar.
 *
 * Aturan pokoknya: yang dipindahkan persis yang dilihat pengguna sebagai relevan.
 * - Semua halaman hasil dimuat dulu, baru daftarnya ditampilkan sekaligus: tidak ada item relevan di luar daftar.
 * - Pilihan pengguna disimpan menurut path, jadi menang atas jawaban terlambat, halaman baru, hit arsip, dan pencarian
 *   ulang dengan kata kunci yang sama. Kata kunci baru mulai dari centang awal (R-22).
 * - Satu path satu baris. Item di dalam folder yang relevan ikut bersama foldernya dan tidak dihitung lagi.
 */
import { create } from "zustand";
import { api, createJobTracker, on, toAppError } from "./api";
import { usePindai } from "./scan";
import { useApp } from "./store";
import type { AppError, Dest, Events, Hit, OpReport, SearchOpts } from "./types";

export const JEDA_KETIK_MS = 200;
/** Batas hasil yang dimuat; yang melebihinya dinyatakan di layar dan tidak ikut dipindahkan. */
export const MAKS_HASIL = 20_000;
/** Galat pindah yang terjadi sebelum satu file pun disentuh. */
const DITOLAK_DI_AWAL = new Set(["terlindungi", "operasi_berjalan", "riwayat_tidak_tersedia", "riwayat_tidak_bisa_ditulis", "path_tidak_valid", "path_tidak_dipindai", "path_ambigu", "akar_pindaian", "tidak_berlaku"]);
const PER_HALAMAN = 2000;

export type Grup = "nama" | "mirip" | "arsip" | "belum" | "tertutup";
export type Baris =
  | { jenis: "judul"; kunci: string; grup: Grup; hits: Hit[] }
  | { jenis: "item"; kunci: string; grup: Grup; hit: Hit };

export interface Pilihan {
  baris: Baris[];
  /** Semua hit, satu per path, dalam urutan tampil. */
  hits: Hit[];
  /** Yang dipindahkan: relevan dan tidak berada di dalam folder relevan lain. */
  paths: string[];
  bytes: number;
  /** Ada item yang ukurannya hanya sebagian terbaca, jadi `bytes` adalah batas bawah. */
  tidakLengkap: boolean;
  /** Path item yang ikut karena berada di dalam folder relevan, ke path foldernya. */
  ikut: Map<string, string>;
}

export interface Arsip {
  status: "mati" | "jalan" | "selesai" | "dibatalkan" | "gagal";
  selesai: number;
  total: number;
  pesan: string | null;
}

export interface Tujuan {
  jenis: "baru" | "ada";
  induk: string | null;
  /** null = ikut kata kunci. */
  nama: string | null;
  path: string | null;
}

export type Pindah = Events["move://progress"];

interface RapikanState {
  kw: string;
  fuzzy: boolean;
  arsipOn: boolean;
  jenis: SearchOpts["kind"];
  /** null = semua drive. */
  drive: string | null;
  fasa: "kosong" | "mencari" | "siap" | "gagal";
  galat: string | null;
  /** Kata kunci pemilik daftar yang tampil. */
  kwHasil: string;
  nama: Hit[];
  total: number;
  dimuat: number;
  arsipHits: Hit[];
  arsip: Arsip;
  /** Daftar belum mencerminkan isian atau isi pohon sekarang: pindah dimatikan. */
  usang: boolean;
  pilihan: ReadonlyMap<string, boolean>;
  aktif: string | null;
  tujuan: Tujuan;
  /** Path saat dialog dibuka; null = dialog tertutup. */
  dialog: string[] | null;
  pindah: Pindah | null;
  galatPindah: AppError | null;
  laporan: OpReport | null;
  mengurungkan: boolean;
  /** Hasil urungkan yang masih perlu dibaca pengguna (ada yang gagal atau perlu dipindai ulang). */
  hasilUrung: OpReport | null;
  tandai: (paths: string[], nilai: boolean) => void;
  pilihBaris: (kunci: string) => void;
  setTujuan: (t: Partial<Tujuan>) => void;
  bukaDialog: () => void;
  tutupDialog: () => void;
  batalArsip: () => void;
  pindahkan: (paths: string[], dest: Dest) => Promise<void>;
  batalPindah: () => void;
  urungkan: (opId: number) => Promise<void>;
}

const ARSIP_MATI: Arsip = { status: "mati", selesai: 0, total: 0, pesan: null };
const HASIL_KOSONG = { kwHasil: "", nama: [] as Hit[], total: 0, dimuat: 0, arsipHits: [] as Hit[], arsip: ARSIP_MATI, aktif: null };

const AWAL = {
  kw: "",
  fuzzy: true,
  arsipOn: false,
  jenis: "semua" as SearchOpts["kind"],
  drive: null as string | null,
  fasa: "kosong" as const,
  galat: null,
  ...HASIL_KOSONG,
  usang: false,
  pilihan: new Map<string, boolean>() as ReadonlyMap<string, boolean>,
  tujuan: { jenis: "baru", induk: null, nama: null, path: null } as Tujuan,
  dialog: null,
  pindah: null,
  galatPindah: null,
  laporan: null,
  mengurungkan: false,
  hasilUrung: null,
};

/** Naik tiap pencarian atau isian berubah: jawaban pekerjaan lama dibuang. */
let urut = 0;
let pewaktu: ReturnType<typeof setTimeout> | undefined;
let berjalan = false;
/** Isi pohon berubah sejak daftar dimuat. */
let perluUlang = false;
let hitMasuk: Hit[] = [];

type KejadianArsip =
  | ({ jenis: "progres" } & Events["archive://progress"])
  | ({ jenis: "hit" } & Events["archive://hit"])
  | ({ jenis: "selesai" } & Events["archive://done"]);

const pelacak = createJobTracker<KejadianArsip>((e) => {
  const s = useRapikan.getState();
  if (s.arsip.status !== "jalan") return;
  if (e.jenis === "progres") useRapikan.setState({ arsip: { ...s.arsip, selesai: e.selesai, total: e.total } });
  else if (e.jenis === "hit") hitMasuk.push(...e.hits);
  else {
    const status = e.ok ? "selesai" : e.dibatalkan ? "dibatalkan" : "gagal";
    useRapikan.setState({ arsipHits: hitMasuk, arsip: { ...s.arsip, status, pesan: e.pesan } });
  }
});

const toastGalat = (e: unknown) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });

function hentikanArsip() {
  if (useRapikan.getState().arsip.status !== "jalan") return;
  pelacak.reset();
  api.cancelArchiveSearch().catch(toastGalat);
}

function kosongkan() {
  urut++;
  clearTimeout(pewaktu);
  berjalan = false;
  hentikanArsip();
  useRapikan.setState({ ...HASIL_KOSONG, fasa: "kosong", galat: null, usang: false, pilihan: new Map() });
}

async function mulaiArsip(kw: string, opts: SearchOpts, n: number) {
  hitMasuk = [];
  try {
    await pelacak.begin(api.startArchiveSearch({ kw, opts }));
  } catch (e) {
    if (n === urut) useRapikan.setState({ arsipHits: [], arsip: { ...ARSIP_MATI, status: "gagal", pesan: toAppError(e).pesan } });
  }
}

/** Mencari sekarang, tanpa menunggu jeda ketik. */
export async function cariSekarang(): Promise<void> {
  clearTimeout(pewaktu);
  const s = useRapikan.getState();
  const kw = s.kw.trim();
  if (!kw) return kosongkan();
  const n = ++urut;
  berjalan = true;
  hentikanArsip();
  const periksa = s.arsipOn && s.jenis !== "folder";
  const baru = kw !== s.kwHasil;
  useRapikan.setState({
    fasa: "mencari",
    galat: null,
    usang: true,
    dimuat: 0,
    // Kata kunci sama: daftar lama tetap tampil sampai yang baru lengkap, supaya tidak ada yang bergeser.
    ...(baru ? { ...HASIL_KOSONG, kwHasil: kw, pilihan: new Map(), laporan: null, tujuan: { ...s.tujuan, nama: null } } : { arsip: ARSIP_MATI }),
  });
  const opts: SearchOpts = { fuzzy: s.fuzzy, archives: s.arsipOn, kind: s.jenis, drives: s.drive ? [s.drive] : null };
  try {
    let hits: Hit[] = [];
    let total = 0;
    for (let coba = 0; coba < 3; coba++) {
      hits = [];
      let tetap = true;
      let offset = 0;
      let hasil = 0;
      do {
        const r = await api.search({ kw, opts, offset, limit: PER_HALAMAN });
        if (n !== urut) return;
        // Halaman dari pencarian lain (pohonnya berganti) tidak boleh disambung.
        if (offset > 0 && r.hasil !== hasil) {
          tetap = false;
          break;
        }
        hasil = r.hasil;
        total = r.total;
        hits.push(...r.hits);
        offset += r.hits.length;
        if (r.hits.length === 0) break;
        useRapikan.setState({ dimuat: hits.length, total });
      } while (offset < Math.min(total, MAKS_HASIL));
      if (tetap) break;
      // Tiga kali berganti: daftar sebagian tidak pernah ditampilkan sebagai lengkap.
      if (coba === 2) throw { kode: "gagal", pesan: "Hasil pindaian terus berubah. Cari lagi setelah pemindaian selesai." };
    }
    berjalan = false;
    perluUlang = false;
    useRapikan.setState({
      fasa: "siap",
      usang: false,
      nama: hits.slice(0, MAKS_HASIL),
      total,
      // Hit arsip milik cakupan sebelumnya tidak ikut ditampilkan atau dihitung.
      arsipHits: [],
      arsip: periksa ? { ...ARSIP_MATI, status: "jalan" as const } : ARSIP_MATI,
    });
    if (periksa) await mulaiArsip(kw, opts, n);
  } catch (e) {
    if (n !== urut) return;
    berjalan = false;
    useRapikan.setState({ fasa: "gagal", galat: toAppError(e).pesan, nama: [], arsipHits: [], arsip: ARSIP_MATI, total: 0, dimuat: 0 });
  }
}

export function setKataKunci(kw: string): void {
  const s = useRapikan.getState();
  useRapikan.setState({ kw });
  const k = kw.trim();
  if (!k) return kosongkan();
  clearTimeout(pewaktu);
  if (k === s.kwHasil && s.fasa === "siap" && !berjalan && !perluUlang) {
    useRapikan.setState({ usang: false });
    return;
  }
  urut++; // jawaban kata kunci sebelumnya tidak boleh lagi menyatakan daftarnya segar
  berjalan = false;
  useRapikan.setState({ usang: true });
  pewaktu = setTimeout(() => void cariSekarang(), JEDA_KETIK_MS);
}

export function setOpsiRapikan(o: Partial<Pick<RapikanState, "fuzzy" | "arsipOn" | "jenis" | "drive">>): void {
  useRapikan.setState(o);
  if (useRapikan.getState().kw.trim()) void cariSekarang();
}

export const useRapikan = create<RapikanState>((set, get) => ({
  ...AWAL,
  tandai: (paths, nilai) =>
    set((s) => {
      const pilihan = new Map(s.pilihan);
      for (const p of paths) pilihan.set(p, nilai);
      return { pilihan };
    }),
  pilihBaris: (aktif) => set({ aktif }),
  setTujuan: (t) => set((s) => ({ tujuan: { ...s.tujuan, ...t } })),
  bukaDialog: () => set({ dialog: pilihanRapikan().paths, galatPindah: null, laporan: null, hasilUrung: null }),
  tutupDialog: () => set({ dialog: null, galatPindah: null, laporan: null, hasilUrung: null }),
  batalArsip: () => {
    api.cancelArchiveSearch().catch(toastGalat);
  },
  pindahkan: async (paths, dest) => {
    if (get().pindah) return;
    set({ pindah: { selesai: 0, total: 0, item_selesai: 0, item_total: paths.length }, galatPindah: null });
    let laporan: OpReport;
    try {
      laporan = await api.moveItems({ paths, dest });
    } catch (e) {
      const galat = toAppError(e);
      if (DITOLAK_DI_AWAL.has(galat.kode)) {
        set({ pindah: null, galatPindah: galat });
        return;
      }
      // Gagal di tengah jalan: sebagian mungkin sudah pindah, jadi daftarnya dibaca ulang dari awal.
      set({ pindah: null, galatPindah: { ...galat, pesan: `${galat.pesan.replace(/[.\s]+$/, "")}. Sebagian file mungkin sudah dipindahkan. Periksa Riwayat.` } });
      await usePindai.getState().muat();
      void cariSekarang();
      await useApp.getState().loadHistoryCount();
      return;
    }
    set({ pindah: null, laporan });
    const jumlah = laporan.done.filter((d) => d.ok).length;
    if (jumlah > 0) {
      useApp.getState().pushToast({
        message: `${jumlah.toLocaleString("id-ID")} item dipindahkan`,
        action: { label: "Urungkan", onClick: () => void get().urungkan(laporan.op_id) },
        duration: 10_000,
      });
    }
    await usePindai.getState().terapkanLaporan(laporan);
    await useApp.getState().loadHistoryCount();
  },
  batalPindah: () => {
    api.cancelMove().catch(toastGalat);
  },
  urungkan: async (opId) => {
    if (get().mengurungkan) return;
    set({ mengurungkan: true, dialog: [], laporan: null, galatPindah: null, hasilUrung: null });
    try {
      const r = await api.undo({ op_id: opId });
      await usePindai.getState().terapkanLaporan(r);
      const kembali = r.done.filter((d) => d.ok).length;
      const perluDibaca = r.skipped.length > 0 || kembali < r.done.length || r.journal_error !== null || r.perlu_pindai_ulang.length > 0;
      if (perluDibaca) set({ hasilUrung: r });
      else {
        set({ dialog: null });
        useApp.getState().pushToast({ tone: "success", message: `${kembali.toLocaleString("id-ID")} item dikembalikan` });
      }
    } catch (e) {
      set({ dialog: null });
      toastGalat(e);
    } finally {
      set({ mengurungkan: false });
      await useApp.getState().loadHistoryCount();
    }
  },
}));

/** Menggabungkan hit nama dan arsip menjadi satu baris per path, dikelompokkan (R-20, R-21). */
function susunBaris(nama: Hit[], arsipHits: Hit[]): { baris: Baris[]; hits: Hit[] } {
  const isi = new Map<string, Hit>();
  for (const h of arsipHits) isi.set(h.path, h);
  const grup: Record<Grup, Hit[]> = { nama: [], mirip: [], arsip: [], belum: [], tertutup: [] };
  const ada = new Set<string>();
  for (const h of nama) {
    if (ada.has(h.path)) continue;
    ada.add(h.path);
    const a = isi.get(h.path);
    grup[h.group === "mirip" ? "mirip" : "nama"].push(a ? { ...h, archive_hits: a.archive_hits, archive_note: a.archive_note } : h);
  }
  for (const h of arsipHits) {
    if (ada.has(h.path)) continue;
    ada.add(h.path);
    grup[h.archive_note === null ? "arsip" : h.archive_note === "Tidak bisa dibuka" ? "tertutup" : "belum"].push(h);
  }
  const baris: Baris[] = [];
  const hits: Hit[] = [];
  for (const g of Object.keys(grup) as Grup[]) {
    if (grup[g].length === 0) continue;
    baris.push({ jenis: "judul", kunci: `judul:${g}`, grup: g, hits: grup[g] });
    for (const hit of grup[g]) {
      baris.push({ jenis: "item", kunci: hit.path, grup: g, hit });
      hits.push(hit);
    }
  }
  return { baris, hits };
}

/** Relevan menurut pengguna, atau centang awal kelompoknya (R-22). Area terlindungi tidak pernah (R-12). */
export const relevan = (h: Hit, pilihan: ReadonlyMap<string, boolean>): boolean => !h.protected && (pilihan.get(h.path) ?? h.group === "nama");

function ringkas({ baris, hits }: { baris: Baris[]; hits: Hit[] }, pilihan: ReadonlyMap<string, boolean>): Pilihan {
  const folder = new Set<string>();
  for (const h of hits) if (h.is_dir && relevan(h, pilihan)) folder.add(h.path.toLowerCase());
  const asli = new Map(hits.filter((h) => h.is_dir).map((h) => [h.path.toLowerCase(), h.path]));
  const ikut = new Map<string, string>();
  const paths: string[] = [];
  let bytes = 0;
  let tidakLengkap = false;
  for (const h of hits) {
    const kecil = h.path.toLowerCase();
    let induk: string | undefined;
    // Folder relevan paling luar yang memuatnya.
    if (folder.size > 0 && !h.protected) {
      for (let i = kecil.lastIndexOf("\\"); i > 0; i = kecil.lastIndexOf("\\", i - 1)) {
        const p = kecil.slice(0, i);
        if (folder.has(p)) induk = asli.get(p);
      }
    }
    if (induk !== undefined) ikut.set(h.path, induk);
    else if (relevan(h, pilihan)) {
      paths.push(h.path);
      bytes += h.size;
      tidakLengkap ||= h.tidak_lengkap;
    }
  }
  return { baris, hits, paths, bytes, tidakLengkap, ikut };
}

let cacheBaris: { nama: Hit[]; arsip: Hit[]; hasil: ReturnType<typeof susunBaris> } | null = null;
let cachePilihan: { baris: ReturnType<typeof susunBaris>; pilihan: ReadonlyMap<string, boolean>; hasil: Pilihan } | null = null;

/** Turunan daftar dan pilihan; dihitung ulang hanya bila bahannya berganti. */
export function pilihanRapikan(s: Pick<RapikanState, "nama" | "arsipHits" | "pilihan"> = useRapikan.getState()): Pilihan {
  if (cacheBaris?.nama !== s.nama || cacheBaris.arsip !== s.arsipHits) {
    cacheBaris = { nama: s.nama, arsip: s.arsipHits, hasil: susunBaris(s.nama, s.arsipHits) };
  }
  if (cachePilihan?.baris !== cacheBaris.hasil || cachePilihan.pilihan !== s.pilihan) {
    cachePilihan = { baris: cacheBaris.hasil, pilihan: s.pilihan, hasil: ringkas(cacheBaris.hasil, s.pilihan) };
  }
  return cachePilihan.hasil;
}

/** Hanya untuk test. */
export function resetRapikan(): void {
  urut++;
  clearTimeout(pewaktu);
  berjalan = false;
  perluUlang = false;
  hitMasuk = [];
  pelacak.reset();
  useRapikan.setState({ ...AWAL });
}

/** Mengikuti event arsip dan pindah, serta perubahan isi pohon. Mengembalikan pelepas. */
export function startRapikanSync(): () => void {
  const lepas = [
    on("archive://progress", (p) => pelacak.feed({ jenis: "progres", ...p })),
    on("archive://hit", (p) => pelacak.feed({ jenis: "hit", ...p })),
    on("archive://done", (p) => pelacak.feed({ jenis: "selesai", ...p })),
    on("move://progress", (p) => {
      if (useRapikan.getState().pindah) useRapikan.setState({ pindah: p });
    }),
    usePindai.subscribe((p, lama) => {
      if (p.revisi === lama.revisi) return;
      const s = useRapikan.getState();
      if (p.scans?.length === 0) return kosongkan();
      if (!s.kwHasil) return;
      perluUlang = true;
      // Selagi pengguna masih mengetik, pencarian yang tertunda sudah akan membaca pohon yang baru.
      if (s.kw.trim() === s.kwHasil) void cariSekarang();
    }),
  ];
  return () => lepas.forEach((l) => l());
}
