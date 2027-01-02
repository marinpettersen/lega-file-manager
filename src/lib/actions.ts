/**
 * Satu tempat untuk operasi yang mengubah disk: hapus, karantina, urungkan, dan kosongkan (pindah mengambil giliran di
 * sini juga). Hanya satu operasi berjalan di seluruh aplikasi, dan dialog operasi yang sedang berjalan tidak pernah
 * ditutup oleh operasi lain.
 *
 * Aturan pokok hapus: yang dikirim ke backend persis yang tampil di dialog. Permintaan dibekukan saat dialog dibuka;
 * bila sumbernya berubah, dialognya tidak bisa dikonfirmasi.
 */
import { create } from "zustand";
import { api, toAppError } from "./api";
import { driveLetter, recycleView } from "./drive";
import { formatCount } from "./format";
import { usePindai } from "./scan";
import { isDialogOpen } from "./shortcuts";
import { notify, useApp } from "./store";
import type { HistoryRow, OpReport } from "./types";

export type Operasi = "pindah" | "hapus" | "karantina" | "urungkan" | "kosongkan";

/** Penghapusan yang menunggu konfirmasi, beku sejak dialog dibuka. */
export interface PermintaanHapus {
  perintah: { jenis: "item"; paths: readonly string[] } | { jenis: "duplikat"; pilihan: readonly { group: string; keep: string }[] };
  /** Jumlah yang dipilih: item, atau file untuk duplikat (bisa lebih besar dari `paths`). */
  jumlah: number;
  satuan: "file" | "item";
  /** Jumlah file termasuk isi folder; null = tidak diketahui. */
  berkas: number | null;
  /** null = ukuran tidak diketahui. */
  bytes: number | null;
  tidakLengkap: boolean;
  /** Path yang dipilih, untuk daftar di dialog. */
  paths: readonly string[];
  /** Hal yang perlu diperhatikan sebelum menghapus, mis. semua salinan sebuah grup ikut. */
  peringatan: readonly string[];
  catatan?: string;
  /** false begitu yang dipilih atau hasil pindaiannya berubah. */
  masihSama: () => boolean;
  /** Berlangganan perubahan di luar store bersama (mis. tampilan Peta Disk). Mengembalikan pelepas. */
  ikuti?: (cek: () => void) => () => void;
}

export type CaraHapus = "hapus" | "karantina";

/** Yang tampil di dialog operasi global (dipasang di App, jadi tampil di layar mana pun). */
export type TampilOperasi =
  | { jenis: "konfirmasi_hapus"; p: PermintaanHapus }
  | { jenis: "menjalankan"; cara: CaraHapus }
  | { jenis: "hasil_hapus"; cara: CaraHapus; laporan: OpReport; tidakLengkap: boolean }
  | { jenis: "galat"; judul: string; pesan: string }
  | { jenis: "mengurungkan" }
  | { jenis: "hasil_urung"; laporan: OpReport }
  // `ke` naik tiap "buka lagi": dialognya dipasang ulang dengan angka baru.
  | { jenis: "konfirmasi_urung"; baris: HistoryRow; ke?: number }
  | { jenis: "kosongkan_bin"; root: string; ke?: number }
  | { jenis: "kosongkan_karantina"; baris: HistoryRow; ke?: number };

interface AksiState {
  sibuk: Operasi | null;
  tampil: TampilOperasi | null;
  /** Naik tiap sebuah operasi selesai; layar Riwayat memuat ulang karenanya. */
  versiRiwayat: number;
}

export const useAksi = create<AksiState>(() => ({ sibuk: null, tampil: null, versiRiwayat: 0 }));

export const PESAN_SIBUK = "Operasi lain masih berjalan. Tunggu sampai selesai, lalu urungkan dari Riwayat.";
/** Galat yang terjadi sebelum satu file pun disentuh. */
export const DITOLAK_DI_AWAL: ReadonlySet<string> = new Set([
  "terlindungi", "operasi_berjalan", "riwayat_tidak_tersedia", "riwayat_tidak_bisa_ditulis", "path_tidak_valid", "path_tidak_dipindai", "path_ambigu",
  "akar_pindaian", "tidak_berlaku", "tidak_ada_pilihan", "grup_ganda", "grup_tidak_ada", "salinan_tidak_dikenal", "salinan_semua", "salinan_tak_terperiksa",
]);

