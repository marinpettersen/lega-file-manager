/**
 * Uji acak yang lebih luas, dengan model sendiri: Rapikan (banyak item, daftar berubah dan berganti urutan, penolakan lalu
 * karantina, urungkan menurut op_id), Duplikat, dan pengosongan yang isinya berubah. Tiap kali dialog seharusnya muncul,
 * kemunculannya diperiksa.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "../App";
import { cariSekarang, setKataKunci, useRapikan } from "../lib/rapikan";
import { useDup } from "../lib/dupes";
import { useApp } from "../lib/store";
import { DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";
import * as dup from "../test/dup";
import * as dasar from "../test/hapus";
import * as rap from "../test/rapikan";
import type { DriveDto, Hit, OpReport } from "../lib/types";

// Jam dipegang test: "terlalu cepat" dan "sesudah jeda" tidak boleh bergantung pada beban mesin.
let jam = 0;
beforeEach(() => {
  jam = 1_797_000_000_000;
  vi.spyOn(Date, "now").mockImplementation(() => jam);
  fireEvent.keyUp(window, { key: "Enter" });
});
afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const pengacak = (benih: number) => {
  let s = benih;
  return (n: number) => {
    s = (s * 48271) % 2147483647;
    return s % n;
  };
};
const klik = async (el: Element, detail = 0) => {
  await act(async () => void fireEvent.click(el, { detail }));
};
const tekan = async (key: string, el: Element = document.body) => {
  await act(async () => void fireEvent.keyDown(el, { key }));
};
/** Enter baru (bukan pengulangan) pada panel dialog, sesudah jeda: di dialog berbahaya tidak mengirim apa pun (R-U6). */
const enterDiPanel = async (panel: HTMLElement) => {
  fireEvent.keyUp(window, { key: "Enter" });
  jam += 1000;
  await act(async () => panel.focus());
  await tekan("Enter", panel);
};
const pathTampil = (d: HTMLElement) => [...d.querySelectorAll("li [title]")].map((e) => e.getAttribute("title")!);
const MB = 1024 ** 2;
const urut = (x: readonly string[]) => [...x].sort();

/**
 * Jawaban hapus acak: semua berhasil, atau sebagian ditolak Recycle Bin. `bytes` = op_id MB, jadi toast hapus
 * menyebut operasinya sendiri.
 */
function penjawab(acak: (n: number) => number) {
  let op = 0;
  const ditolak: string[][] = [];
  const jawab = (paths: string[]): OpReport => {
    const op_id = ++op;
    const n = acak(2) === 0 ? 0 : 1 + acak(paths.length);
    ditolak.push(paths.slice(0, n));
    return rap.laporan(paths.slice(n), { op_id, bytes: (paths.length - n) * MB === 0 ? 0 : op_id * MB, skipped: paths.slice(0, n).map((path) => ({ path, kode: "terlalu_besar" as const, pesan: "Terlalu besar" })) });
  };
  return { jawab, ditolak, karantina: (paths: string[]) => rap.laporan(paths, { op_id: ++op, bytes: MB }) };
}

