import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ArrowLeft, ChevronRight, File, Folder, FolderOpen, HardDrive, Link2, Play } from "lucide-react";
import { create } from "zustand";
import { Button } from "../components/Button";
import { Dialog } from "../components/Dialog";
import { Key } from "../components/Key";
import { Meter } from "../components/Meter";
import { Notice } from "../components/Notice";
import { Num } from "../components/Num";
import { PathText } from "../components/PathText";
import { Spinner } from "../components/Spinner";
import { ColumnHeader, GridCell, VirtualList } from "../components/VirtualList";
import { api, isErrorKode, toAppError } from "../lib/api";
import { driveLetter } from "../lib/drive";
import { countOrNA, formatCount, formatLalu, formatPct, NA, relTimeOrNA } from "../lib/format";
import { KATEGORI } from "../lib/kategori";
import { cx } from "../lib/cx";
import { gabungPath } from "../lib/path";
import { usePindai } from "../lib/scan";
import { useShortcut } from "../lib/shortcuts";
import { mintaHapus } from "../lib/actions";
import { peringatanSalinan } from "../lib/salinan";
import { useApp, useSelectedDrive } from "../lib/store";
import type { AppError, Child, ChildrenView, SortKey } from "../lib/types";
import { bisaDimasuki, kunciAnak, penjelasan, Treemap, ukuranTeks, TERLINDUNGI } from "../treemap/Treemap";
import { BilahPilihan, Gembok, useDriveHilang, useSekarang } from "./umum";

/** Jumlah baris tabel per permintaan. */
export const HALAMAN = 200;

/**
 * Yang dipilih di Peta Disk. Hanya ada satu pemiliknya (`pilih` di store), dan pilihan terakhir pengguna selalu menang:
 * jawaban, halaman, atau efek yang datang belakangan hanya boleh menyelesaikannya (memuat barisnya, mencari posisi
 * barunya), tidak pernah menggantinya dengan item lain.
 */
type Apa =
  /** Item menurut namanya di folder yang tampil; `indeks` null = posisinya di urutan ini belum diketahui. */
  | { jenis: "item"; nama: string; indeks: number | null }
  /** Posisi yang dituju sebelum barisnya dimuat. */
  | { jenis: "posisi"; indeks: number }
  | { jenis: "lainnya" }
  | { jenis: "kosong" };
/** `n` naik pada tiap pilihan pengguna. */
export type Pilihan = Apa & { n: number };

let nomorPilih = 0;
/** Pilihan baru dari pengguna. */
const baru = (apa: Apa): Pilihan => ({ ...apa, n: ++nomorPilih });

interface Permintaan {
  node: number | null;
  /** Versi pohon yang memberikan `node`: id dari pohon lain ditolak backend. */
  versi: number;
  sort: SortKey;
  desc: boolean;
  /**
   * Ada bila sedang pindah folder. Masuk folder, ganti hasil pindaian, dan muatan pertama tidak memilih apa pun
   * ("kosong"). Naik menandai folder asal, asalkan pengguna tidak memilih apa pun lagi sesudah memintanya (`n` masih
   * sama). Bila sudah, pilihan itu milik folder yang ditinggalkan: hasilnya kosong.
   */
  tuju?: { n: number; nama: string } | "kosong";
  /** "Lainnya" ditekan (pilihan ke-`n`): tuju item kecil pertama begitu urutan ukuran tiba, kecuali sudah memilih yang lain. */
  keKecil?: number;
}

interface PetaState {
  root: string | null;
  /** Versi hasil pindaian root itu menurut daftar pindaian. */
  versi: number;
  /** Folder, versi pohon, dan urutan milik `data` yang sedang tampil; hanya berubah bersama datanya. */
  node: number | null;
  nodeVersi: number;
  sort: SortKey;
  desc: boolean;
  /** Folder atau urutan yang sedang diminta dan belum datang. */
  minta: Permintaan | null;
  data: ChildrenView | null;
  /** Halaman tabel yang sudah dimuat untuk `data`. */
  hal: Record<number, Child[]>;
  pilih: Pilihan;
  galat: AppError | null;
  memuat: boolean;
  /** Isi pohon berubah sesudah `data` dibaca, dan data barunya belum datang (atau gagal dimuat). */
  usang: boolean;
  tampilkan: (root: string, versi: number) => void;
  buka: (node: number | null, nama?: string) => void;
  urut: (sort: SortKey) => void;
  pilihBaru: (apa: Apa) => void;
  keKecil: () => void;
  ambil: (indeks: number[]) => void;
}

let urutanMinta = 0;
/** Halaman tabel: paling banyak dua permintaan jalan; antrean hanya berisi halaman yang masih terlihat. */
const MAKS_JALAN = 2;
let generasi = 0;
let jalan = 0;
let antre: number[] = [];
const diminta = new Set<number>();
function buangHalaman() {
  generasi++;
  jalan = 0;
  antre = [];
  diminta.clear();
}
/** Pengguna baru saja berpindah folder: fokus harus tetap di tampilan. */
let pindahFokus: "peta" | "tabel" | null = null;
/** Dipanggil sebelum tampilan diganti: bila fokus ada di dalamnya, kembalikan ke tampilan yang baru. */
function ingatFokus() {
  const el = document.activeElement;
  if (el?.closest("[data-isi-folder]")) pindahFokus = el.closest('[role="grid"]') ? "tabel" : "peta";
}

