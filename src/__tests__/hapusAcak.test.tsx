/**
 * Uji acak alur hapus dengan model sendiri: perintah hapus menerima PERSIS daftar beku dari dialog yang dikonfirmasi
 * pengguna, satu kali, dan selain itu tidak menerima apa pun.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "../App";
import { usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import { adaDialog, BESAR, ISI, jeda, klik, lapor, pasang, perubahan, tb } from "../test/hapus";
import { tunda } from "../test/dup";
import type { OpReport } from "../lib/types";

// Jam dipegang test: "terlalu cepat" dan "sesudah jeda" tidak boleh bergantung pada beban mesin.
let jam = 0;

beforeEach(() => {
  pasang();
  jam = 1_797_000_000_000;
  vi.spyOn(Date, "now").mockImplementation(() => jam);
  fireEvent.keyUp(window, { key: "Enter" });
});
afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

/** Yang boleh dipilih di tiap layar: nama baris dan path lengkapnya; `aman` false = terlindungi. */
const PILIHAN = {
  peta: ISI.map((c) => ({ nama: c.name, path: `C:\\${c.name}`, aman: !c.protected })),
  besar: BESAR.map((f) => ({ nama: f.path.slice(f.path.lastIndexOf("\\") + 1), path: f.path, aman: !f.protected })),
};
type Layar = keyof typeof PILIHAN;