/** Ambil giliran; false bila operasi lain sedang berjalan. Pemanggil wajib memanggil `selesai` di `finally`. */
export function mulai(op: Operasi): boolean {
  if (useAksi.getState().sibuk !== null) return false;
  useAksi.setState({ sibuk: op });
  return true;
}

export function selesai(op: Operasi): void {
  if (useAksi.getState().sibuk === op) useAksi.setState((s) => ({ sibuk: null, versiRiwayat: s.versiRiwayat + 1 }));
}

/** Toast hapus yang ditunda selagi ringkasannya terbuka, supaya tidak menutupi tombol dialog. */
let toastTertunda: { op: number; umumkan: () => void } | null = null;
function tampilkanTertunda(): void {
  const t = toastTertunda;
  toastTertunda = null;
  t?.umumkan();
}
/** Dialog operasi lain yang tersisih oleh sebuah urungkan; kembali sesudah urungkan itu selesai dibaca. */
let sesudahUrung: TampilOperasi | null = null;
export const tutupOperasi = (): void => {
  const balik = sesudahUrung;
  sesudahUrung = null;
  useAksi.setState({ tampil: balik });
  if (!balik) tampilkanTertunda();
};

/** Buka dialog operasi baru hanya dari keadaan tenang: tidak ada operasi berjalan dan tidak ada dialog lain. */
const tenang = (): boolean => useAksi.getState().sibuk === null && useAksi.getState().tampil === null && !isDialogOpen();

const galatToast = (pesan: string) => useApp.getState().pushToast({ tone: "error", message: pesan });

/** Dialog lain yang harus ditutup sebelum dialog urungkan tampil (mis. ringkasan pindah). */
const penutup = new Set<(opId: number) => void>();
export function saatUrungkan(tutup: (opId: number) => void): void {
  penutup.add(tutup);
}

// --- hapus dan karantina ---

export function mintaHapus(p: PermintaanHapus): void {
  if (tenang()) useAksi.setState({ tampil: { jenis: "konfirmasi_hapus", p } });
}

/** Sesudah sebuah perintah: angka di semua layar, lencana Riwayat, dan ukuran Recycle Bin. */
async function segarkan(r: OpReport | null): Promise<void> {
  if (r) await usePindai.getState().terapkanLaporan(r);
  else await usePindai.getState().muat();
  void useApp.getState().refreshDrives();
  await useApp.getState().loadHistoryCount();
}

async function jalankan(cara: CaraHapus, panggil: () => Promise<OpReport>, tidakLengkap: boolean): Promise<void> {
  if (!mulai(cara)) {
    galatToast("Operasi lain masih berjalan. Tunggu sampai selesai, lalu coba lagi.");
    return;
  }
  useAksi.setState({ tampil: { jenis: "menjalankan", cara } });
  try {
    let r: OpReport;
    try {
      r = await panggil();
    } catch (e) {
      const galat = toAppError(e);
      const diawal = DITOLAK_DI_AWAL.has(galat.kode);
      useAksi.setState({
        tampil: {
          jenis: "galat",
          judul: cara === "karantina" ? (diawal ? "Tidak ada yang dipindahkan" : "Karantina berhenti") : diawal ? "Tidak ada yang dihapus" : "Penghapusan berhenti",
          pesan: diawal ? galat.pesan : `${galat.pesan.replace(/[.\s]+$/, "")}. Sebagian mungkin sudah dipindahkan. Periksa Riwayat.`,
        },
      });
      if (!diawal) await segarkan(null);
      return;
    }
    await segarkan(r);
    const berhasil = r.done.filter((d) => d.ok).length;
    const onUndo = () => void urungkan(r.op_id);
    const umumkan = () => {
      if (berhasil === 0) return;
      if (cara === "hapus") notify.dipindahkan({ bytes: tidakLengkap && r.bytes === 0 ? null : r.bytes, items: berhasil, tidakLengkap, onUndo });
      else
        useApp.getState().pushToast({
          message: `${formatCount(berhasil)} item dipindahkan ke karantina`,
          detail: "Ruang belum bertambah sampai karantina dikosongkan.",
          action: { label: "Urungkan", onClick: onUndo },
          duration: 10_000,
        });
    };
    const perluDibaca =
      r.skipped.length > 0 || berhasil < r.done.length || r.renamed.length > 0 || r.journal_error !== null || r.perlu_pindai_ulang.length > 0 || r.dibatalkan;
    if (perluDibaca) {
      toastTertunda = { op: r.op_id, umumkan };
      useAksi.setState({ tampil: { jenis: "hasil_hapus", cara, laporan: r, tidakLengkap } });
    } else {
      tutupOperasi();
      umumkan();
    }
  } finally {
    selesai(cara);
  }
}