function baris(s: Pick<PetaState, "data" | "hal">, i: number): Child | undefined {
  return s.hal[Math.floor(i / HALAMAN)]?.[i % HALAMAN] ?? s.data?.peta.find((c) => c.indeks === i);
}

const folderDari = (data: ChildrenView) => data.crumbs.reduce((p, [, nama], i) => (i === 0 ? nama : gabungPath(p, nama)), "");

/** Item yang dikenai aksi, dengan path lengkapnya. */
export interface Sasaran {
  item: Child;
  path: string;
}

/**
 * SATU-SATUNYA sumber sasaran aksi (buka di Explorer; hapus di Tugas 18): item yang dipilih pengguna, atau null selama
 * barisnya belum diketahui ATAU barisnya mungkin sudah usang (tampilan atau daftar pindaian sedang dimuat, atau muat
 * ulangnya gagal). Jangan pernah mengambil sasaran dari sorot tabel atau petak, atau dari indeks.
 */
export function sasaranPilihan(): Sasaran | null {
  const s = usePeta.getState();
  return s.memuat || s.usang || usePindai.getState().memuatDaftar ? null : itemPilihan(s);
}

/** Hapus item terpilih: hanya sasaran yang sah, dan hanya lewat dialog konfirmasi (R-28, R-12). */
function hapusPilihan(): void {
  const s = sasaranPilihan();
  if (!s || s.item.protected) return;
  const { item, path } = s;
  const revisi = usePindai.getState().revisi;
  const takPasti = item.unreadable || (item.tidak_lengkap && item.size === 0);
  mintaHapus({
    perintah: { jenis: "item", paths: [path] },
    jumlah: 1,
    satuan: "item",
    berkas: takPasti || item.tidak_lengkap ? null : item.files,
    bytes: takPasti ? null : item.size,
    tidakLengkap: item.tidak_lengkap,
    paths: [path],
    peringatan: peringatanSalinan([path]),
    masihSama: () => {
      const kini = sasaranPilihan();
      return kini !== null && kini.path === path && kini.item.size === item.size && usePindai.getState().revisi === revisi;
    },
    ikuti: (cek) => usePeta.subscribe(cek),
  });
}

/** Item terpilih untuk DITAMPILKAN (sorot dan bilah bawah), juga selagi dimuat ulang. Bukan sasaran aksi. */
function itemPilihan(s: Pick<PetaState, "data" | "hal" | "pilih">): Sasaran | null {
  const { data, pilih } = s;
  if (!data || pilih.jenis !== "item" || pilih.indeks === null) return null;
  const item = baris(s, pilih.indeks);
  return item && item.name === pilih.nama ? { item, path: gabungPath(folderDari(data), item.name) } : null;
}

function cariNama(s: Pick<PetaState, "data" | "hal">, nama: string): number | null {
  const petak = s.data?.peta.find((c) => c.indeks !== null && c.name === nama);
  if (petak) return petak.indeks;
  for (const [p, items] of Object.entries(s.hal)) {
    const i = items.findIndex((c) => c.name === nama);
    if (i >= 0) return Number(p) * HALAMAN + i;
  }
  return null;
}

/** Posisi yang sudah dicarikan, supaya satu pilihan tidak diminta dua kali. */
let dicari = "";

/** Menyelesaikan pilihan dari data yang ada. Dipanggil tiap keadaan berubah; tidak pernah memilih item lain. */
function lengkapi() {
  const s = usePeta.getState();
  const { data, pilih } = s;
  if (!data) return;
  if (pilih.jenis === "posisi") {
    const c = baris(s, pilih.indeks);
    if (c) usePeta.setState({ pilih: { jenis: "item", nama: c.name, indeks: pilih.indeks, n: pilih.n } });
  } else if (pilih.jenis === "item" && pilih.indeks === null) {
    const indeks = cariNama(s, pilih.nama);
    if (indeks !== null) usePeta.setState({ pilih: { ...pilih, indeks } });
    else if (!s.memuat) void temukan(pilih.nama, pilih.n);
  }
}

/** Item terpilih tidak ada di halaman yang dimuat: minta halaman yang memuatnya. */
async function temukan(nama: string, n: number) {
  const { data, root, node, nodeVersi, sort, desc } = usePeta.getState();
  const milik = generasi;
  if (!data || root === null || dicari === `${milik}:${n}`) return;
  dicari = `${milik}:${n}`;
  // Hanya bila pilihan itu masih dicari: halaman lain bisa saja sudah memuatnya.
  const masihBerlaku = () => {
    const { pilih } = usePeta.getState();
    return milik === generasi && pilih.n === n && pilih.jenis === "item" && pilih.indeks === null;
  };
  const kosongkan = () => usePeta.setState({ pilih: { jenis: "kosong", n } });
  try {
    const r = await api.viewChildren({ ...argumen(root, { node, versi: nodeVersi, sort, desc }), pilih: nama });
    if (!masihBerlaku()) return;
    if (r.versi !== data.versi) return pohonDiganti();
    if (r.items_total !== data.items_total) return folderBerubah();
    if (r.pilih === null) return kosongkan();
    usePeta.setState((s) => ({ hal: { ...s.hal, [r.offset / HALAMAN]: r.items } }));
  } catch (e) {
    if (!masihBerlaku()) return;
    if (barisUsang(e)) return pohonDiganti();
    usePeta.setState({ galat: toAppError(e) });
    kosongkan();
  }
}

const barisUsang = (e: unknown) => isErrorKode(e, "pohon_berganti") || isErrorKode(e, "node_tidak_ada");