async function jalankan(benih: number, langkah: number) {
  let s = benih;
  const acak = (n: number) => {
    s = (s * 48271) % 2147483647;
    return s % n;
  };
  const tertunda: { paths: string[]; selesai: (r: OpReport) => void }[] = [];
  tb.timpa.delete_items = (a) => {
    const t = tunda<OpReport>();
    tertunda.push({ paths: a.paths as string[], selesai: t.selesai });
    return t.janji;
  };

  // Model.
  let layar: Layar = "peta";
  // Pilihan Peta Disk bertahan saat pindah layar; pilihan File Besar milik layarnya dan hilang bersamanya.
  const dipilih: Record<Layar, number | null> = { peta: null, besar: null };
  let konfirmasi: { path: string; usang: boolean } | null = null;
  let enterTahan = false;
  let dibukaPada = 0;
  const harapan: { paths: string[] }[] = [];
  const hitung = { konfirmasi: 0, batal: 0, usang: 0, tolak: 0 };

  render(<App />);
  await jeda(40);

  const baris = (nama: string) => within(screen.getByRole("grid")).getAllByRole("row").find((r) => r.textContent?.includes(nama));
  const tombol = () => within(screen.getByRole("alertdialog")).getByRole("button", { name: "Hapus ke Recycle Bin" });
  const jejak: string[] = [];

  for (let i = 0; i < langkah; i++) {
    const apa = acak(14);
    jejak.push(`${i}:${apa}:${layar}`);
    const dialog = adaDialog();
    if (apa <= 1 && !dialog) {
      const n = acak(PILIHAN[layar].length);
      const el = baris(PILIHAN[layar][n].nama);
      if (el) {
        await klik(el);
        dipilih[layar] = n;
      }
    } else if (apa === 2 && !dialog) {
      layar = layar === "peta" ? "besar" : "peta";
      dipilih.besar = null;
      await act(async () => useApp.getState().setScreen(layar));
      await jeda(40);
    } else if (apa === 3) {
      // Pindaian diulang: isi layar dibaca lagi.
      await act(async () => usePindai.setState((p) => ({ revisi: p.revisi + 1 })));
      await jeda(40);
      if (konfirmasi) {
        konfirmasi.usang = true;
        hitung.usang++;
      }
    } else if (apa === 4 || apa === 5) {
      await act(async () => void fireEvent.keyDown(dialog ?? document.body, { key: "Delete" }));
      await jeda();
      if (!dialog) {
        const n = dipilih[layar];
        const p = n === null ? null : PILIHAN[layar][n];
        const muncul = screen.queryByRole("alertdialog");
        if (muncul) {
          // Dialog hanya untuk yang dipilih pengguna, dan menyebut persis itu.
          expect(p, `dialog tanpa pilihan (${jejak.join(" ")})`).not.toBeNull();
          expect(p!.aman).toBe(true);
          expect(within(muncul).getAllByRole("listitem")).toHaveLength(1);
          expect(muncul.textContent).toContain(p!.nama);
          konfirmasi = { path: p!.path, usang: false };
          dibukaPada = jam;
        }
      }
    } else if (apa === 6 && konfirmasi) {
      // Klik yang sah: sesudah jeda, satu klik.
      jam += 1000;
      const el = tombol();
      await klik(el, { detail: 1 });
      await jeda(40);
      if (!konfirmasi.usang) {
        harapan.push({ paths: [konfirmasi.path] });
        hitung.konfirmasi++;
        konfirmasi = null;
      } else hitung.tolak++;
    } else if (apa === 7 && konfirmasi) {
      // Klik yang bukan persetujuan: klik ganda, atau tepat sesudah dialog muncul (jam belum maju sejak dibuka).
      // Sesudah jam dimajukan oleh klik yang ditolak karena usang, hanya klik ganda yang masih "terlalu cepat".
      const ganda = acak(2) === 0 || jam !== dibukaPada;
      await klik(tombol(), { detail: ganda ? 2 : 1 });
      hitung.tolak++;
    } else if (apa === 8) {
      await act(async () => void fireEvent.keyDown(document.activeElement ?? document.body, { key: "Enter", repeat: enterTahan }));
      enterTahan = true;
      // Enter pada tombol Hapus yang difokus: sah hanya bila bukan tombol yang ditahan sejak sebelum dialog. Fokus awal
      // ada di Batal, jadi test ini tidak pernah memindahkan fokus ke tombol Hapus.
    } else if (apa === 9) {
      await act(async () => void fireEvent.keyUp(window, { key: "Enter" }));
      enterTahan = false;
    } else if (apa === 10 && konfirmasi) {
      if (acak(2) === 0) await act(async () => void fireEvent.keyDown(screen.getByRole("alertdialog"), { key: "Escape" }));
      else await klik(within(screen.getByRole("alertdialog")).getByRole("button", { name: /Batal/ }));
      konfirmasi = null;
      hitung.batal++;
    } else if (apa === 11 && tertunda.length > 0) {
      const t = tertunda.shift()!;
      await act(async () => t.selesai(lapor(t.paths)));
      await jeda(60);
    } else if (apa === 12 && !dialog) {
      // Toast lama ditekan atau angka berubah: tidak boleh menghasilkan penghapusan.
      const t = useApp.getState().toasts.at(-1);
      if (t?.action) {
        await act(async () => t.action!.onClick());
        await jeda(40);
      }
    } else if (apa === 13 && dialog && !konfirmasi && tertunda.length === 0) {
      await act(async () => void fireEvent.keyDown(dialog, { key: "Escape" }));
    }
    expect(tb.dipanggil("delete_items"), jejak.join(" ")).toEqual(harapan);
    expect(konfirmasi !== null, jejak.join(" ")).toBe(screen.queryByRole("alertdialog") !== null);
  }
  expect(perubahan().every(([c]) => c === "delete_items" || c === "undo")).toBe(true);
  return hitung;
}

describe("uji acak hapus", () => {
  it.each([20261226, 7, 424242])(
    "r28_r29_ru6_perintah_hanya_menerima_daftar_beku_yang_dikonfirmasi_sekali_benih_%i",
    async (benih) => {
      const h = await jalankan(benih, 260);
      // Uji ini harus benar-benar sampai ke semua cabang.
      expect(h.konfirmasi).toBeGreaterThan(0);
      expect(h.batal).toBeGreaterThan(0);
      expect(h.tolak).toBeGreaterThan(0);
    },
    60_000,
  );
});