describe("uji acak Rapikan", () => {
  const KOLAM = ["alfa", "beta", "gama", "delta", "epsilon", "zeta"].map((n, i) => rap.hit(`C:\\Contoh\\${n} kata.txt`, { size: (i + 1) * MB }));

  async function jalankan(benih: number, langkah: number) {
    const acak = pengacak(benih);
    rap.pasang();
    let daftar: Hit[] = [...KOLAM];
    rap.tb.nama = () => daftar;
    const p = penjawab(acak);
    const jawabKarantina: string[][] = [];
    rap.tb.timpa.delete_items = (a) => p.jawab(a.paths as string[]);
    rap.tb.timpa.quarantine_items = (a) => {
      jawabKarantina.push(a.paths as string[]);
      return p.karantina(a.paths as string[]);
    };
    rap.tb.timpa.undo = (a) => rap.laporan(["C:\\Contoh\\x"], { op_id: Number(a.op_id) });

    render(<App />);
    await rap.jeda(0);
    await act(async () => setKataKunci("kata"));
    await act(async () => cariSekarang());
    await rap.jeda(20);

    // Model: pilihan pengguna menurut path (semua hit nama tercentang otomatis).
    const bukan = new Set<string>();
    const terpilih = () => daftar.map((h) => h.path).filter((x) => !bukan.has(x));
    let konfirmasi: { paths: string[]; usang: boolean } | null = null;
    const harapanHapus: string[][] = [];
    const harapanKarantina: string[][] = [];
    const harapanUrung: number[] = [];
    let sisaDitolak: string[] = [];
    // Toast ber-Urungkan muncul berurutan: antrean op_id yang belum diumumkan, lalu peta toast ke op_id.
    const antre: number[] = [];
    const opToast = new Map<string, number>();
    const catatToast = () => {
      for (const t of useApp.getState().toasts) if (t.action && !opToast.has(t.id) && antre.length > 0) opToast.set(t.id, antre.shift()!);
    };
    const hitung = { dialog: 0, kirim: 0, usang: 0, karantina: 0, urung: 0, enter: 0 };
    const jejak: string[] = [];

    for (let i = 0; i < langkah; i++) {
      const tanya = screen.queryByRole("alertdialog");
      const hasil = screen.queryByRole("dialog");
      // Tindakan dipilih menurut keadaan, supaya tiap cabang sering dilalui.
      const menu = tanya ? [2, 2, 3, 3, 4, 6, 8] : hasil ? [5, 5, 5, 2, 6] : [0, 1, 1, 1, 2, 6, 7];
      const apa = menu[acak(menu.length)];
      jejak.push(`${i}:${apa}`);
      if (apa === 0 && !tanya && !hasil && daftar.length > 0) {
        const path = daftar[acak(daftar.length)].path;
        await klik(screen.getByRole("checkbox", { name: `Relevan: ${path}` }));
        if (bukan.has(path)) bukan.delete(path);
        else bukan.add(path);
      } else if (apa === 1 && !tanya && !hasil) {
        const s = useRapikan.getState();
        const harus = terpilih().length > 0 && s.fasa === "siap" && !s.usang;
        await tekan("Delete");
        await rap.jeda(0);
        const muncul = screen.queryByRole("alertdialog");
        expect(muncul !== null, jejak.join(" ")).toBe(harus);
        if (muncul) {
          hitung.dialog++;
          expect(muncul.textContent).toContain(`Hapus ${terpilih().length} item ke Recycle Bin?`);
          konfirmasi = { paths: terpilih(), usang: false };
        }
      } else if (apa === 2) {
        // Hasil berubah: satu item hilang atau kembali, dan urutannya diputar.
        const k = KOLAM[acak(KOLAM.length)];
        daftar = daftar.some((h) => h.path === k.path) ? daftar.filter((h) => h.path !== k.path) : [...daftar, k];
        const geser = acak(Math.max(daftar.length, 1));
        daftar = [...daftar.slice(geser), ...daftar.slice(0, geser)];
        await act(async () => cariSekarang());
        await rap.jeda(20);
        if (konfirmasi && JSON.stringify(urut(terpilih())) !== JSON.stringify(urut(konfirmasi.paths))) {
          konfirmasi.usang = true;
          hitung.usang++;
        }
      } else if (apa === 3 && konfirmasi && tanya) {
        jam += 1000;
        const tombol = within(tanya).getByRole<HTMLButtonElement>("button", { name: "Hapus ke Recycle Bin" });
        // Yang isinya berubah wajib mati. Yang hanya berganti urutan boleh mati; bila hidup, kirimnya harus persis.
        if (konfirmasi.usang) expect(tombol.disabled, jejak.join(" ")).toBe(true);
        if (!tombol.disabled) {
          const sebelum = p.ditolak.length;
          const tampil = pathTampil(tanya);
          await klik(tombol, 1);
          await rap.jeda(40);
          // Yang ditampilkan dialog adalah yang dikirim.
          const terkirim = rap.tb.dipanggil("delete_items").at(-1)!.paths as string[];
          // Dialog menampilkan paling banyak lima; semuanya harus termasuk yang dikirim, dan jumlahnya cocok.
          expect(tampil.length, jejak.join(" ")).toBe(Math.min(terkirim.length, 5));
          for (const x of tampil) expect(terkirim, jejak.join(" ")).toContain(x);
          harapanHapus.push(urut(konfirmasi.paths));
          hitung.kirim++;
          expect(p.ditolak.length).toBe(sebelum + 1);
          sisaDitolak = p.ditolak[sebelum];
          if (sisaDitolak.length < konfirmasi.paths.length) antre.push(rap.tb.dipanggil("delete_items").length + jawabKarantina.length);
          konfirmasi = null;
        }
      } else if (apa === 4 && konfirmasi && tanya) {
        await tekan("Escape", tanya);
        konfirmasi = null;
      } else if (apa === 5 && hasil) {
        const karantina = within(hasil).queryByRole("button", { name: /ke karantina$/ });
        jam += 1000;
        if (karantina && acak(3) > 0) {
          catatToast();
          await klik(karantina, 1);
          await rap.jeda(40);
          harapanKarantina.push(urut(sisaDitolak));
          antre.push(rap.tb.dipanggil("delete_items").length + jawabKarantina.length);
          hitung.karantina++;
        } else await tekan("Escape", hasil);
      } else if (apa === 6) {
        const bisa = useApp.getState().toasts.filter((t) => t.action);
        if (bisa.length > 0) {
          const t = bisa[acak(bisa.length)];
          await act(async () => {
            t.action!.onClick();
            useApp.getState().dismissToast(t.id);
          });
          await rap.jeda(40);
          harapanUrung.push(opToast.get(t.id)!);
          hitung.urung++;
          // Urungkan tidak membuang dialog yang sedang menunggu jawaban.
          if (konfirmasi) expect(screen.queryByRole("alertdialog"), jejak.join(" ")).not.toBeNull();
        }
      } else if (apa === 8 && tanya) {
        await enterDiPanel(tanya);
        await rap.jeda(20);
        hitung.enter++;
      } else if (apa === 7) {
        await act(async () => void fireEvent.keyDown(document.activeElement ?? document.body, { key: "Enter", repeat: true }));
      }
      catatToast();
      expect(rap.tb.dipanggil("delete_items").map((a) => urut(a.paths as string[])), jejak.join(" ")).toEqual(harapanHapus);
      expect(jawabKarantina.map(urut), jejak.join(" ")).toEqual(harapanKarantina);
      expect(rap.tb.dipanggil("undo").map((a) => a.op_id), jejak.join(" ")).toEqual(harapanUrung);
      expect(konfirmasi !== null, jejak.join(" ")).toBe(screen.queryByRole("alertdialog") !== null);
    }
    return hitung;
  }

  it.each([11, 20261229])(
    "r22_r28_r32_r34_banyak_item_daftar_berubah_penolakan_karantina_dan_urungkan_benih_%i",
    async (benih) => {
      const h = await jalankan(benih, 160);
      for (const [nama, n] of Object.entries(h)) expect(n, nama).toBeGreaterThan(0);
    },
    60_000,
  );
});