/** Sebuah halaman membuktikan baris yang tampil sudah usang (pohon lain, atau foldernya hilang): kosongkan dan muat ulang. */
function pohonDiganti() {
  diminta.clear();
  usePeta.setState((s) => ({ usang: true, pilih: { jenis: "kosong", n: s.pilih.n } }));
  void muat();
}

/** Jumlah baris di halaman ini lain: folder berubah sejak dibaca dan posisinya bergeser. Item terpilih dicari lagi menurut nama. */
function folderBerubah() {
  diminta.clear();
  usePeta.setState((s) => ({ usang: true, pilih: s.pilih.jenis === "posisi" ? { jenis: "kosong", n: s.pilih.n } : s.pilih }));
  void muat();
}

/** Pilihan sesudah `data` baru menggantikan yang lama. Tidak pernah memilih yang tidak dipilih pengguna. */
function sesudahMuat(s: PetaState, q: Permintaan, data: ChildrenView): Pilihan {
  const { pilih } = s;
  const { n } = pilih;
  if (q.tuju && q.tuju !== "kosong" && q.tuju.n === n) return { jenis: "item", nama: q.tuju.nama, indeks: null, n };
  if (q.tuju || !s.data || s.data.node !== data.node || s.data.versi !== data.versi) return { jenis: "kosong", n };
  const adaLainnya = data.peta.some((c) => c.id === null);
  // Anak di bawah 0,5% berurutan tepat setelah yang punya petak sendiri bila diurutkan menurut ukuran.
  if (q.keKecil === n) return adaLainnya ? { jenis: "posisi", indeks: data.peta.length - 1, n } : { jenis: "kosong", n };
  // Folder yang sama: identitasnya tetap, posisinya dicari lagi. Posisi tanpa item tidak berarti di urutan baru.
  if (pilih.jenis === "item") return { ...pilih, indeks: null };
  if (pilih.jenis === "posisi" || (pilih.jenis === "lainnya" && !adaLainnya)) return { jenis: "kosong", n };
  return pilih;
}

/** Posisi yang belum menjadi item gugur begitu pengguna memilih melakukan hal lain. */
const tanpaPosisi = (p: Pilihan): Pilihan => (p.jenis === "posisi" ? baru({ jenis: "kosong" }) : p);

/** Permintaan yang sedang menunggu, atau tampilan yang sekarang. */
const diinginkan = (): Permintaan => {
  const s = usePeta.getState();
  return s.minta ?? { node: s.node, versi: s.nodeVersi, sort: s.sort, desc: s.desc };
};

const argumen = (root: string, { node, versi, sort, desc }: Permintaan) => ({ root, node, ...(node === null ? {} : { versi }), sort, desc, limit: HALAMAN });

async function muat() {
  const nomor = ++urutanMinta;
  const { root, pilih } = usePeta.getState();
  if (root === null) return;
  const q = diinginkan();
  // Nama ikut dikirim supaya halaman yang datang langsung memuatnya.
  const cari = q.tuju ? (q.tuju === "kosong" ? undefined : q.tuju.nama) : pilih.jenis === "item" ? pilih.nama : undefined;
  usePeta.setState({ memuat: true, minta: q });
  try {
    const data = await api.viewChildren({ ...argumen(root, q), ...(cari === undefined ? {} : { pilih: cari }) });
    // Hanya jawaban permintaan terakhir yang dipakai.
    if (nomor !== urutanMinta) return;
    buangHalaman();
    usePeta.setState((s) => ({
      data,
      hal: { [data.offset / HALAMAN]: data.items },
      pilih: sesudahMuat(s, q, data),
      node: q.node,
      sort: q.sort,
      desc: q.desc,
      nodeVersi: data.versi,
      minta: null,
      galat: null,
      memuat: false,
      usang: false,
    }));
  } catch (e) {
    if (nomor !== urutanMinta) return;
    const diganti = isErrorKode(e, "pohon_berganti");
    if (q.node !== null && (diganti || isErrorKode(e, "node_tidak_ada"))) {
      // Pohon diganti atau folder yang tampil sendiri hilang: barisnya tidak ada lagi, jadi tampilannya dibuang. Bila
      // yang hilang folder lain, tampilan tetap (tanpa aksi) sampai akar benar-benar datang.
      if (diganti || q.node === usePeta.getState().node) {
        ingatFokus();
        buangHalaman();
        usePeta.setState({ data: null, hal: {}, node: null });
      }
      usePeta.setState((s) => ({ minta: { node: null, versi: 0, sort: q.sort, desc: q.desc, tuju: "kosong" }, pilih: { jenis: "kosong", n: s.pilih.n }, usang: true }));
      return muat();
    }
    usePeta.setState((s) => ({
      galat: toAppError(e),
      minta: null,
      memuat: false,
      // Item yang masih dicari di baris usang tidak akan ketemu: kosongkan, jangan "memuat" selamanya.
      pilih: s.usang && s.pilih.jenis === "item" && s.pilih.indeks === null ? { jenis: "kosong", n: s.pilih.n } : s.pilih,
    }));
    pompa();
    if (isErrorKode(e, "tidak_ada_pindaian")) void usePindai.getState().muat(true);
  }
}