/** Menjalankan permintaan yang dikonfirmasi. Tidak mengirim apa pun bila sumbernya sudah berubah. */
export function jalankanHapus(p: PermintaanHapus): void {
  const t = useAksi.getState().tampil;
  if (t?.jenis !== "konfirmasi_hapus" || t.p !== p || !p.masihSama()) return;
  const c = p.perintah;
  void jalankan("hapus", () => (c.jenis === "item" ? api.deleteItems({ paths: [...c.paths] }) : api.deleteDuplicates({ selections: [...c.pilihan] })), p.tidakLengkap);
}

/** Karantina untuk persis item yang ditolak Recycle Bin; keputusan tersendiri dari dialog hasil. */
export function karantinakan(paths: readonly string[]): void {
  tampilkanTertunda(); // yang sudah masuk Recycle Bin tetap diumumkan, dengan Urungkan-nya sendiri
  const t = useAksi.getState().tampil;
  if (t?.jenis !== "hasil_hapus") return;
  void jalankan("karantina", () => api.quarantineItems({ paths: [...paths] }), t.tidakLengkap);
}

// --- urungkan ---

const DITOLAK_URUNG: ReadonlySet<string> = new Set(["tidak_bisa_diurungkan", "entri_tidak_ada", "tidak_ada_yang_diurungkan"]);

/**
 * Urungkan operasi `opId`, selalu yang itu, bukan "yang terakhir". Ditolak selagi ada operasi berjalan, tanpa menyentuh
 * dialognya. Hasil yang perlu dibaca tampil di dialog global; selebihnya cukup toast.
 */
export async function urungkan(opId: number): Promise<void> {
  if (!mulai("urungkan")) {
    useApp.getState().pushToast({ tone: "info", message: PESAN_SIBUK });
    return;
  }
  // Hanya ringkasan dan toast milik operasi ini yang dibuang: toast lama tidak boleh menghapus milik operasi yang baru.
  if (toastTertunda?.op === opId) toastTertunda = null;
  const t = useAksi.getState().tampil;
  // Hasil urungkan dan galat hanya sementara: keduanya tidak menggantikan dialog yang sudah tersisih.
  if (t && t.jenis !== "galat" && t.jenis !== "hasil_urung") sesudahUrung = t;
  const milikIni =
    (sesudahUrung?.jenis === "hasil_hapus" && sesudahUrung.laporan.op_id === opId) || (sesudahUrung?.jenis === "konfirmasi_urung" && sesudahUrung.baris.id === opId);
  if (milikIni) sesudahUrung = null;
  penutup.forEach((tutup) => tutup(opId));
  useAksi.setState({ tampil: { jenis: "mengurungkan" } });
  try {
    const r = await api.undo({ op_id: opId });
    await segarkan(r);
    const kembali = r.done.filter((d) => d.ok).length;
    const perluDibaca =
      r.skipped.length > 0 || kembali < r.done.length || r.renamed.length > 0 || r.journal_error !== null || r.perlu_pindai_ulang.length > 0;
    if (perluDibaca) useAksi.setState({ tampil: { jenis: "hasil_urung", laporan: r } });
    else {
      tutupOperasi();
      useApp.getState().pushToast({ tone: "success", message: `${formatCount(kembali)} item dikembalikan` });
    }
  } catch (e) {
    tutupOperasi();
    const galat = toAppError(e);
    if (DITOLAK_DI_AWAL.has(galat.kode) || DITOLAK_URUNG.has(galat.kode)) {
      galatToast(galat.pesan);
      await useApp.getState().loadHistoryCount();
    } else {
      galatToast(`${galat.pesan.replace(/[.\s]+$/, "")}. Sebagian item mungkin sudah kembali. Periksa Riwayat.`);
      await segarkan(null);
    }
  } finally {
    selesai("urungkan");
  }
}

export function mintaUrung(baris: HistoryRow): void {
  if (tenang()) useAksi.setState({ tampil: { jenis: "konfirmasi_urung", baris } });
}