describe("uji acak Duplikat", () => {
  const GRUP = ["alfa", "beta", "gama"].map((n, i) => dup.grup(n, 3, (3 - i) * 10 * MB));

  async function jalankan(benih: number, langkah: number) {
    const acak = pengacak(benih);
    dup.pasang();
    const p = penjawab(acak);
    const dikirim: { group: string; keep: string }[][] = [];
    dup.tb.timpa.delete_duplicates = (a) => {
      const s = a.selections as { group: string; keep: string }[];
      dikirim.push([...s].sort((x, y) => x.group.localeCompare(y.group)));
      return p.jawab(s.map((x) => x.keep + " (salinan)"));
    };
    render(<App />);
    await dup.jeda(0);
    await klik(screen.getByRole("button", { name: "Cari duplikat" }));
    await dup.jeda(0);
    const id = dup.tb.nomor;
    dup.tb.server = GRUP;
    dup.tb.berjalan = true;
    await dup.kirimGrup(id, ...GRUP);
    dup.tb.berjalan = false;
    await dup.selesai(id);

    const tandai = new Set<string>();
    const simpan = new Map(GRUP.map((g) => [g.id, g.files[0].path]));
    const pilihan = () => [...tandai].sort().map((group) => ({ group, keep: simpan.get(group)! }));
    let konfirmasi: { isi: string; usang: boolean } | null = null;
    const harapan: { group: string; keep: string }[][] = [];
    const hitung = { dialog: 0, kirim: 0, usang: 0, enter: 0 };
    const baris = (nama: string) => within(screen.getByRole("grid", { name: "Grup duplikat" })).getAllByRole("row").find((r) => r.querySelector("[data-nama]")?.textContent === `${nama}.txt`)!;
    const jejak: string[] = [];

    for (let i = 0; i < langkah; i++) {
      const tanya = screen.queryByRole("alertdialog");
      const hasil = screen.queryByRole("dialog");
      const menu = tanya ? [3, 4, 4, 5, 6] : hasil ? [5] : [0, 0, 1, 2, 2];
      const apa = menu[acak(menu.length)];
      jejak.push(`${i}:${apa}`);
      const bebas = !tanya && !hasil;
      const g = GRUP[acak(GRUP.length)];
      if (apa === 0 && bebas) {
        await klik(baris(g.id));
        await klik(screen.getByRole("checkbox", { name: `Tandai grup ${g.id}.txt` }));
        if (tandai.has(g.id)) tandai.delete(g.id);
        else tandai.add(g.id);
      } else if (apa === 1 && bebas) {
        const f = g.files[acak(g.files.length)].path;
        await klik(baris(g.id));
        await klik(screen.getByRole("radio", { name: (n) => n.includes(f) }));
        simpan.set(g.id, f);
        tandai.add(g.id); // Memilih salinan sekaligus menandai grupnya.
      } else if (apa === 2 && bebas) {
        await tekan("Delete");
        await dup.jeda(0);
        const muncul = screen.queryByRole("alertdialog");
        expect(muncul !== null, jejak.join(" ")).toBe(tandai.size > 0);
        if (muncul) {
          hitung.dialog++;
          expect(muncul.textContent).toContain(`Hapus ${tandai.size * 2} file ke Recycle Bin?`);
          konfirmasi = { isi: JSON.stringify(pilihan()), usang: false };
        }
      } else if (apa === 3 && konfirmasi) {
        // Salinan yang disimpan diganti di belakang dialog.
        const f = g.files[acak(g.files.length)].path;
        await act(async () => useDup.setState((s) => ({ simpan: new Map(s.simpan).set(g.id, f) })));
        simpan.set(g.id, f);
        if (JSON.stringify(pilihan()) !== konfirmasi.isi && !konfirmasi.usang) {
          konfirmasi.usang = true;
          hitung.usang++;
        }
      } else if (apa === 4 && konfirmasi && tanya) {
        jam += 1000;
        const tombol = within(tanya).getByRole<HTMLButtonElement>("button", { name: "Hapus ke Recycle Bin" });
        expect(tombol.disabled, jejak.join(" ")).toBe(konfirmasi.usang);
        if (!konfirmasi.usang) {
          await klik(tombol, 1);
          await dup.jeda(20);
          harapan.push(pilihan());
          hitung.kirim++;
          konfirmasi = null;
        }
      } else if (apa === 6 && tanya) {
        await enterDiPanel(tanya);
        await dup.jeda(20);
        hitung.enter++;
      } else if (apa === 5 && (tanya || hasil)) {
        await tekan("Escape", (tanya ?? hasil)!);
        konfirmasi = null;
      }
      expect(dikirim, jejak.join(" ")).toEqual(harapan);
      expect(konfirmasi !== null, jejak.join(" ")).toBe(screen.queryByRole("alertdialog") !== null);
    }
    return hitung;
  }

  it.each([5, 98765])(
    "r17_r28_ac9_pilihan_banyak_grup_yang_berubah_hanya_terkirim_seperti_yang_disetujui_benih_%i",
    async (benih) => {
      const h = await jalankan(benih, 120);
      for (const [nama, n] of Object.entries(h)) expect(n, nama).toBeGreaterThan(0);
    },
    60_000,
  );
});