function pompa() {
  const { data, root, node, nodeVersi, sort, desc, memuat } = usePeta.getState();
  // Halaman menunggu selagi tampilan baru dimuat.
  if (!data || root === null || memuat) return;
  const milik = generasi;
  while (jalan < MAKS_JALAN && antre.length > 0) {
    const p = antre.shift()!;
    if (diminta.has(p) || usePeta.getState().hal[p]) continue;
    diminta.add(p);
    jalan++;
    api.viewChildren({ ...argumen(root, { node, versi: nodeVersi, sort, desc }), offset: p * HALAMAN }).then(
      (r) => {
        if (milik !== generasi) return;
        jalan--;
        if (r.versi !== data.versi) return pohonDiganti();
        if (r.items_total !== data.items_total) return folderBerubah();
        usePeta.setState((s) => ({ hal: { ...s.hal, [p]: r.items } }));
        pompa();
      },
      (e) => {
        if (milik !== generasi) return;
        jalan--;
        diminta.delete(p);
        if (barisUsang(e)) return pohonDiganti();
        // Pilihan yang menunggu halaman ini tidak akan datang: kosongkan, jangan "memuat" selamanya.
        usePeta.setState((s) => ({
          galat: toAppError(e),
          pilih: s.pilih.jenis === "posisi" && Math.floor(s.pilih.indeks / HALAMAN) === p ? { jenis: "kosong", n: s.pilih.n } : s.pilih,
        }));
        pompa();
      },
    );
  }
}

const AWAL = { root: null, versi: 0, node: null, nodeVersi: 0, sort: "size" as SortKey, desc: true, minta: null, data: null, hal: {}, pilih: { jenis: "kosong", n: 0 } as Pilihan, galat: null, memuat: false, usang: false };

const usePeta = create<PetaState>((set, get) => ({
  ...AWAL,
  tampilkan: (root, versi) => {
    const s = get();
    // Root lain atau pohon yang diganti: petak dan id lama tidak boleh dipakai lagi.
    if (s.root !== root || s.versi !== versi) {
      ingatFokus();
      buangHalaman();
      set({ root, versi, node: null, minta: { node: null, versi: 0, sort: s.sort, desc: s.desc, tuju: "kosong" }, pilih: baru({ jenis: "kosong" }), data: null, hal: {}, galat: null, usang: false });
    } else if (s.data) set({ usang: true });
    void muat();
  },
  buka: (node, nama) => {
    const { sort, desc } = diinginkan();
    const pilih = tanpaPosisi(get().pilih);
    set({ minta: { node, versi: get().data?.versi ?? 0, sort, desc, tuju: nama === undefined ? "kosong" : { n: pilih.n, nama } }, pilih });
    void muat();
  },
  urut: (sort) => {
    const q = diinginkan();
    set({ minta: { ...q, keKecil: undefined, sort, desc: q.sort === sort ? !q.desc : sort !== "name" }, pilih: tanpaPosisi(get().pilih) });
    void muat();
  },
  pilihBaru: (apa) => {
    set({ pilih: baru(apa) });
    // Halaman yang dulu gagal tidak diminta lagi oleh gulir saja; memilih barisnya memintanya lagi.
    if (apa.jenis !== "posisi") return;
    const p = Math.floor(apa.indeks / HALAMAN);
    if (get().hal[p] || diminta.has(p) || antre.includes(p)) return;
    antre.unshift(p);
    pompa();
  },
  keKecil: () => {
    const { data, minta, sort, desc } = get();
    if (!data) return;
    if (!minta && sort === "size" && desc) {
      pindahFokus = "tabel";
      return get().pilihBaru({ jenis: "posisi", indeks: data.peta.length - 1 });
    }
    const pilih = baru({ jenis: "lainnya" });
    set({ pilih });
    const q = diinginkan();
    // Sedang pindah folder: "Lainnya" milik folder lama tidak dibawa ke folder baru.
    if (q.tuju) return;
    pindahFokus = "tabel";
    set({ minta: { ...q, sort: "size", desc: true, keKecil: pilih.n } });
    void muat();
  },
  ambil: (indeks) => {
    const { hal } = get();
    antre = [...new Set(indeks.map((i) => Math.floor(i / HALAMAN)))].filter((p) => !hal[p] && !diminta.has(p));
    pompa();
  },
}));

/** Hanya untuk test. */
export function resetPeta(): void {
  urutanMinta++;
  buangHalaman();
  dicari = "";
  pindahFokus = null;
  usePeta.setState(AWAL);
}
usePeta.subscribe(lengkapi);

// Porsi yang pertama mengalah di jendela sempit, supaya nama dan penandanya tetap terbaca.
const KOLOM = "minmax(160px,1fr) 88px minmax(0,128px) 96px 96px";
const JUDUL_KOLOM: { kunci: SortKey; nama: string; kanan?: boolean }[] = [
  { kunci: "name", nama: "Nama" },
  { kunci: "size", nama: "Ukuran", kanan: true },
  { kunci: "size", nama: "Porsi" },
  { kunci: "files", nama: "Jumlah file", kanan: true },
  { kunci: "mtime", nama: "Diubah" },
];

function Tengah({ ikon: Ikon, judul, children }: { ikon: typeof HardDrive; judul: string; children?: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
      <Ikon aria-hidden="true" size={32} className="text-sec" />
      <h1 className="text-panel font-semibold text-text">{judul}</h1>
      {children}
    </div>
  );
}

