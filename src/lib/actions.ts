/**
 * Satu tempat untuk operasi yang mengubah disk. Hanya satu operasi berjalan di seluruh aplikasi, pindah termasuk, dan
 * dialog operasi yang sedang berjalan tidak pernah ditutup oleh operasi lain.
 */
import { create } from "zustand";
import { api, toAppError } from "./api";
import { formatCount } from "./format";
import { usePindai } from "./scan";
import { useApp } from "./store";
import type { OpReport } from "./types";

export type Operasi = "pindah" | "hapus" | "karantina" | "urungkan" | "kosongkan";

/** Yang tampil di dialog operasi global (dipasang di App, jadi tampil di layar mana pun). */
export type TampilOperasi = { jenis: "mengurungkan" } | { jenis: "hasil_urung"; laporan: OpReport };

interface AksiState {
  sibuk: Operasi | null;
  tampil: TampilOperasi | null;
}

export const useAksi = create<AksiState>(() => ({ sibuk: null, tampil: null }));

export const PESAN_SIBUK = "Operasi lain masih berjalan. Tunggu sampai selesai, lalu urungkan dari Riwayat.";

/** Ambil giliran; false bila operasi lain sedang berjalan. Pemanggil wajib memanggil `selesai` di `finally`. */
export function mulai(op: Operasi): boolean {
  if (useAksi.getState().sibuk !== null) return false;
  useAksi.setState({ sibuk: op });
  return true;
}

export function selesai(op: Operasi): void {
  if (useAksi.getState().sibuk === op) useAksi.setState({ sibuk: null });
}

export const tutupOperasi = (): void => useAksi.setState({ tampil: null });

/** Dialog lain yang harus ditutup sebelum dialog urungkan tampil (mis. ringkasan pindah). */
const penutup = new Set<() => void>();
export function saatUrungkan(tutup: () => void): void {
  penutup.add(tutup);
}

/**
 * Urungkan operasi `opId`, selalu yang itu, bukan "yang terakhir". Ditolak selagi ada operasi berjalan, tanpa menyentuh
 * dialognya. Hasil yang perlu dibaca tampil di dialog global; selebihnya cukup toast.
 */
export async function urungkan(opId: number): Promise<void> {
  if (!mulai("urungkan")) {
    useApp.getState().pushToast({ tone: "info", message: PESAN_SIBUK });
    return;
  }
  penutup.forEach((tutup) => tutup());
  useAksi.setState({ tampil: { jenis: "mengurungkan" } });
  try {
    const r = await api.undo({ op_id: opId });
    await usePindai.getState().terapkanLaporan(r);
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
    useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });
  } finally {
    selesai("urungkan");
    await useApp.getState().loadHistoryCount();
  }
}

/** Hanya untuk test. */
export function resetAksi(): void {
  useAksi.setState({ sibuk: null, tampil: null });
}