describe("uji acak pengosongan dan urungkan", () => {
  it.each([3, 20261229])(
    "r31_r31a_r34_isi_yang_berubah_tidak_pernah_terkirim_dan_urungkan_memakai_op_id_barisnya_benih_%i",
    async (benih) => {
      const acak = pengacak(benih);
      dasar.pasang();
      // Dua drive ber-Recycle Bin: yang dikosongkan harus persis yang disebut dialog.
      const drives: DriveDto[] = [DRIVE_SIAP, { ...DRIVE_SIAP, root: "E:\\", label: "Data", volume: "vol-E", recycle: { ...DRIVE_SIAP.recycle!, size: 7 * MB, items: 5 } }];
      const semua = () => [...drives, DRIVE_TANPA_RECYCLE];
      let versi = 0;
      dasar.tb.timpa.list_drives = dasar.tb.timpa.refresh_drives = semua;
      const riwayat = [1, 2, 3].map((id) => dasar.entri(id, { jenis: "karantina", bisa_dikosongkan: true }));
      dasar.tb.riwayat = riwayat;
      const sidik = (id: unknown) => `${id}-${versi}`;
      // Satu folder dikarantina; isinya bertambah dari luar tiap `versi` naik.
      dasar.tb.timpa.operation_contents = (a) => ({ jumlah: 1, berkas: 2 + versi, bytes: (1 + versi) * MB, sampel: [], sidik: sidik(a.op_id), tak_terbaca: [], ditambah: versi, hilang: 0, ubah_di: null, ukuran_beda: false });
      dasar.tb.timpa.empty_quarantine = (a) => {
        if (a.sidik !== sidik(a.op_id)) throw { kode: "isi_berubah", pesan: "Isi karantina sudah berubah." };
        return { freed: 1, bytes: 1, peringatan: null };
      };
      useApp.setState({ screen: "riwayat" });
      render(<App />);
      await dasar.jeda(40);

      const harapan = { bin: [] as unknown[], karantina: [] as unknown[], urung: [] as number[] };
      const hitung = { bin: 0, binE: 0, karantina: 0, urung: 0, usang: 0, berubah: 0 };
      for (let i = 0; i < 40; i++) {
        const apa = acak(3);
        const ubah = acak(2) === 0;
        const id = 1 + acak(3);
        const tombolBaris = (kata: string) => screen.getAllByRole("button", { name: new RegExp(`^${kata} `) }).filter((b) => b.getAttribute("aria-label")!.includes("Karantina"))[id - 1];
        if (apa === 0) {
          const k = acak(2);
          const drive = drives[k];
          const huruf = drive.root.slice(0, 2);
          await klik(within(screen.getByRole("main")).getByRole("button", { name: `Kosongkan Recycle Bin drive ${huruf}` }));
          await dasar.jeda(10);
          const d = screen.getByRole("alertdialog");
          const sebut = { drive: drive.root, volume: drive.volume, bytes: drive.recycle!.size, items: drive.recycle!.items };
          if (ubah) {
            const r = drive.recycle!;
            const baru: DriveDto[] = [{ ...drive, volume: `${drive.volume}+` }, { ...drive, recycle: { ...r, size: r.size + 1 } }, { ...drive, recycle: { ...r, items: r.items + 1 } }];
            drives[k] = baru[acak(3)];
            // Kadang peristiwanya datang dulu, kadang baru terlihat saat dibaca ulang.
            if (acak(2) === 0) await act(async () => useApp.getState().applyDrives(semua()));
          }
          await enterDiPanel(d);
          jam += 1000;
          const tombol = within(d).getByRole<HTMLButtonElement>("button", { name: "Kosongkan Recycle Bin" });
          if (!tombol.disabled) await klik(tombol, 1);
          await dasar.jeda(40);
          if (ubah) {
            expect(screen.getByRole("alertdialog")).toBeInTheDocument();
            await tekan("Escape", screen.getByRole("alertdialog"));
            hitung.usang++;
          } else {
            harapan.bin.push(sebut);
            hitung.bin++;
            if (k === 1) hitung.binE++;
          }
        } else if (apa === 1) {
          await klik(tombolBaris("Kosongkan"));
          await dasar.jeda(20);
          const d = screen.getByRole("alertdialog");
          expect(d.textContent).toContain(`${2 + versi} file di dalamnya`);
          if (versi > 0) {
            expect(d.textContent).toContain(`Isi karantina berubah sejak dipindahkan: ${versi} file ditambahkan atau diganti`);
            hitung.berubah++;
          }
          await enterDiPanel(d);
          const disebut = sidik(id);
          if (ubah) versi++;
          jam += 1000;
          await klik(within(d).getByRole("button", { name: "Kosongkan karantina" }), 1);
          await dasar.jeda(40);
          harapan.karantina.push({ op_id: id, sidik: disebut });
          if (ubah) {
            expect(screen.getByRole("alertdialog")).toHaveTextContent("sudah berubah");
            await tekan("Escape", screen.getByRole("alertdialog"));
            hitung.usang++;
          } else hitung.karantina++;
        } else {
          await klik(tombolBaris("Urungkan"));
          await dasar.jeda(20);
          await klik(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Urungkan" }));
          await dasar.jeda(40);
          harapan.urung.push(id);
          hitung.urung++;
        }
        const terbuka = screen.queryByRole("alertdialog") ?? screen.queryByRole("dialog");
        if (terbuka) await tekan("Escape", terbuka);
        expect(dasar.tb.dipanggil("empty_recycle_bin")).toEqual(harapan.bin);
        expect(dasar.tb.dipanggil("empty_quarantine")).toEqual(harapan.karantina);
        expect(dasar.tb.dipanggil("undo").map((a) => a.op_id)).toEqual(harapan.urung);
      }
      for (const [nama, n] of Object.entries(hitung)) expect(n, nama).toBeGreaterThan(0);
    },
    60_000,
  );
});