/** Drive yang dipilih belum punya hasil pindaian: jelaskan keadaannya dan tawarkan langkah berikutnya. */
function BelumDipindai() {
  const { root, drive } = useSelectedDrive();
  const drives = useApp((s) => s.drives);
  const huruf = root ? driveLetter({ root }) : "";
  if (!root) return <Tengah ikon={HardDrive} judul={drives ? "Pilih drive atau folder" : "Memeriksa drive…"}>{drives ? <p className="text-body text-sec">Pilih drive di sisi kiri, atau pakai tombol Pilih folder.</p> : null}</Tengah>;
  if (!drive) return <Tengah ikon={HardDrive} judul={`Drive ${huruf} tidak ditemukan`}><p className="text-body text-sec">Colokkan lagi drive itu, atau pilih drive lain.</p></Tengah>;
  if (drive.status === "memeriksa") return <Tengah ikon={HardDrive} judul={`Memeriksa drive ${huruf}`}><p className="flex items-center gap-2 text-body text-sec"><Spinner />Menunggu drive menjawab.</p></Tengah>;
  if (drive.status === "tidak_tersedia") return <Tengah ikon={HardDrive} judul={`Drive ${huruf} tidak tersedia`}><p className="text-body text-sec">Drive tidak menjawab atau tidak bisa dibaca.</p></Tengah>;
  return (
    <Tengah ikon={HardDrive} judul={`${huruf} belum dipindai`}>
      <p className="max-w-[360px] text-body text-sec">Pindai untuk melihat folder mana yang paling memakan ruang. Memindai hanya membaca.</p>
      <Button kind="primary" icon={Play} className="mt-2" onClick={() => useApp.getState().requestScan(root)}>Pindai {huruf}</Button>
    </Tengah>
  );
}

function DaftarTidakTerbaca({ root, node, versi, onClose }: { root: string; node: number; versi: number; onClose: () => void }) {
  const [hasil, setHasil] = useState<Awaited<ReturnType<typeof api.unreadableList>> | null>(null);
  const [galat, setGalat] = useState<string | null>(null);
  useEffect(() => {
    let lepas = false;
    api.unreadableList({ root, node, versi }).then(
      (r) => !lepas && setHasil(r),
      (e) => !lepas && setGalat(toAppError(e).pesan),
    );
    return () => {
      lepas = true;
    };
  }, [root, node, versi]);
  const kunciJalur = useCallback((i: number) => hasil?.items[i].path ?? i, [hasil]);
  return (
    <Dialog open onClose={onClose} labelledBy="judul-tak-terbaca">
      <h2 id="judul-tak-terbaca" className="text-panel font-semibold text-text">Tidak bisa dibaca</h2>
      <p className="mt-1 text-small text-sec">Isinya tidak ikut dihitung, jadi ukuran sebenarnya bisa lebih besar.</p>
      {galat ? <p role="alert" className="mt-4 text-small text-text">{galat}</p> : null}
      {!hasil && !galat ? <p className="mt-4 flex items-center gap-2 text-small text-sec"><Spinner />Memuat…</p> : null}
      {hasil ? (
        <>
          <p className="mt-4 text-meta text-sec">
            <Num>{formatCount(hasil.total)}</Num> item
            {hasil.total > hasil.items.length ? <>, menampilkan <Num>{formatCount(hasil.items.length)}</Num> pertama</> : null}
          </p>
          <div className="mt-2 h-60">
            <VirtualList
              label="Daftar yang tidak bisa dibaca"
              count={hasil.items.length}
              rowHeight={52}
              getKey={kunciJalur}
              renderRow={(i) => (
                <div className="min-w-0">
                  <p className="truncate text-small text-text"><PathText path={hasil.items[i].path} max={52} /></p>
                  <p className="text-meta text-sec">{hasil.items[i].reason}</p>
                </div>
              )}
            />
          </div>
        </>
      ) : null}
      <div className="mt-4 flex justify-end">
        <Button onClick={onClose} keycap="Esc">Tutup</Button>
      </div>
    </Dialog>
  );
}

function Baris({ c, now }: { c: Child; now: number }) {
  const Ikon = c.link ? Link2 : c.is_dir ? Folder : File;
  const takTerbaca = c.unreadable;
  // Sebagian terbaca dan hasilnya 0: ukuran dan jumlah filenya tidak diketahui, bukan nol.
  const takDiketahui = takTerbaca || (c.tidak_lengkap && c.size === 0);
  const nama = c.name;
  return (
    <>
      <GridCell className="gap-2 pr-3">
        <Ikon aria-hidden="true" size={16} className="shrink-0 text-sec" />
        <span aria-hidden="true" title={KATEGORI[c.category].nama} className={cx("size-2 shrink-0 rounded-full", KATEGORI[c.category].kelas)} />
        <span className="min-w-0 truncate" title={nama}>{nama}</span>
        <span className="sr-only">, {KATEGORI[c.category].nama}</span>
        {c.protected ? <Gembok /> : null}
        {c.link ? <span className="shrink-0 text-meta text-sec">tautan</span> : null}
        {takTerbaca ? <span className="shrink-0 text-meta text-sec">tidak bisa dibaca</span> : null}
        {c.tidak_lengkap ? <span className="shrink-0 text-meta text-sec">tidak lengkap</span> : null}
      </GridCell>
      <GridCell className="justify-end">
        {takDiketahui ? <span className="text-meta whitespace-nowrap text-sec">{NA}</span> : <Num className="whitespace-nowrap">{ukuranTeks(c)}</Num>}
      </GridCell>
      <GridCell className="gap-2 px-3">
        {takDiketahui ? null : (
          <>
            <Meter label={`Porsi ${nama}`} value={c.share} tone="ink" />
            <Num className="w-10 shrink-0 text-right text-meta text-sec">{formatPct(c.share)}</Num>
          </>
        )}
      </GridCell>
      <GridCell className="justify-end pr-3">
        {takDiketahui ? <span className="text-meta whitespace-nowrap text-sec">{NA}</span> : <Num>{countOrNA(c.files)}</Num>}
      </GridCell>
      <GridCell className="text-small text-sec">
        <span className="truncate text-small">{relTimeOrNA(c.mtime, now)}</span>
      </GridCell>
    </>
  );
}