let mencariTerakhir = false;
/** Ctrl+Z (R-35): cari operasi terbaru yang masih bisa diurungkan, lalu minta konfirmasi yang menyebutnya. */
export async function mintaUrungTerakhir(): Promise<void> {
  if (mencariTerakhir || !tenang()) return;
  mencariTerakhir = true;
  try {
    let baris: HistoryRow | undefined;
    for (let offset = 0; ; ) {
      const r = await api.history({ offset, limit: 100 });
      baris = r.items.find((b) => b.bisa_diurungkan);
      offset += r.items.length;
      if (baris || r.items.length === 0 || offset >= r.total) break;
    }
    if (baris) mintaUrung(baris);
    else if (tenang()) useApp.getState().pushToast({ tone: "info", message: "Tidak ada operasi yang bisa diurungkan." });
  } catch (e) {
    galatToast(toAppError(e).pesan);
  } finally {
    mencariTerakhir = false;
  }
}

// --- kosongkan (permanen, R-31) ---

export function mintaKosongkanBin(root: string): void {
  if (tenang()) useAksi.setState({ tampil: { jenis: "kosongkan_bin", root } });
}

export function mintaKosongkanKarantina(baris: HistoryRow): void {
  if (tenang()) useAksi.setState({ tampil: { jenis: "kosongkan_karantina", baris } });
}

async function kosongkan<T>(f: () => Promise<T>): Promise<T> {
  if (!mulai("kosongkan")) throw { kode: "operasi_berjalan", pesan: "Operasi lain masih berjalan. Tunggu sampai selesai, lalu coba lagi." };
  try {
    return await f();
  } finally {
    selesai("kosongkan");
    void useApp.getState().refreshDrives();
    void useApp.getState().loadHistoryCount();
  }
}

/**
 * Membuka ulang dialog `t` dengan angka terbaru. Bin yang ternyata sudah kosong atau tidak bisa dikosongkan lagi ditutup
 * dengan pemberitahuan.
 */
export async function bukaLagi(t: TampilOperasi): Promise<void> {
  if (t.jenis !== "konfirmasi_urung" && t.jenis !== "kosongkan_bin" && t.jenis !== "kosongkan_karantina") return;
  if (t.jenis === "kosongkan_bin") {
    await useApp.getState().refreshDrives(t.root);
    const d = useApp.getState().drives?.find((x) => x.root === t.root);
    const v = d ? recycleView(d) : null;
    if (useAksi.getState().tampil !== t) return;
    if (!v || v.jenis === "tanpa" || v.jenis === "mati" || (v.jenis === "ada" && v.kosong)) {
      tutupOperasi();
      useApp.getState().pushToast({ tone: "info", message: `Tidak ada yang bisa dikosongkan di drive ${driveLetter({ root: t.root })}.` });
      return;
    }
  }
  if (useAksi.getState().tampil === t) useAksi.setState({ tampil: { ...t, ke: (t.ke ?? 0) + 1 } });
}

export async function kosongkanBin(root: string, harap: { volume: string | null; bytes: number | null; items: number | null }): Promise<void> {
  const huruf = driveLetter({ root });
  try {
    const r = await kosongkan(() => api.emptyRecycleBin({ drive: root, ...harap }));
    notify.dibebaskan({ freed: r.freed, detail: r.peringatan ?? `Recycle Bin drive ${huruf} dikosongkan` });
  } catch (e) {
    const galat = toAppError(e);
    // `isi_berubah` cukup di dialog: tidak ada yang gagal, hanya perlu dilihat lagi.
    if (galat.kode !== "isi_berubah") galatToast(`Recycle Bin drive ${huruf} gagal dikosongkan. ${galat.pesan}`);
    throw e;
  }
}

export async function kosongkanKarantina(opId: number, sidik: string): Promise<void> {
  try {
    const r = await kosongkan(() => api.emptyQuarantine({ op_id: opId, sidik }));
    notify.dibebaskan({ freed: r.freed, tempat: "Karantina", detail: r.peringatan ?? "Karantina dikosongkan" });
  } finally {
    // Juga sesudah gagal sebagian: ukuran dan tanda "perlu dipindai ulang" di semua layar (R-30).
    void usePindai.getState().muat();
  }
}

/** Hanya untuk test. */
export function resetAksi(): void {
  toastTertunda = null;
  sesudahUrung = null;
  mencariTerakhir = false;
  useAksi.setState({ sibuk: null, tampil: null, versiRiwayat: 0 });
}