function Isi({ data }: { data: ChildrenView }) {
  const { sort, desc, pilih, memuat, usang, hal, buka, urut, pilihBaru, keKecil, ambil } = usePeta();
  const scans = usePindai((s) => s.scans) ?? [];
  const memuatDaftar = usePindai((s) => s.memuatDaftar);
  const info = scans.find((s) => s.root.toLowerCase() === data.root.toLowerCase());
  const now = useSekarang();
  const hilang = useDriveHilang(data.root);
  const [daftar, setDaftar] = useState(false);
  const bagian = useRef<HTMLElement>(null);

  const jumlah = data.items_total;
  const petaIndeks = useMemo(() => new Map(data.peta.filter((c) => c.indeks !== null).map((c) => [c.indeks!, c])), [data]);
  const ambilBaris = useCallback((i: number) => hal[Math.floor(i / HALAMAN)]?.[i % HALAMAN] ?? petaIndeks.get(i), [hal, petaIndeks]);
  const lainnya = pilih.jenis === "lainnya" ? (data.peta.find((c) => c.id === null) ?? null) : null;
  // Sorot dan bilah bawah berasal dari sumber yang sama; aksinya mati selama barisnya mungkin usang (`sasaranPilihan`).
  const sasaran = itemPilihan({ data, hal, pilih });
  const terpilih = lainnya ?? sasaran?.item ?? null;
  const indeksSorot = pilih.jenis === "posisi" ? pilih.indeks : sasaran && pilih.jenis === "item" ? pilih.indeks : null;
  const memuatPilihan = pilih.jenis === "posisi" || (pilih.jenis === "item" && !sasaran);
  // Petak yang menyala: milik item itu, atau "Lainnya" bila itemnya digabung.
  const petakPilih = !terpilih ? null : terpilih.id !== null && data.peta.some((c) => c.id === terpilih.id) ? String(terpilih.id) : terpilih.size > 0 ? "lainnya" : null;
  const folder = folderDari(data);
  // Kunci baris: path lengkap item; null selama barisnya belum dimuat.
  const kunciBaris = useCallback((i: number) => {
    const c = ambilBaris(i);
    return c ? gabungPath(folder, c.name) : null;
  }, [ambilBaris, folder]);
  const takTerbaca = data.node_unreadable || (data.total === 0 && data.unreadable > 0);
  const induk = data.crumbs.length > 1 ? data.crumbs[data.crumbs.length - 2][0] : null;

  /** Ingat di mana fokus berada supaya sesudah berpindah folder ia tidak hilang. */
  function pindah(node: number, asal?: string) {
    pindahFokus = "peta";
    ingatFokus();
    buka(node, asal);
  }
  const naik = () => induk !== null && pindah(induk, data.crumbs[data.crumbs.length - 1][1]);
  const masuk = (c: Child) => bisaDimasuki(c) && c.id !== null && pindah(c.id);
  useShortcut("Backspace", naik, { enabled: induk !== null });
  useShortcut("Delete", hapusPilihan);

  const pilihIndeks = (i: number) => {
    const c = ambilBaris(i);
    pilihBaru(c ? { jenis: "item", nama: c.name, indeks: i } : { jenis: "posisi", indeks: i });
  };
  const pilihPetak = (kunci: string) => {
    if (kunci === "lainnya") return pilihBaru({ jenis: "lainnya" });
    const c = data.peta.find((x) => kunciAnak(x) === kunci);
    if (c && c.indeks !== null) pilihBaru({ jenis: "item", nama: c.name, indeks: c.indeks });
  };
  const muatHalaman = useCallback((i: number[]) => ambil(i), [ambil, data]);

  useEffect(() => {
    if (!pindahFokus || memuat) return;
    const el = bagian.current;
    // Tanpa pilihan, fokus ke perhentian Tab peta: fokus tidak memilih apa pun, panah pertama yang memilih.
    const pemilih = petakPilih !== null ? `[data-kunci="${petakPilih}"]` : pilih.jenis === "kosong" ? '[data-kunci][tabindex="0"]' : null;
    const petak = pemilih === null ? null : el?.querySelector<HTMLElement>(pemilih);
    const grid = el?.querySelector<HTMLElement>('[role="grid"]');
    const sasaran = (pindahFokus === "tabel" ? grid : (petak ?? grid)) ?? el?.querySelector<HTMLElement>("[aria-current=location]");
    // Treemap baru menggambar petaknya sesudah mengukur wadah: tunggu sampai ada.
    if (sasaran === grid && pindahFokus === "peta" && pemilih !== null && data.peta.length > 0 && !petak) {
      const tunggu = requestAnimationFrame(() => {
        (el?.querySelector<HTMLElement>(pemilih) ?? grid)?.focus();
        pindahFokus = null;
      });
      return () => cancelAnimationFrame(tunggu);
    }
    sasaran?.focus();
    pindahFokus = null;
  });

  // Jalur yang dalam: tampilkan akar dan dua tingkat terakhir.
  const remah = data.crumbs.length > 4 ? [data.crumbs[0], null, ...data.crumbs.slice(-2)] : data.crumbs;
  const adaPeta = data.peta.length > 0;
  const legenda = Object.values(KATEGORI);

  return (
    <section ref={bagian} data-isi-folder className="flex h-full flex-col gap-3" aria-busy={memuat || undefined}>
      <h1 className="sr-only">Peta Disk</h1>
      {info?.perlu_pindai_ulang ? (
        <div className="flex shrink-0 items-center gap-3 rounded-card border border-line bg-raised px-4 py-2">
          <p className="min-w-0 flex-1 text-small text-text">Isi disk berubah, jadi angka di sini mungkin usang.</p>
          <Button size="sm" onClick={() => useApp.getState().requestScan(data.root)}>Pindai ulang</Button>
        </div>
      ) : null}
      {hilang ? <p role="status" className="shrink-0 rounded-card border border-line bg-raised px-4 py-2 text-small text-text">Drive {hilang} tidak terhubung. Angka di bawah berasal dari pindaian sebelumnya.</p> : null}
      <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2">
        <button
          type="button"
          aria-label="Kembali satu tingkat"
          title={induk === null ? undefined : `Kembali ke ${data.crumbs[data.crumbs.length - 2][1]} (Backspace)`}
          disabled={induk === null}
          onClick={naik}
          className="-mr-2 grid size-8 shrink-0 place-items-center rounded-control border border-line bg-card text-text transition-colors hover:bg-raised disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:bg-card"
        >
          <ArrowLeft aria-hidden="true" size={16} />
        </button>
        <nav aria-label="Lokasi folder" className="flex min-w-60 flex-1 items-center gap-1">
          {remah.map((r, i) =>
            r === null ? (
              <span key="lompat" className="flex items-center gap-1 text-body text-sec"><ChevronRight aria-hidden="true" size={14} />…</span>
            ) : (
              <span key={r[0]} className="flex min-w-0 items-center gap-1">
                {i > 0 ? <ChevronRight aria-hidden="true" size={14} className="shrink-0 text-sec" /> : null}
                {r[0] === data.node ? (
                  <span aria-current="location" tabIndex={-1} title={folder} className="max-w-[240px] truncate text-panel font-semibold text-text">{r[1]}</span>
                ) : (
                  <button type="button" title={r[1]} onClick={() => pindah(r[0], data.crumbs[data.crumbs.findIndex((x) => x[0] === r[0]) + 1][1])} className="max-w-[160px] truncate rounded-control text-body text-sec hover:text-text hover:underline">
                    {r[1]}
                  </button>
                )}
              </span>
            ),
          )}
        </nav>
        {scans.length > 1 ? (
          <select aria-label="Hasil pindaian" value={data.root} onChange={(e) => {
            ingatFokus();
            usePindai.getState().lihat(e.target.value);
          }} className="h-7 max-w-[200px] rounded-control border border-line bg-card px-2 text-meta text-text">
            {scans.map((s) => (
              <option key={s.root} value={s.root}>{s.root}</option>
            ))}
          </select>
        ) : null}
        <p className="text-small text-sec">
          <Num className="text-text">{ukuranTeks({ size: data.total, unreadable: takTerbaca, tidak_lengkap: data.unreadable > 0 })}</Num> di folder ini
          {info ? `, dipindai ${formatLalu(info.waktu, now)}` : null}
        </p>
        {data.unreadable > 0 ? (
          <button type="button" onClick={() => setDaftar(true)} className="rounded-control text-small font-medium text-accent-ink underline">
            <Num>{formatCount(data.unreadable)}</Num> tidak bisa dibaca
          </button>
        ) : null}
        {memuat ? <p role="status" className="flex items-center gap-2 text-meta text-sec"><Spinner className="size-3" />Memperbarui daftar…</p> : null}
        {induk !== null ? (
          <p className="flex items-center gap-2 text-meta text-sec"><Key>Backspace</Key>naik folder</p>
        ) : null}
      </div>

      {jumlah === 0 ? (
        <Tengah ikon={FolderOpen} judul={data.node_unreadable ? "Folder ini tidak bisa dibaca." : "Folder ini kosong."} />
      ) : (
        <>
          <div className="min-h-24 shrink basis-0 grow-3">
            {adaPeta ? (
              <Treemap items={data.peta} selected={petakPilih} onSelect={pilihPetak} onOpen={masuk} onLainnya={keKecil} />
            ) : (
              <p className="flex h-full items-center justify-center rounded-card border border-line bg-card px-4 text-center text-body text-sec">
                {data.unreadable > 0
                  ? `Ukuran tidak tersedia: ${formatCount(data.unreadable)} item di folder ini tidak bisa dibaca${data.sebab_tak_terbaca ? ` (${data.sebab_tak_terbaca})` : ""}. Tidak ada petak yang bisa digambar.`
                  : "Semua item di folder ini berukuran 0 B, jadi tidak ada petak yang bisa digambar."}
              </p>
            )}
          </div>
          <ul aria-label="Arti warna" className="flex shrink-0 flex-wrap gap-x-4 gap-y-1">
            {legenda.map((k) => (
              <li key={k.nama} className="flex items-center gap-2 text-meta text-sec">
                <span aria-hidden="true" className={cx("size-2 rounded-full", k.kelas)} />
                {k.nama}
              </li>
            ))}
          </ul>
          <div className="min-h-40 basis-0 grow-4 rounded-card border border-line bg-card">
            <VirtualList
              // Folder lain adalah daftar lain: kursornya mulai dari baris pertama.
              key={`${data.versi}|${data.node}`}
              role="grid"
              label="Isi folder"
              tandaiTepi
              columns={KOLOM}
              count={jumlah}
              getKey={kunciBaris}
              activeIndex={indeksSorot}
              onActiveKeyChange={(_, i) => pilihIndeks(i)}
              onActivePending={pilihIndeks}
              onActivate={(i) => {
                const c = ambilBaris(i);
                if (c) masuk(c);
              }}
              gulirKe={`${data.versi}|${data.node}|${sort}|${desc}`}
              onTampil={muatHalaman}
              header={JUDUL_KOLOM.map((j) => (
                <ColumnHeader
                  key={j.nama}
                  className={cx(j.kanan && "justify-end pr-3", j.nama === "Ukuran" && "pr-0", j.nama === "Porsi" && "px-3")}
                  sort={j.kunci === sort && j.nama !== "Porsi" ? (desc ? "desc" : "asc") : null}
                  onSort={() => urut(j.kunci)}
                >
                  {j.nama}
                </ColumnHeader>
              ))}
              renderRow={(i) => {
                const c = ambilBaris(i);
                return c ? <Baris c={c} now={now} /> : <GridCell className="text-sec">Memuat…</GridCell>;
              }}
            />
          </div>
        </>
      )}

      {terpilih ? (
        <BilahPilihan
          nama={terpilih.name}
          ukuran={`${ukuranTeks(terpilih)}${terpilih.tidak_lengkap ? " (tidak lengkap)" : ""}`}
          path={sasaran?.path ?? null}
          terlindungi={terpilih.protected}
          menunggu={memuat || memuatDaftar}
          usang={usang}
          keterangan={usang && !memuat ? "Daftar ini belum diperbarui. Tekan Coba lagi di atas." : penjelasan(terpilih)}
          hapus={{
            alasan: lainnya
              ? "Pilih satu item untuk dihapus"
              : terpilih.protected
                ? TERLINDUNGI
                : !sasaran || memuat || memuatDaftar || usang
                  ? "Tunggu daftar selesai diperbarui"
                  : null,
            onHapus: hapusPilihan,
          }}
        />
      ) : jumlah > 0 ? (
        <BilahPilihan nama={null} kosong={!memuatPilihan} ukuran="" path={null} terlindungi={false} hapus={{ alasan: "Pilih item dulu", onHapus: hapusPilihan }} />
      ) : null}
      {daftar ? <DaftarTidakTerbaca root={data.root} node={data.node} versi={data.versi} onClose={() => setDaftar(false)} /> : null}
    </section>
  );
}

/** Layar Peta Disk (R-4, R-7 sampai R-10). */
export function PetaDisk() {
  const scans = usePindai((s) => s.scans);
  const galatDaftar = usePindai((s) => s.galatDaftar);
  const lihatRoot = usePindai((s) => s.lihatRoot);
  const versi = usePindai((s) => s.scans?.find((x) => x.root === s.lihatRoot)?.versi ?? 0);
  const revisi = usePindai((s) => s.revisi);
  const gagal = usePindai((s) => s.gagal);
  const data = usePeta((s) => s.data);
  const galat = usePeta((s) => s.galat);
  const bisaUlang = usePeta((s) => s.usang && !s.memuat);

  useEffect(() => {
    if (lihatRoot !== null) usePeta.getState().tampilkan(lihatRoot, versi);
  }, [lihatRoot, versi, revisi]);

  let isi: ReactNode;
  if (scans === null) {
    isi = galatDaftar ? (
      <Tengah ikon={HardDrive} judul="Hasil pindaian tidak bisa dibaca">
        <p className="text-body text-sec">{galatDaftar.pesan}</p>
        <Button onClick={() => void usePindai.getState().muat()}>Coba lagi</Button>
      </Tengah>
    ) : (
      <Tengah ikon={HardDrive} judul="Memuat hasil pindaian…" />
    );
  } else if (lihatRoot === null) isi = <BelumDipindai />;
  else if (data && data.root.toLowerCase() === lihatRoot.toLowerCase()) isi = <Isi data={data} />;
  else if (galat) {
    isi = (
      <Tengah ikon={FolderOpen} judul="Folder tidak bisa ditampilkan">
        <p className="text-body text-sec">{galat.pesan}</p>
        <Button
          onClick={() => {
            pindahFokus = "peta";
            usePeta.getState().buka(null);
          }}
        >
          Coba lagi
        </Button>
      </Tengah>
    );
  } else isi = <Tengah ikon={HardDrive} judul="Memuat folder…" />;

  return (
    <div className="flex h-full flex-col gap-3">
      {gagal ? (
        <Notice tone="galat" title="Pemindaian gagal" className="shrink-0 rounded-card border">
          {gagal.path}: {gagal.pesan}
          <span className="mt-2 flex gap-2">
            <Button size="sm" onClick={() => useApp.getState().requestScan(gagal.path)}>Coba lagi</Button>
            <Button size="sm" kind="ghost" onClick={() => usePindai.getState().tutupGagal()}>Tutup</Button>
          </span>
        </Notice>
      ) : null}
      {galat && data && lihatRoot !== null ? (
        <div className="flex shrink-0 items-center gap-3">
          <p role="alert" className="text-small text-text">{galat.pesan}</p>
          {bisaUlang ? <Button size="sm" onClick={() => {
            pindahFokus = "peta";
            usePeta.getState().tampilkan(lihatRoot, versi);
          }}>Coba lagi</Button> : null}
        </div>
      ) : null}
      <div className="min-h-0 flex-1">{isi}</div>
    </div>
  );
}
