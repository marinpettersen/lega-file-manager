import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import App from "../App";
import { Shell } from "../components/Shell";
import appCss from "../styles/app.css?raw";
import { PetaDisk, resetPeta, sasaranPilihan } from "../screens/PetaDisk";
import { resetPindai, usePindai } from "../lib/scan";
import { formatLalu } from "../lib/format";
import { useApp } from "../lib/store";
import { auditKontras, rasio, tokenHex } from "../test/contrast";
import { susunTampilan, type Permintaan } from "../dev/tampilan";
import { bigFilesSample, FOLDER } from "../dev/data";
import type { BigFile, Child, ChildrenView, DriveDto, OpReport, ScanInfo } from "../lib/types";
import { DRIVE_MATI, DRIVE_MEMERIKSA, DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";

const GB = 1024 ** 3;
const anak = (o: Partial<Child> & { id: number | null; name: string }): Child => ({
  is_dir: true, size: GB, files: 10, mtime: 1_797_000_000, category: "doc", share: 0.1, other_count: 0, link: false, unreadable: false, protected: false, tidak_lengkap: false, alasan: null, indeks: null, ...o,
});

const AKAR: Child[] = [
  anak({ id: 2, name: "Proyek Aurora", size: 60 * GB, share: 0.6, category: "app", files: 412_380 }),
  anak({ id: 3, name: "Foto 📷 Zéta", size: 25 * GB, share: 0.25, category: "media" }),
  anak({ id: 4, name: "Sistem Contoh", size: 14 * GB, share: 0.14, protected: true, category: "lainnya" }),
  anak({ id: 5, name: "Terkunci Contoh", size: 0, files: 0, share: 0, unreadable: true, alasan: "Akses ditolak" }),
  anak({ id: 6, name: "Pintasan Contoh", size: 0, files: 0, share: 0, link: true }),
  // Di bawah 0,5%: di treemap digabung jadi "Lainnya" (bersama dua item 0 B), di tabel tetap satu per satu.
  ...Array.from({ length: 7 }, (_, i) => anak({ id: 40 + i, name: `kecil-${i + 1}.log`, is_dir: false, size: (100 - i) * 1024 ** 2, files: 1, category: "lainnya" })),
];
const ISI: Record<number, Child[]> = {
  1: AKAR,
  2: [anak({ id: 20, name: "Sketsa", size: 40 * GB, share: 0.66 }), anak({ id: 21, name: "catatan.txt", is_dir: false, size: 20 * GB, share: 0.34, files: 1 })],
  3: [],
  20: [anak({ id: 200, name: "satu.bin", is_dir: false, size: 40 * GB, share: 1, files: 1 })],
};
const NAMA: Record<number, string> = { 1: "C:\\", 2: "Proyek Aurora", 3: "Foto 📷 Zéta", 7: "Gudang", 20: "Sketsa" };
const INDUK: Record<number, number> = { 2: 1, 3: 1, 7: 1, 20: 2 };

function tampilan(root: string, node: number | null | undefined, items?: Child[], q: Partial<Permintaan> = {}, versi = 1): ChildrenView {
  const id = node ?? 1;
  const crumbs: [number, string][] = [];
  for (let n: number | undefined = id; n !== undefined; n = INDUK[n]) crumbs.unshift([n, n === 1 ? root : NAMA[n]]);
  const isi = items ?? ISI[id] ?? [];
  return { root, versi, crumbs, node: id, unreadable: id === 1 ? 3 : 0, node_unreadable: false, sebab_tak_terbaca: id === 1 ? "Akses ditolak" : null, ...susunTampilan(isi, { sort: "size", desc: true, ...q }) };
}
const jawab = (a: Record<string, unknown>, items?: Child[], versi = 1) => tampilan(String(a.root), a.node as number | null, items, a as unknown as Permintaan, versi);

const pindaian = (root: string, o: Partial<ScanInfo> = {}): ScanInfo => ({
  root, versi: 1, files: 412_380, bytes: 100 * GB, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 3, waktu: Math.floor(Date.now() / 1000) - 125, ...o,
});

const BESAR: BigFile[] = [
  { root: "C:\\", id: 1, path: "C:\\Contoh\\Video Mentah\\rekaman.mp4", size: 4 * GB, kind: "video", mtime: 1_797_000_000, protected: false },
  { root: "C:\\", id: 2, path: "C:\\Contoh\\Sistem\\halaman.sys", size: 2 * GB, kind: "lainnya", mtime: null, protected: true },
];

type Panggilan = [string, Record<string, unknown>];
let panggilan: Panggilan[] = [];
let scans: ScanInfo[] = [];
let timpa: Record<string, (a: Record<string, unknown>) => unknown> = {};
let drives: DriveDto[] = [];

const dipanggil = (cmd: string) => panggilan.filter(([c]) => c === cmd).map(([, a]) => a);
function tunda<T>() {
  let selesai!: (v: T) => void;
  let gagal!: (e: unknown) => void;
  const janji = new Promise<T>((a, b) => ((selesai = a), (gagal = b)));
  return { janji, selesai, gagal };
}

function pasangMock() {
  mockIPC(
    (cmd, args?: InvokeArgs) => {
      const a = (args ?? {}) as Record<string, unknown>;
      panggilan.push([cmd, a]);
      if (timpa[cmd]) return timpa[cmd](a);
      switch (cmd) {
        case "list_drives": return drives;
        case "app_status": return { versi: "t", riwayat_tersedia: true, riwayat_pesan: null };
        case "history": return { total: 0, items: [] };
        case "list_scans": return scans;
        case "view_children": return jawab(a);
        case "top_files": return { total: BESAR.length, items: BESAR };
        case "start_scan": return { id: 7 };
        case "cancel_scan": return true;
        case "reveal_path": return null;
        case "unreadable_list": return { total: 3, items: [{ path: "C:\\Contoh\\Rahasia", reason: "Akses ditolak" }, { path: "C:\\Contoh\\Basis Data", reason: "Sedang dipakai" }] };
        default: throw { kode: "gagal", pesan: cmd };
      }
    },
    { shouldMockEvents: true },
  );
}

beforeEach(() => {
  panggilan = [];
  timpa = {};
  scans = [pindaian("C:\\")];
  drives = [DRIVE_SIAP, DRIVE_TANPA_RECYCLE, DRIVE_MEMERIKSA, DRIVE_MATI];
  resetPindai();
  resetPeta();
  useApp.setState({ drives: null, drivesError: null, selectedDrive: null, screen: "peta", status: null, statusError: null, historyCount: null, toasts: [], scanRequest: null });
  pasangMock();
});
// Lepas komponen (dan pendengar event) sebelum mock dicabut.
afterEach(() => {
  cleanup();
  clearMocks();
});

// Pencari dipakai berulang di dalam `waitFor`. `getByRole` memindai seluruh dokumen dan menghitung gaya tiap elemen, dan di
// bawah beban seluruh suite itu melewati batas 5 detik. Di sini dicari lewat role dan aria-label yang sama, tetap harus tepat satu.
const satu = (el: HTMLElement[], apa: string) => {
  if (el.length !== 1) throw new Error(`${apa}: ada ${el.length}`);
  return el[0];
};
const cari = (pilih: string, dari: ParentNode = document) => [...dari.querySelectorAll<HTMLElement>(pilih)];
const petaEl = () => satu(cari('[role="group"][aria-label="Peta folder"]'), "peta");
const petak = (nama: RegExp) => satu(cari("button", petaEl()).filter((e) => nama.test(e.getAttribute("aria-label") ?? "")), String(nama));
const tabel = () => satu(cari('[role="grid"]'), "tabel");
const baris = (nama: string) => cari('[role="row"]', tabel()).find((r) => r.textContent?.includes(nama))!;
const remah = () => satu(cari('nav[aria-label="Lokasi folder"]'), "remah");
const bawah = () => screen.getByRole("contentinfo");
const tekan = (key: string, target: Element = document.body) => fireEvent.keyDown(target, { key });
async function buka() {
  const r = render(<App />);
  await screen.findByRole("group", { name: "Peta folder" });
  return r;
}
const kirim = (event: string, payload: unknown) => act(async () => void (await emit(event, payload)));

describe("Peta Disk", () => {
  it("r8_ac4_klik_petak_folder_masuk_lalu_backspace_dan_breadcrumb_naik", async () => {
    await buka();
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());
    expect(remah()).toHaveTextContent("Proyek Aurora");
    fireEvent.click(petak(/^Sketsa,/));
    await waitFor(() => expect(petak(/^satu\.bin,/)).toBeInTheDocument());

    tekan("Backspace");
    await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());

    fireEvent.click(within(remah()).getByRole("button", { name: "C:\\" }));
    await waitFor(() => expect(petak(/^Proyek Aurora,/)).toBeInTheDocument());
    // Naik menandai folder asal, bukan petak pertama.
    fireEvent.click(petak(/^Foto 📷 Zéta,/));
    await screen.findByText("Folder ini kosong.");
    tekan("Backspace");
    await waitFor(() => expect(petak(/^Foto 📷 Zéta,/)).toHaveAttribute("aria-pressed", "true"));
    const sebelum = dipanggil("view_children").length;
    tekan("Backspace"); // sudah di akar pindaian
    expect(dipanggil("view_children").length).toBe(sebelum);
  });

  it("r8_tombol_kembali_naik_satu_tingkat_dan_nonaktif_di_akar", async () => {
    await buka();
    const kembali = () => screen.getByRole("button", { name: "Kembali satu tingkat" });
    expect(kembali()).toBeDisabled();
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());
    fireEvent.click(petak(/^Sketsa,/));
    await waitFor(() => expect(petak(/^satu\.bin,/)).toBeInTheDocument());
    expect(kembali()).toBeEnabled();
    expect(kembali()).toHaveAttribute("title", "Kembali ke Proyek Aurora (Backspace)");

    fireEvent.click(kembali());
    // Satu tingkat, bukan langsung ke akar; folder asal terpilih dan difokus.
    await waitFor(() => expect(petak(/^Sketsa,/)).toHaveAttribute("aria-pressed", "true"));
    await waitFor(() => expect(document.activeElement).toBe(petak(/^Sketsa,/)));
    fireEvent.click(kembali());
    await waitFor(() => expect(petak(/^Proyek Aurora,/)).toHaveAttribute("aria-pressed", "true"));
    expect(kembali()).toBeDisabled();
  });

  it("r8_petak_dan_baris_terpilih_bergaris_tepi_tebal", async () => {
    await buka();
    fireEvent.click(baris("Proyek Aurora"));
    expect(petak(/^Proyek Aurora,/)).toHaveClass("border-2", "border-text");
    expect(baris("Proyek Aurora")).toHaveClass("border-2", "border-text", "group-focus-visible:outline-dashed", "group-focus-visible:outline-text", "group-focus-visible:-outline-offset-6");
    expect(baris("Sistem Contoh")).not.toHaveClass("border-text", "group-focus-visible:outline-dashed");
  });

  it("r8_keyboard_panah_memilih_petak_enter_masuk_dan_fokus_ikut", async () => {
    await buka();
    const pertama = petak(/^Proyek Aurora,/);
    // Satu perhentian Tab: hanya petak terpilih yang bisa di-Tab.
    expect(within(petaEl()).getAllByRole("button").filter((b) => b.tabIndex === 0)).toEqual([pertama]);
    act(() => pertama.focus());
    fireEvent.keyDown(pertama, { key: "End" });
    expect(document.activeElement).toBe(petak(/^Lainnya/));
    expect(petak(/^Lainnya/)).toHaveAttribute("aria-pressed", "true");
    fireEvent.keyDown(document.activeElement!, { key: "Home" });
    expect(document.activeElement).toBe(pertama);
    fireEvent.click(pertama); // Enter pada tombol = klik
    await waitFor(() => expect(document.activeElement).toBe(petak(/^Sketsa,/)));
  });

  it("r7_r9_r12_petak_menyebut_kategori_dan_kunci", async () => {
    await buka();
    expect(petak(/^Proyek Aurora,/)).toHaveAccessibleName(expect.stringContaining("Aplikasi & cache"));
    expect(petak(/^Proyek Aurora,/).getAttribute("title")).toContain("Aplikasi & cache");
    expect(petak(/^Sistem Contoh,/).getAttribute("title")).toContain("File sistem, dilindungi");
    expect(within(petak(/^Sistem Contoh,/)).getByTitle("File sistem, dilindungi")).toBeInTheDocument();
    expect(within(baris("Sistem Contoh")).getByTitle("File sistem, dilindungi")).toBeInTheDocument();
    const legenda = screen.getByRole("list", { name: "Arti warna" });
    for (const k of ["Aplikasi & cache", "Dokumen", "Media", "Arsip & unduhan", "Kode & toolchain", "Lainnya"]) expect(legenda).toHaveTextContent(k);
    // Item berukuran 0 tidak punya petak, tetapi ada di tabel.
    expect(within(petaEl()).queryByRole("button", { name: /^Pintasan Contoh/ })).toBeNull();
    expect(baris("Pintasan Contoh")).toHaveTextContent("tautan");
  });

  it("r4_ac2_folder_tidak_terbaca_bukan_nol_dan_daftarnya_bisa_dibuka", async () => {
    await buka();
    const t = baris("Terkunci Contoh");
    expect(t).toHaveTextContent("Tidak tersedia");
    expect(t).toHaveTextContent("tidak bisa dibaca");
    expect(t.textContent).not.toContain("0 B");
    fireEvent.click(screen.getByRole("button", { name: /3 tidak bisa dibaca/ }));
    const d = await screen.findByRole("dialog", { name: "Tidak bisa dibaca" });
    await waitFor(() => expect(d).toHaveTextContent("Akses ditolak"));
    expect(d).toHaveTextContent("Sedang dipakai");
    expect(d).toHaveTextContent("Rahasia");
    expect(dipanggil("unreadable_list")).toEqual([{ root: "C:\\", node: 1, versi: 1 }]);
  });

  it("r10_kolom_tabel_mengurutkan_lewat_backend_default_ukuran_terbesar", async () => {
    await buka();
    expect(dipanggil("view_children")[0]).toEqual({ root: "C:\\", node: null, sort: "size", desc: true, limit: 200 });
    const kepala = (n: string) => within(tabel()).getByRole("button", { name: n });
    fireEvent.click(kepala("Nama"));
    await waitFor(() => expect(dipanggil("view_children").at(-1)).toMatchObject({ sort: "name", desc: false }));
    fireEvent.click(kepala("Nama"));
    await waitFor(() => expect(dipanggil("view_children").at(-1)).toMatchObject({ sort: "name", desc: true }));
    fireEvent.click(kepala("Diubah"));
    await waitFor(() => expect(dipanggil("view_children").at(-1)).toMatchObject({ sort: "mtime", desc: true }));
    expect(within(tabel()).getByRole("columnheader", { name: "Diubah" })).toHaveAttribute("aria-sort", "descending");
  });

  it("r8_jawaban_terlambat_tidak_menimpa_folder_yang_lebih_baru", async () => {
    await buka();
    const lambat = tunda<ChildrenView>();
    timpa.view_children = (a) => (a.node === 2 ? lambat.janji : jawab(a));
    fireEvent.click(petak(/^Proyek Aurora,/));
    // Baris lama tetap terlihat selagi memuat.
    expect(petak(/^Foto 📷 Zéta,/)).toBeInTheDocument();
    fireEvent.click(petak(/^Foto 📷 Zéta,/));
    await screen.findByText("Folder ini kosong.");
    await act(async () => lambat.selesai(tampilan("C:\\", 2)));
    expect(screen.getByText("Folder ini kosong.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Sketsa,/ })).toBeNull();
  });

  it("r8_jawaban_terlambat_drive_lama_tidak_menimpa_drive_yang_dipilih", async () => {
    scans = [pindaian("C:\\"), pindaian("E:\\")];
    const lambat = tunda<ChildrenView>();
    timpa.view_children = (a) => (a.root === "C:\\" ? lambat.janji : tampilan("E:\\", null, [anak({ id: 9, name: "Isi E" })]));
    render(<App />);
    await waitFor(() => expect(dipanggil("view_children").length).toBe(1));
    act(() => useApp.getState().selectDrive("E:\\"));
    await waitFor(() => expect(petak(/^Isi E,/)).toBeInTheDocument());
    await act(async () => lambat.selesai(tampilan("C:\\", null)));
    expect(petak(/^Isi E,/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Proyek Aurora,/ })).toBeNull();
  });

  it("ru5_folder_kosong_satu_file_dan_semua_nol", async () => {
    await buka();
    fireEvent.click(petak(/^Foto 📷 Zéta,/));
    expect(await screen.findByText("Folder ini kosong.")).toBeInTheDocument();
    expect(screen.queryByRole("grid")).toBeNull();
    timpa.view_children = () => ({ ...tampilan("C:\\", 1, [anak({ id: 30, name: "kosong-a", size: 0, share: 0 }), anak({ id: 31, name: "kosong-b", size: 0, share: 0 })]), unreadable: 0 });
    fireEvent.click(within(remah()).getByRole("button", { name: "C:\\" }));
    expect(await screen.findByText(/berukuran 0 B/)).toBeInTheDocument();
    expect(baris("kosong-a")).toBeInTheDocument();
  });

  it("r38_buka_di_explorer_memakai_path_lengkap_dan_tidak_ada_tombol_hapus_palsu", async () => {
    await buka();
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());
    fireEvent.click(baris("catatan.txt"));
    expect(bawah()).toHaveTextContent("catatan.txt dipilih");
    expect(bawah()).toHaveTextContent("20 GB");
    fireEvent.click(within(bawah()).getByRole("button", { name: /Buka di Explorer/ }));
    expect(dipanggil("reveal_path")).toEqual([{ path: "C:\\Proyek Aurora\\catatan.txt" }]);
    expect(screen.queryByRole("button", { name: /Recycle Bin$/ })).toBeNull();
  });

  it("r12_item_terlindungi_dijelaskan_di_bilah_bawah", async () => {
    await buka();
    fireEvent.click(baris("Sistem Contoh"));
    expect(bawah()).toHaveTextContent("Sistem Contoh dipilih");
    expect(bawah()).toHaveTextContent("File sistem, dilindungi");
  });

  it("r1_belum_dipindai_dan_empat_keadaan_drive", async () => {
    scans = [];
    render(<App />);
    expect(await screen.findByRole("heading", { name: "C: belum dipindai" })).toBeInTheDocument();
    const utama = () => screen.getByRole("main");
    fireEvent.click(within(utama()).getByRole("button", { name: "Pindai C:" }));
    await waitFor(() => expect(dipanggil("start_scan")).toEqual([{ path: "C:\\" }]));
    fireEvent.click(await screen.findByRole("button", { name: /Batalkan/ }));
    act(() => useApp.getState().selectDrive("F:\\"));
    expect(utama()).toHaveTextContent("Memeriksa drive F:");
    expect(within(utama()).queryByRole("button", { name: "Pindai F:" })).toBeNull();
    act(() => useApp.getState().selectDrive("G:\\"));
    expect(utama()).toHaveTextContent("Drive G: tidak tersedia");
    act(() => useApp.getState().selectDrive("Q:\\"));
    expect(utama()).toHaveTextContent("Drive Q: tidak ditemukan");
  });

  it("r6_pindaian_yang_usang_menawarkan_pindai_ulang_dan_pohon_dibuang_keluar_dari_daftar", async () => {
    scans = [pindaian("C:\\", { perlu_pindai_ulang: true }), pindaian("C:\\Contoh\\Sub", { waktu: 5 })];
    await buka();
    expect(screen.getByRole("combobox", { name: "Hasil pindaian" })).toHaveTextContent("C:\\Contoh\\Sub");
    fireEvent.click(screen.getByRole("button", { name: "Pindai ulang" }));
    await waitFor(() => expect(dipanggil("start_scan")).toEqual([{ path: "C:\\" }]));
    fireEvent.click(await screen.findByRole("button", { name: /Batalkan/ }));

    scans = [pindaian("C:\\")];
    const laporan: OpReport = { op_id: 1, done: [], skipped: [], bytes: 0, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: ["C:\\"], pohon_dibuang: ["C:\\Contoh\\Sub"] };
    await act(async () => usePindai.getState().terapkanLaporan(laporan));
    expect(usePindai.getState().scans?.map((s) => s.root)).toEqual(["C:\\"]);
    expect(screen.queryByRole("combobox", { name: "Hasil pindaian" })).toBeNull();
  });

  it("r7_r10_tabel_memuat_setiap_anak_dan_petak_lainnya_menuju_item_kecil", async () => {
    await buka();
    for (let i = 1; i <= 7; i++) expect(baris(`kecil-${i}.log`)).toBeDefined();
    expect(within(tabel()).queryByText(/^Lainnya/)).toBeNull();
    // Urutkan menurut nama dulu: klik "Lainnya" mengembalikan urutan ukuran supaya item kecilnya berurutan.
    fireEvent.click(within(tabel()).getByRole("button", { name: "Nama" }));
    await waitFor(() => expect(within(tabel()).getByRole("columnheader", { name: "Nama" })).toHaveAttribute("aria-sort", "ascending"));
    fireEvent.click(petak(/^Lainnya, 9 item kecil digabung/));
    await waitFor(() => expect(bawah()).toHaveTextContent("kecil-1.log dipilih"));
    expect(within(tabel()).getByRole("columnheader", { name: "Ukuran" })).toHaveAttribute("aria-sort", "descending");
    expect(document.activeElement).toBe(tabel());
    expect(petak(/^Lainnya/)).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(within(bawah()).getByRole("button", { name: /Buka di Explorer/ }));
    expect(dipanggil("reveal_path")).toEqual([{ path: "C:\\kecil-1.log" }]);
  });

  it("r10_urutkan_mempertahankan_item_terpilih_dengan_mencari_namanya", async () => {
    await buka();
    fireEvent.click(baris("kecil-3.log"));
    fireEvent.click(within(tabel()).getByRole("button", { name: "Nama" }));
    await waitFor(() => expect(dipanggil("view_children").at(-1)).toMatchObject({ sort: "name", pilih: "kecil-3.log" }));
    await waitFor(() => expect(baris("kecil-3.log")).toHaveAttribute("aria-selected", "true"));
    expect(bawah()).toHaveTextContent("kecil-3.log dipilih");
  });

  it("ru7_r10_seratus_ribu_baris_dimuat_per_halaman", async () => {
    const banyak = Array.from({ length: 100_000 }, (_, i) => anak({ id: 1000 + i, name: `f${String(i).padStart(6, "0")}`, is_dir: false, size: 4096, files: 1 }));
    timpa.view_children = (a) => jawab(a, banyak);
    await buka();
    // Ribuan file sama kecil: treemap tetap mengatakan sesuatu.
    expect(petak(/^Lainnya, 100\.000 item kecil digabung/)).toBeInTheDocument();
    expect(within(tabel()).getAllByRole("row").length).toBeLessThan(60);
    fireEvent.keyDown(tabel(), { key: "End" });
    await waitFor(() => expect(baris("f099999")).toBeDefined());
    expect(dipanggil("view_children").at(-1)).toMatchObject({ offset: 99_800, limit: 200 });
    expect(bawah()).toHaveTextContent("f099999 dipilih");
    expect(within(tabel()).getAllByRole("row").length).toBeLessThan(60);
    expect(dipanggil("view_children").length).toBeLessThan(6);
  });

  it("r2_r4_tautan_dan_folder_tak_terbaca_tidak_dibuka_dan_menyebut_sebabnya", async () => {
    await buka();
    for (const [nama, sebab] of [["Terkunci Contoh", "Tidak bisa dibaca: Akses ditolak"], ["Pintasan Contoh", "Tautan ke tempat lain"]]) {
      const n = dipanggil("view_children").length;
      fireEvent.click(baris(nama));
      fireEvent.doubleClick(baris(nama));
      fireEvent.keyDown(tabel(), { key: "Enter" });
      expect(dipanggil("view_children").length).toBe(n);
      expect(bawah()).toHaveTextContent(sebab);
    }
    expect(bawah()).toHaveTextContent("Pintasan Contoh dipilih");
  });

  it("r4_folder_terbaca_sebagian_bisa_dibuka_dan_ditandai_di_semua_tempat", async () => {
    ISI[1] = AKAR.map((c) => (c.id === 2 ? { ...c, tidak_lengkap: true } : c));
    try {
      await buka();
      const p = petak(/^Proyek Aurora,/);
      expect(p).toHaveAccessibleName(expect.stringContaining("≥ 60 GB, tidak lengkap"));
      expect(baris("Proyek Aurora")).toHaveTextContent("tidak lengkap");
      expect(baris("Proyek Aurora")).toHaveTextContent("≥ 60 GB");
      fireEvent.click(baris("Proyek Aurora"));
      expect(bawah()).toHaveTextContent("≥ 60 GB (tidak lengkap)");
      expect(screen.getByText(/di folder ini/)).toHaveTextContent("≥");
      fireEvent.click(p);
      await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());
    } finally {
      ISI[1] = AKAR;
    }
  });

  it("r6_pohon_yang_diganti_pindaian_batal_tidak_menerima_id_lama", async () => {
    await buka();
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());
    // Pindaian yang sudah dibatalkan tetap selesai dan mengganti pohon.
    scans = [pindaian("C:\\", { versi: 2 })];
    const lambat = tunda<ChildrenView>();
    timpa.view_children = () => lambat.janji;
    const sebelum = dipanggil("view_children").length;
    await kirim("scan://done", { id: 99, ok: true, dibatalkan: false, pesan: null, root: "C:\\", files: 1, bytes: 1 });
    await waitFor(() => expect(dipanggil("view_children").length).toBeGreaterThan(sebelum));
    expect(screen.queryByRole("button", { name: /^Sketsa,/ })).toBeNull();
    expect(screen.queryByRole("grid")).toBeNull();
    expect(dipanggil("view_children").slice(sebelum).every((a) => a.node === null && a.pilih === undefined)).toBe(true);
    await act(async () => lambat.selesai(tampilan("C:\\", null, undefined, {}, 2)));
    expect(petak(/^Proyek Aurora,/)).toBeInTheDocument();
  });

  it("r6_backend_menolak_id_pohon_lama_lalu_kembali_ke_akar", async () => {
    await buka();
    timpa.view_children = (a) => {
      if (a.node !== null) throw { kode: "pohon_berganti", pesan: "diganti" };
      return jawab(a, [anak({ id: 2, name: "Isi Baru" })], 2);
    };
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(petak(/^Isi Baru,/)).toBeInTheDocument());
    expect(dipanggil("view_children").at(-2)).toMatchObject({ node: 2, versi: 1 });
  });

  it("r6_laporan_operasi_memuat_ulang_folder_yang_sama_dan_yang_terhapus_kembali_ke_akar", async () => {
    await buka();
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(petak(/^Sketsa,/)).toBeInTheDocument());
    const kosong: OpReport = { op_id: 1, done: [], skipped: [], bytes: 0, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: [], pohon_dibuang: [] };
    await act(async () => usePindai.getState().terapkanLaporan(kosong));
    await waitFor(() => expect(dipanggil("view_children").at(-1)).toMatchObject({ node: 2, versi: 1 }));
    timpa.view_children = (a) => {
      if (a.node !== null) throw { kode: "node_tidak_ada", pesan: "hilang" };
      return jawab(a);
    };
    await act(async () => usePindai.getState().terapkanLaporan(kosong));
    await waitFor(() => expect(petak(/^Proyek Aurora,/)).toBeInTheDocument());
  });

  it("r8_fokus_tetap_di_tampilan_sesudah_folder_kosong_backspace_dan_remah", async () => {
    await buka();
    fireEvent.click(petak(/^Foto 📷 Zéta,/));
    await screen.findByText("Folder ini kosong.");
    await waitFor(() => expect(document.activeElement).toHaveTextContent("Foto 📷 Zéta"));
    expect(document.activeElement).toHaveAttribute("aria-current", "location");
    tekan("Backspace", document.activeElement!);
    await waitFor(() => expect(document.activeElement).toBe(petak(/^Foto 📷 Zéta,/)));
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(document.activeElement).toBe(petak(/^Sketsa,/)));
    fireEvent.click(within(remah()).getByRole("button", { name: "C:\\" }));
    await waitFor(() => expect(document.activeElement).toBe(petak(/^Proyek Aurora,/)));
  });

  it("r7_penjelasan_lainnya_terlihat_saat_dipilih_dengan_keyboard", async () => {
    await buka();
    act(() => petak(/^Proyek Aurora,/).focus());
    fireEvent.keyDown(document.activeElement!, { key: "End" });
    expect(bawah()).toHaveTextContent("Gabungan 9 item kecil. Enter menampilkannya di tabel.");
    expect(within(bawah()).getByRole("button", { name: /Buka di Explorer/ })).toBeDisabled();
  });

  it("r8_jawaban_yang_belum_datang_ditandai_memperbarui", async () => {
    await buka();
    expect(screen.queryByText("Memperbarui daftar…")).toBeNull();
    timpa.view_children = () => tunda<ChildrenView>().janji;
    fireEvent.click(within(tabel()).getByRole("button", { name: "Nama" }));
    expect(screen.getByText("Memperbarui daftar…")).toBeInTheDocument();
  });

  it("ru1_cincin_fokus_petak_minimal_3_banding_1_di_semua_kategori_dan_beda_dari_terpilih", async () => {
    await buka();
    fireEvent.click(baris("Proyek Aurora"));
    const p = petak(/^Proyek Aurora,/);
    expect(p).toHaveClass("focus-visible:outline-text", "focus-visible:outline-dashed", "focus-visible:-outline-offset-4", "border-text");
    const t = tokenHex();
    for (const k of ["app", "doc", "media", "arsip", "kode", "lainnya"]) for (const tema of [0, 1]) expect(rasio(t.text[tema], t[`cat-${k}`][tema])).toBeGreaterThanOrEqual(3);
    // Aturan dasar tidak boleh mengalahkan kelas cincin: harus berada di lapisan dasar.
    expect(appCss).toMatch(/@layer base \{\s*:focus-visible/);
  });

  it("r4_ru5_folder_berisi_hanya_yang_tak_terbaca_tidak_disebut_0_b", async () => {
    await buka();
    const isi = [anak({ id: 50, name: "tertutup", size: 0, files: 0, unreadable: true, alasan: "Akses ditolak" }), anak({ id: 51, name: "separuh", size: 0, files: 0, tidak_lengkap: true })];
    timpa.view_children = () => ({ ...tampilan("C:\\", 3, isi), unreadable: 2, sebab_tak_terbaca: "Akses ditolak" });
    fireEvent.click(petak(/^Proyek Aurora,/));
    expect(await screen.findByText(/Ukuran tidak tersedia/)).toHaveTextContent("2 item di folder ini tidak bisa dibaca (Akses ditolak)");
    expect(screen.queryByText(/berukuran 0 B/)).toBeNull();
    const main = () => screen.getByRole("main");
    expect(main().textContent).not.toMatch(/(^|[^\d,])0 B/);
    const sel = within(baris("separuh")).getAllByRole("gridcell");
    for (const i of [1, 3]) expect(sel[i]).toHaveTextContent("Tidak tersedia");
    // Teks biasa, bukan Plex Mono (R-U2): mono membuatnya meluber ke kolom sebelah.
    expect(main().querySelector(".font-mono")?.textContent ?? "").not.toContain("Tidak tersedia");
    for (const m of main().querySelectorAll(".font-mono")) expect(m.textContent).not.toContain("Tidak tersedia");
    expect(screen.getByText(/di folder ini,/)).toHaveTextContent("Tidak tersedia");
  });

  const DATAR = Array.from({ length: 1000 }, (_, i) => anak({ id: 1000 + i, name: `f${String(i).padStart(4, "0")}`, is_dir: false, size: (1000 - i) * 1024, files: 1 }));
  const kepala = (n: string) => within(tabel()).getByRole("button", { name: n });
  const diurut = (n: string) => within(tabel()).getByRole("columnheader", { name: n }).getAttribute("aria-sort");

  it("r10_urutan_yang_gagal_tidak_mengubah_kepala_tabel_dan_halaman_tetap_dari_urutan_lama", async () => {
    timpa.view_children = (a) => {
      if (a.sort === "name") throw { kode: "gagal", pesan: "Tidak bisa diurutkan." };
      return jawab(a, DATAR);
    };
    await buka();
    fireEvent.click(kepala("Nama"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Tidak bisa diurutkan.");
    expect(diurut("Ukuran")).toBe("descending");
    expect(diurut("Nama")).toBeNull();
    fireEvent.keyDown(tabel(), { key: "End" });
    await waitFor(() => expect(baris("f0999")).toBeDefined());
    expect(dipanggil("view_children").at(-1)).toMatchObject({ sort: "size", desc: true, offset: 800 });
  });

  it("r8_folder_yang_gagal_dibuka_tidak_memindahkan_halaman_tabel", async () => {
    await buka();
    timpa.view_children = (a) => {
      if (a.node === 2) throw { kode: "gagal", pesan: "Tidak bisa dibuka." };
      return jawab(a);
    };
    fireEvent.click(petak(/^Proyek Aurora,/));
    expect(await screen.findByRole("alert")).toHaveTextContent("Tidak bisa dibuka.");
    fireEvent.click(kepala("Nama"));
    await waitFor(() => expect(diurut("Nama")).toBe("ascending"));
    expect(dipanggil("view_children").at(-1)).toMatchObject({ node: null, sort: "name" });
  });

  it("r10_dua_kali_urut_cepat_dan_baris_yang_halamannya_belum_dimuat_tetap_terpilih", async () => {
    timpa.view_children = (a) => jawab(a, DATAR);
    await buka();
    fireEvent.click(baris("f0003"));
    const tunggu: { a: Record<string, unknown>; t: ReturnType<typeof tunda<ChildrenView>> }[] = [];
    timpa.view_children = (a) => {
      const t = tunda<ChildrenView>();
      tunggu.push({ a, t });
      return t.janji;
    };
    fireEvent.click(kepala("Nama"));
    fireEvent.click(kepala("Nama"));
    expect(tunggu.map((x) => [x.a.sort, x.a.desc, x.a.pilih])).toEqual([["name", false, "f0003"], ["name", true, "f0003"]]);
    timpa.view_children = (a) => jawab(a, DATAR);
    await act(async () => tunggu[1].t.selesai(jawab(tunggu[1].a, DATAR)));
    expect(diurut("Nama")).toBe("descending");
    expect(baris("f0003")).toHaveAttribute("aria-selected", "true");
    expect(bawah()).toHaveTextContent("f0003 dipilih");
  });

  it("ru7_baris_yang_belum_dimuat_tidak_bisa_jadi_sasaran_aksi", async () => {
    timpa.view_children = (a) => jawab(a, DATAR);
    await buka();
    const halaman = tunda<ChildrenView>();
    let permintaan!: Record<string, unknown>;
    timpa.view_children = (a) => ((permintaan = a), halaman.janji);
    fireEvent.keyDown(tabel(), { key: "End" });
    expect(bawah()).toHaveTextContent("Memuat baris");
    expect(bawah()).not.toHaveTextContent("f0000");
    expect(within(bawah()).getByRole("button", { name: /Buka di Explorer/ })).toBeDisabled();
    fireEvent.keyDown(tabel(), { key: "Enter" });
    await act(async () => halaman.selesai(jawab(permintaan, DATAR)));
    expect(bawah()).toHaveTextContent("f0999 dipilih");
  });

  it("ru7_permintaan_halaman_paling_banyak_dua_sekaligus_dan_yang_tak_terlihat_dilewati", async () => {
    const banyak = Array.from({ length: 100_000 }, (_, i) => anak({ id: 1000 + i, name: `f${String(i).padStart(6, "0")}`, is_dir: false, size: 4096, files: 1 }));
    timpa.view_children = (a) => jawab(a, banyak);
    await buka();
    const tunggu: { a: Record<string, unknown>; t: ReturnType<typeof tunda<ChildrenView>> }[] = [];
    timpa.view_children = (a) => {
      const t = tunda<ChildrenView>();
      tunggu.push({ a, t });
      return t.janji;
    };
    const gulir = tabel().querySelector<HTMLElement>("[data-gulir]")!;
    for (const i of [1000, 2000, 3000, 4000, 5000]) {
      gulir.scrollTop = i * 40;
      fireEvent.scroll(gulir);
    }
    expect(tunggu.length).toBeLessThanOrEqual(2);
    for (let i = 0; i < tunggu.length && i < 8; i++) await act(async () => tunggu[i].t.selesai(jawab(tunggu[i].a, banyak)));
    const diminta = tunggu.map((x) => x.a.offset as number);
    expect(diminta.length).toBeLessThanOrEqual(4);
    expect(diminta).toContain(5000);
    expect(diminta).not.toContain(3000);
  });

  it("ru1_ac22_peta_disk_terbaca_di_dua_tema", async () => {
    await buka();
    expect(document.querySelector(".bg-cat-app")).not.toBeNull();
    expect(auditKontras()).toEqual([]);
  });
});

describe("Memindai", () => {
  async function mulaiPindai(path = "C:\\") {
    await buka();
    act(() => useApp.getState().requestScan(path));
    await screen.findByRole("heading", { name: `Memindai ${path}` });
  }
  const progres = (id: number, o: object = {}) => ({ id, files: 412_380, bytes: 121.4 * GB, current: "C:\\Contoh\\Folder é 📚\\a.bin", elapsed_ms: 65_000, ...o });

  it("r5_menampilkan_jumlah_byte_waktu_path_dan_progres_terhadap_ruang_terpakai", async () => {
    await mulaiPindai();
    await kirim("scan://progress", progres(7));
    const kartu = screen.getByRole("region", { name: "Memindai C:\\" });
    expect(kartu).toHaveTextContent("412.380");
    expect(kartu).toHaveTextContent("121,4 GB");
    expect(kartu).toHaveTextContent("1:05");
    expect(kartu).toHaveTextContent("a.bin");
    // 121,4 dari (270 - 27,2) GB terpakai = 50%.
    expect(within(kartu).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
    expect(screen.getByRole("button", { name: "Pindai" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Pilih folder" })).toBeDisabled();
    expect(auditKontras()).toEqual([]);
  });

  it("r5_progres_pindaian_folder_tidak_menentu_dan_kejadian_pekerjaan_lain_diabaikan", async () => {
    await mulaiPindai("C:\\Contoh\\Folder");
    await kirim("scan://progress", progres(7));
    await kirim("scan://progress", progres(3, { files: 1 }));
    const kartu = screen.getByRole("region", { name: "Memindai C:\\Contoh\\Folder" });
    expect(within(kartu).getByRole("progressbar")).not.toHaveAttribute("aria-valuenow");
    expect(kartu).toHaveTextContent("412.380");
  });

  it("r5_ac3_esc_membatalkan_seketika_dan_hasil_lama_tetap_dipakai", async () => {
    await mulaiPindai();
    tekan("Escape");
    // Tanpa menunggu backend: UI normal pada saat itu juga.
    expect(screen.queryByRole("heading", { name: /Memindai/ })).toBeNull();
    expect(petak(/^Proyek Aurora,/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Pindai" })).toBeEnabled();
    expect(dipanggil("cancel_scan").length).toBe(1);
    await kirim("scan://done", { id: 7, ok: false, dibatalkan: true, pesan: "Pemindaian dibatalkan", root: "C:\\", files: null, bytes: null });
    expect(screen.queryByText(/Pemindaian gagal/)).toBeNull();
    expect(petak(/^Proyek Aurora,/)).toBeInTheDocument();
  });

  it("ac3_batalkan_sebelum_id_kembali_tetap_membatalkan_di_backend", async () => {
    const mulai = tunda<{ id: number }>();
    timpa.start_scan = () => mulai.janji;
    await mulaiPindai();
    fireEvent.click(screen.getByRole("button", { name: /Batalkan/ }));
    expect(screen.queryByRole("heading", { name: /Memindai/ })).toBeNull();
    await act(async () => mulai.selesai({ id: 9 }));
    expect(dipanggil("cancel_scan").length).toBe(1);
    await kirim("scan://progress", progres(9));
    expect(screen.queryByRole("heading", { name: /Memindai/ })).toBeNull();
  });

  it("ac3_pindai_baru_sesudah_batal_menunggu_slot_backend_bebas", async () => {
    await mulaiPindai();
    tekan("Escape");
    let tolak = 2;
    timpa.start_scan = () => {
      if (tolak-- > 0) throw { kode: "pindai_berjalan", pesan: "Pemindaian lain sedang berjalan." };
      return { id: 8 };
    };
    act(() => useApp.getState().requestScan("C:\\"));
    await waitFor(() => expect(dipanggil("start_scan").length).toBe(4), { timeout: 3000 });
    await kirim("scan://progress", progres(8, { files: 5 }));
    expect(screen.getByRole("region", { name: "Memindai C:\\" })).toHaveTextContent("Waktu berjalan");
    expect(screen.queryByText(/Pemindaian gagal/)).toBeNull();
  });

  it("r5_selesai_memuat_ulang_hasil_dan_menampilkannya", async () => {
    scans = [];
    render(<App />);
    await screen.findByRole("heading", { name: "C: belum dipindai" });
    act(() => useApp.getState().requestScan("E:\\Contoh"));
    await screen.findByRole("heading", { name: "Memindai E:\\Contoh" });
    scans = [pindaian("E:\\Contoh")];
    await kirim("scan://done", { id: 7, ok: true, dibatalkan: false, pesan: null, root: "E:\\Contoh", files: 1, bytes: 1 });
    await screen.findByRole("group", { name: "Peta folder" });
    expect(useApp.getState().selectedDrive).toBe("E:\\");
    expect(dipanggil("view_children").at(-1)).toMatchObject({ root: "E:\\Contoh", node: null });
  });

  it("r5_galat_pindai_menyebut_sebab_dan_bisa_dicoba_lagi_tanpa_membuang_hasil_lama", async () => {
    await mulaiPindai();
    // Drive dicabut di tengah jalan.
    await kirim("drives://changed", [DRIVE_TANPA_RECYCLE]);
    expect(screen.getByRole("region", { name: "Memindai C:\\" })).toHaveTextContent("Drive C: tidak terhubung");
    // Drive penuh yang dicabut bukan "folder".
    expect(screen.getByRole("region", { name: "Memindai C:\\" }).textContent).not.toContain("untuk folder");
    await kirim("scan://done", { id: 7, ok: false, dibatalkan: false, pesan: "Folder tidak bisa dibuka.", root: "C:\\", files: null, bytes: null });
    const galat = screen.getByRole("alert");
    expect(galat).toHaveTextContent("Pemindaian gagal");
    expect(galat).toHaveTextContent("Folder tidak bisa dibuka.");
    expect(petak(/^Proyek Aurora,/)).toBeInTheDocument();
    expect(screen.getByRole("main")).toHaveTextContent("Drive C: tidak terhubung");
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    await waitFor(() => expect(dipanggil("start_scan").length).toBe(2));
  });

  it("r5_start_scan_yang_ditolak_tampil_sebagai_galat", async () => {
    await buka();
    timpa.start_scan = () => {
      throw { kode: "path_tidak_valid", pesan: "Path harus lengkap." };
    };
    act(() => useApp.getState().requestScan("Q:\\"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Path harus lengkap.");
    expect(screen.queryByRole("heading", { name: /Memindai/ })).toBeNull();
  });
});

describe("File Besar", () => {
  async function bukaBesar() {
    useApp.setState({ screen: "besar" });
    render(<App />);
    await screen.findByRole("grid");
  }
  const tombol = (n: string) => screen.getByRole("button", { name: n });

  it("r11_ac6_meminta_500_terbesar_dan_filter_mengubah_permintaan", async () => {
    await bukaBesar();
    expect(dipanggil("top_files")[0]).toEqual({ min_size: 100 * 1024 ** 2, kind: null, limit: 500 });
    expect(baris("rekaman.mp4")).toHaveTextContent("Video");
    expect(baris("rekaman.mp4")).toHaveTextContent("4 GB");
    expect(baris("halaman.sys")).toHaveTextContent("Tidak tersedia");
    expect(within(baris("halaman.sys")).getByTitle("File sistem, dilindungi")).toBeInTheDocument();
    for (const [nama, nilai] of [["500 MB", 500 * 1024 ** 2], ["1 GB", GB]] as const) {
      fireEvent.click(tombol(nama));
      await waitFor(() => expect(dipanggil("top_files").at(-1)).toMatchObject({ min_size: nilai }));
      expect(tombol(nama)).toHaveAttribute("aria-pressed", "true");
    }
    for (const [nama, kind] of [["Video", "video"], ["Arsip", "arsip"], ["Image disk", "imagedisk"], ["Installer", "installer"], ["Semua", null]] as const) {
      fireEvent.click(tombol(nama));
      await waitFor(() => expect(dipanggil("top_files").at(-1)).toMatchObject({ kind, min_size: GB }));
    }
    expect(auditKontras()).toEqual([]);
  });

  it("r11_jawaban_saringan_lama_tidak_menimpa_yang_baru_dan_baris_lama_tetap_selagi_memuat", async () => {
    await bukaBesar();
    const lambat = tunda<unknown>();
    timpa.top_files = (a) => (a.kind === "video" ? lambat.janji : { total: 1, items: [{ ...BESAR[1], path: "C:\\Contoh\\cadangan.zip", kind: "arsip", protected: false }] });
    fireEvent.click(tombol("Video"));
    expect(baris("rekaman.mp4")).toBeInTheDocument();
    fireEvent.click(tombol("Arsip"));
    await waitFor(() => expect(baris("cadangan.zip")).toBeInTheDocument());
    await act(async () => lambat.selesai({ total: 2, items: BESAR }));
    expect(screen.queryByText("rekaman.mp4")).toBeNull();
  });

  it("r11_kosong_dengan_dan_tanpa_pindaian", async () => {
    await bukaBesar();
    timpa.top_files = () => ({ total: 0, items: [] });
    fireEvent.click(tombol("1 GB"));
    expect(await screen.findByText(/Tidak ada file/)).toBeInTheDocument();
    expect(screen.queryByRole("grid")).toBeNull();
    scans = [];
    await act(async () => usePindai.getState().muat());
    expect(screen.getByText("Belum ada hasil pindaian")).toBeInTheDocument();
  });

  it("r11_gagal_membaca_daftar_pindaian_menawarkan_coba_lagi", async () => {
    useApp.setState({ screen: "besar" });
    let gagal = true;
    timpa.list_scans = () => {
      if (gagal) throw { kode: "gagal", pesan: "Daftar tidak terbaca." };
      return scans;
    };
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Daftar tidak terbaca.");
    expect(screen.queryByText("Memuat…")).toBeNull();
    gagal = false;
    fireEvent.click(tombol("Coba lagi"));
    expect(await screen.findByRole("grid")).toBeInTheDocument();
  });

  it("r11_saringan_yang_gagal_tidak_menyisakan_baris_dan_hitungan_lama", async () => {
    await bukaBesar();
    const lambat = tunda<unknown>();
    timpa.top_files = () => lambat.janji;
    fireEvent.click(tombol("Video"));
    expect(screen.getByText("Memperbarui daftar…")).toBeInTheDocument();
    await act(async () => lambat.gagal({ kode: "gagal", pesan: "Tidak bisa menyaring." }));
    expect(screen.getByRole("alert")).toHaveTextContent("Tidak bisa menyaring.");
    expect(screen.queryByRole("grid")).toBeNull();
    expect(screen.queryByText(/file cocok/)).toBeNull();
    expect(screen.queryByText("rekaman.mp4")).toBeNull();
  });

  it("r11_coba_lagi_menghapus_galat_lama_dan_menunjukkan_sedang_memuat", async () => {
    await bukaBesar();
    timpa.top_files = () => {
      throw { kode: "gagal", pesan: "Tidak bisa menyaring." };
    };
    fireEvent.click(tombol("Video"));
    await screen.findByRole("alert");
    timpa.top_files = () => tunda<unknown>().janji;
    fireEvent.click(tombol("Coba lagi"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("Memuat…")).toBeInTheDocument();
  });

  it("r9_data_contoh_setiap_folder_yang_bisa_dibuka_punya_isi", () => {
    for (const f of Object.values(FOLDER)) for (const c of f.anak) if (c.is_dir && !c.link && !c.unreadable) expect(FOLDER[c.id!], c.name).toBeDefined();
  });

  it("r11_data_contoh_jenisnya_sesuai_ekstensi", () => {
    const jenis: Record<string, string> = { mp4: "video", zip: "arsip", iso: "imagedisk", exe: "installer", jpg: "gambar", docx: "dokumen", xlsx: "dokumen", txt: "teks", mp3: "audio", bin: "lainnya" };
    for (const f of bigFilesSample(200)) expect(f.kind).toBe(jenis[f.path.split(".").at(-1)!]);
  });

  it("r38_file_terpilih_bisa_dibuka_di_explorer", async () => {
    await bukaBesar();
    fireEvent.click(baris("halaman.sys"));
    expect(bawah()).toHaveTextContent("halaman.sys dipilih");
    expect(bawah()).toHaveTextContent("File sistem, dilindungi");
    fireEvent.click(within(bawah()).getByRole("button", { name: /Buka di Explorer/ }));
    expect(dipanggil("reveal_path")).toEqual([{ path: "C:\\Contoh\\Sistem\\halaman.sys" }]);
  });
});

describe("sisi kiri", () => {
  it("r1_daftar_drive_memberi_tanda_bila_masih_bisa_digulir", async () => {
    const tinggi = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollHeight");
    Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 10_000 });
    try {
      await buka();
      expect(screen.getByText("Gulir untuk drive lain")).toBeInTheDocument();
    } finally {
      if (tinggi) Object.defineProperty(HTMLElement.prototype, "scrollHeight", tinggi);
      else delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight;
    }
  });

  it("r1_angka_ruang_kosong_dan_recycle_bin_tidak_dipotong_atau_dipecah", async () => {
    await buka();
    const kartu = screen.getByRole("group", { name: /C:/ });
    expect(within(kartu).getByText(/kosong dari/).closest(".whitespace-nowrap")).not.toBeNull();
    const rb = within(kartu).getByText(/Recycle Bin|Bin/, { selector: "p" });
    expect(rb.textContent).toMatch(/^Recycle Bin 2,3 GB/);
    expect(rb.className).not.toMatch(/truncate|sr-only/);
    expect(rb.parentElement!.className).toContain("pendek:flex-wrap");
  });
});

describe("waktu relatif", () => {
  it("ru2_ru5_dipindai_berapa_lama_lalu", () => {
    const n = 1_797_400_000;
    expect(formatLalu(n - 5, n)).toBe("baru saja");
    expect(formatLalu(n - 125, n)).toBe("2 menit lalu");
    expect(formatLalu(n - 3 * 3600, n)).toBe("3 jam lalu");
    expect(formatLalu(n - 3 * 86400, n)).toBe("3 hari lalu");
    expect(formatLalu(Number.NaN, n)).toBe("Tidak tersedia");
  });
});

/** Yang terlambat datang (jawaban, halaman, efek) hanya boleh menyelesaikan pilihan pengguna, tidak menggantinya. */
describe("Peta Disk: pilihan terakhir pengguna menang", () => {
  const KB = 1024;
  const berkas = (i: number) => anak({ id: 1000 + i, name: `f${String(i).padStart(4, "0")}`, is_dir: false, size: (1000 - i) * KB, files: 1 });
  const BANYAK: Child[] = [anak({ id: 900, name: "raksasa.bin", is_dir: false, size: 3 * GB, files: 1 }), anak({ id: 7, name: "Gudang", size: 2 * GB }), ...Array.from({ length: 1000 }, (_, i) => berkas(i))];
  const DALAM: Child[] = Array.from({ length: 450 }, (_, i) => anak({ id: 5000 + i, name: `isi-${String(i).padStart(3, "0")}`, is_dir: false, size: (450 - i) * KB, files: 1 }));
  const isiNode = (node: unknown) => (node === 7 ? DALAM : BANYAK);
  const balas = (a: Record<string, unknown>, items = isiNode(a.node)) => jawab(a, items);

  type Tertunda = { a: Record<string, unknown>; t: ReturnType<typeof tunda<ChildrenView>> };
  let antrean: Tertunda[] = [];
  /** Sesudah ini setiap `view_children` menunggu dijawab. */
  function tahan() {
    antrean = [];
    timpa.view_children = (a) => {
      const t = tunda<ChildrenView>();
      antrean.push({ a, t });
      return t.janji;
    };
  }
  async function lepas(q: Tertunda, items?: Child[]) {
    antrean = antrean.filter((x) => x !== q);
    await act(async () => q.t.selesai(balas(q.a, items)));
  }
  async function tolak(q: Tertunda, kode = "gagal") {
    antrean = antrean.filter((x) => x !== q);
    await act(async () => q.t.gagal({ kode, pesan: `galat ${kode}` }));
  }
  async function beres() {
    for (let i = 0; antrean.length > 0 && i < 50; i++) await lepas(antrean[0]);
  }
  async function bukaBanyak() {
    timpa.view_children = (a) => balas(a);
    await buka();
  }
  const kepala = (n: string) => within(tabel()).getByRole("button", { name: n });
  const sorot = () => [...tabel().querySelectorAll('[role="row"][aria-selected="true"]')];
  const explorer = () => within(bawah()).getByRole("button", { name: /Buka di Explorer/ });
  /** Sorot, bilah bawah, dan sasaran aksi menunjuk item yang sama. */
  function sepakat(nama: string) {
    expect(bawah()).toHaveTextContent(`${nama} dipilih`);
    expect(sorot().map((r) => r.textContent)).toEqual([expect.stringContaining(nama)]);
    const sebelum = dipanggil("reveal_path").length;
    fireEvent.click(explorer());
    expect(String(dipanggil("reveal_path")[sebelum].path).endsWith(`\\${nama}`)).toBe(true);
  }

  it.each([
    ["petak", () => fireEvent.click(petak(/^raksasa\.bin,/)), "raksasa.bin"],
    ["Lainnya", () => fireEvent.click(petak(/^Lainnya/)), "f0000"],
    ["kepala kolom", () => fireEvent.click(kepala("Nama")), null],
    ["folder lain", () => fireEvent.click(petak(/^Gudang,/)), null],
  ])("r8_halaman_yang_terlambat_tidak_merebut_pilihan_sesudah_%s", async (_, aksi, akhir) => {
    await bukaBanyak();
    tahan();
    fireEvent.keyDown(tabel(), { key: "End" });
    const terlambat = antrean[0];
    expect(terlambat.a.offset).toBeGreaterThan(0);
    antrean = [];
    aksi();
    await beres();
    await act(async () => terlambat.t.selesai(balas(terlambat.a)));
    await beres();
    if (akhir) sepakat(akhir);
    else {
      expect(bawah()).toHaveTextContent("Tidak ada yang dipilih");
      expect(sorot()).toEqual([]);
      expect(explorer()).toBeDisabled();
    }
  });

  it.each([
    ["ada di daftar baru", undefined],
    ["pilihan lama sudah hilang", BANYAK.filter((c) => c.name !== "raksasa.bin")],
  ])("r10_pilih_b_selagi_urutan_dimuat_b_tetap_terpilih_%s", async (_, isiBaru) => {
    await bukaBanyak();
    fireEvent.click(kepala("Nama"));
    await waitFor(() => expect(kepala("Nama").closest('[role="columnheader"]')).toHaveAttribute("aria-sort", "ascending"));
    fireEvent.click(kepala("Nama"));
    await waitFor(() => expect(kepala("Nama").closest('[role="columnheader"]')).toHaveAttribute("aria-sort", "descending"));
    fireEvent.click(baris("Gudang")); // A
    tahan();
    fireEvent.click(kepala("Nama")); // urutan naik: f0999 tidak ada di halaman yang dikembalikan
    const urut = antrean[0];
    // B dipilih di tampilan lama selagi urutan baru dimuat.
    fireEvent.click(baris("f0999"));
    await lepas(urut, isiBaru);
    for (let i = 0; antrean.length > 0 && i < 20; i++) await lepas(antrean[0], isiBaru);
    sepakat("f0999");
  });

  it("r7_item_yang_dipilih_sesudah_lainnya_tidak_diganti_saat_item_lainnya_datang", async () => {
    await bukaBanyak();
    fireEvent.click(kepala("Nama"));
    await waitFor(() => expect(kepala("Nama").closest('[role="columnheader"]')).toHaveAttribute("aria-sort", "ascending"));
    tahan();
    fireEvent.click(petak(/^Lainnya/));
    fireEvent.click(baris("f0001"));
    await beres();
    sepakat("f0001");
  });

  it("r8_backspace_lalu_kepala_kolom_tetap_membuka_induk_di_folder_asal", async () => {
    await bukaBanyak();
    fireEvent.click(petak(/^Gudang,/));
    await waitFor(() => expect(remah()).toHaveTextContent("Gudang"));
    tahan();
    tekan("Backspace");
    fireEvent.click(kepala("Nama"));
    const terakhir = antrean.at(-1)!;
    expect(terakhir.a).toMatchObject({ sort: "name", pilih: "Gudang" });
    await lepas(terakhir);
    await beres();
    sepakat("Gudang");
  });

  it("r8_item_folder_lama_yang_dipilih_selagi_induk_dimuat_tidak_diganti_folder_asal", async () => {
    await bukaBanyak();
    fireEvent.click(petak(/^Gudang,/));
    await waitFor(() => expect(remah()).toHaveTextContent("Gudang"));
    tahan();
    tekan("Backspace");
    fireEvent.click(baris("isi-001")); // pilihan terakhir, tetapi foldernya akan ditinggalkan
    await beres();
    expect(bawah()).toHaveTextContent("Tidak ada yang dipilih");
    expect(sorot()).toEqual([]);
    expect(explorer()).toBeDisabled();
  });

  it("ru7_halaman_yang_gagal_tidak_membiarkan_pilihan_menunggu_selamanya", async () => {
    await bukaBanyak();
    tahan();
    fireEvent.keyDown(tabel(), { key: "End" });
    await tolak(antrean[0]);
    expect(bawah()).toHaveTextContent("Tidak ada yang dipilih");
    // Memilih baris itu lagi meminta halamannya lagi.
    fireEvent.keyDown(tabel(), { key: "End" });
    expect(antrean.map((q) => q.a.offset)).toEqual([1000]);
    await beres();
    sepakat("f0999");
  });

  it("r8_folder_hilang_dan_akar_gagal_tidak_mencampur_baris_dua_folder", async () => {
    await bukaBanyak();
    tahan();
    fireEvent.click(petak(/^Gudang,/));
    fireEvent.keyDown(tabel(), { key: "End" });
    // Halaman menunggu selagi tampilan baru dimuat.
    expect(antrean.map((q) => q.a.offset)).toEqual([undefined]);
    await tolak(antrean[0], "node_tidak_ada");
    await tolak(antrean.find((q) => q.a.node === null && q.a.offset === undefined)!);
    // Tampilan lama (akar) tetap, dan halamannya diminta untuk akar.
    for (const q of antrean) expect(q.a.node).toBeNull();
    await beres();
    fireEvent.keyDown(tabel(), { key: "End" });
    await beres();
    expect(tabel().textContent).not.toContain("isi-");
  });

  it("r12_sesudah_lainnya_tidak_ada_baris_tersorot_dan_enter_tidak_berbuat_apa_apa", async () => {
    await bukaBanyak();
    act(() => petak(/^raksasa\.bin,/).focus());
    fireEvent.click(petak(/^raksasa\.bin,/));
    fireEvent.keyDown(petak(/^raksasa\.bin,/), { key: "End" }); // ke petak Lainnya tanpa membukanya
    expect(bawah()).toHaveTextContent("Lainnya dipilih");
    expect(sorot()).toEqual([]);
    expect(tabel()).not.toHaveAttribute("aria-activedescendant");
    const sebelum = dipanggil("view_children").length;
    fireEvent.keyDown(tabel(), { key: "Enter" });
    expect(dipanggil("view_children").length).toBe(sebelum);
    expect(explorer()).toBeDisabled();
  });

  it("r8_item_yang_hilang_saat_dimuat_ulang_membuat_pilihan_kosong", async () => {
    await bukaBanyak();
    fireEvent.click(baris("Gudang"));
    timpa.view_children = (a) => balas(a, BANYAK.filter((c) => c.name !== "Gudang"));
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await waitFor(() => expect(bawah()).toHaveTextContent("Tidak ada yang dipilih"));
    expect(sorot()).toEqual([]);
    expect(explorer()).toBeDisabled();
  });

  it("r12_sasaran_aksi_adalah_item_dengan_path_lengkap_atau_null", async () => {
    await bukaBanyak();
    fireEvent.click(baris("Gudang"));
    expect(sasaranPilihan()).toMatchObject({ path: "C:\\Gudang", item: { name: "Gudang" } });
    tahan();
    fireEvent.keyDown(tabel(), { key: "End" });
    expect(sasaranPilihan()).toBeNull();
  });

  const kosong = () => {
    expect(bawah()).toHaveTextContent("Tidak ada yang dipilih");
    expect(sorot()).toEqual([]);
    expect(explorer()).toBeDisabled();
    expect(sasaranPilihan()).toBeNull();
  };
  /** Daftar pindaian memberi tahu bahwa pohonnya sudah diganti. */
  const kabarVersi = (versi: number) => act(async () => usePindai.setState((s) => ({ scans: [pindaian("C:\\", { versi })], revisi: s.revisi + 1 })));
  const muatUlang = () => act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));

  it("r8_dua_versi_beruntun_sebelum_jawaban_tidak_memilih_apa_pun", async () => {
    await bukaBanyak();
    tahan();
    await kabarVersi(2);
    await kabarVersi(3);
    await act(async () => antrean.at(-1)!.t.selesai(jawab(antrean.at(-1)!.a, BANYAK, 3)));
    kosong();
  });

  it("r8_folder_ditolak_lalu_versi_baru_sebelum_akar_datang_tidak_memilih_apa_pun", async () => {
    await bukaBanyak();
    tahan();
    fireEvent.click(petak(/^Gudang,/));
    await tolak(antrean[0], "pohon_berganti");
    await kabarVersi(2);
    await act(async () => antrean.at(-1)!.t.selesai(jawab(antrean.at(-1)!.a, BANYAK, 2)));
    kosong();
  });

  it("r8_muatan_pertama_dan_masuk_folder_tidak_memilih_apa_pun_dan_panah_pertama_memilih_baris_pertama", async () => {
    await bukaBanyak();
    kosong();
    // Kursor tabel folder lama tidak terbawa ke folder baru.
    fireEvent.click(baris("f0005"));
    act(() => tabel().focus());
    fireEvent.doubleClick(baris("Gudang"));
    await waitFor(() => expect(remah()).toHaveTextContent("Gudang"));
    kosong();
    expect(document.activeElement).toBe(tabel());
    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    sepakat("isi-000");
    // Naik tetap menandai folder asal.
    tekan("Backspace");
    await waitFor(() => expect(bawah()).toHaveTextContent("Gudang dipilih"));
    sepakat("Gudang");
  });

  it("r8_panah_pertama_di_peta_memilih_petak_yang_difokus", async () => {
    await buka();
    act(() => petak(/^Proyek Aurora,/).focus());
    fireEvent.click(petak(/^Proyek Aurora,/));
    await waitFor(() => expect(document.activeElement).toBe(petak(/^Sketsa,/)));
    expect(bawah()).toHaveTextContent("Tidak ada yang dipilih");
    fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
    expect(bawah()).toHaveTextContent("Sketsa dipilih");
    expect(baris("Sketsa")).toHaveAttribute("aria-selected", "true");
  });

  it("r8_ganti_hasil_pindaian_tidak_memilih_apa_pun_dan_fokus_tetap_di_tampilan", async () => {
    scans = [pindaian("C:\\"), pindaian("D:\\Contoh", { waktu: 1 })];
    await bukaBanyak();
    fireEvent.click(baris("Gudang"));
    const pilihan = screen.getByRole("combobox", { name: "Hasil pindaian" });
    act(() => pilihan.focus());
    fireEvent.change(pilihan, { target: { value: "D:\\Contoh" } });
    await waitFor(() => expect(remah()).toHaveTextContent("D:\\Contoh"));
    kosong();
    await waitFor(() => expect(petaEl().contains(document.activeElement)).toBe(true));
    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(bawah()).toHaveTextContent("raksasa.bin dipilih");
  });

  it("r8_folder_yang_tampil_hilang_dan_akar_gagal_tidak_menyisakan_pilihan", async () => {
    await bukaBanyak();
    fireEvent.click(petak(/^Gudang,/));
    await waitFor(() => expect(remah()).toHaveTextContent("Gudang"));
    fireEvent.click(baris("isi-001"));
    tahan();
    await muatUlang();
    await tolak(antrean[0], "node_tidak_ada");
    await tolak(antrean[0]);
    expect(sasaranPilihan()).toBeNull();
    expect(screen.queryByText(/isi-001/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    await beres();
    kosong();
    expect(petaEl().contains(document.activeElement)).toBe(true);
  });

  it("r8_folder_lain_hilang_dan_akar_gagal_mengosongkan_pilihan_dan_mematikan_aksi", async () => {
    await bukaBanyak();
    fireEvent.click(baris("Gudang"));
    tahan();
    fireEvent.doubleClick(baris("Gudang"));
    await tolak(antrean[0], "node_tidak_ada");
    await tolak(antrean[0]);
    kosong();
    // Daftar ini terbukti usang: memilih boleh, bertindak belum.
    fireEvent.click(baris("raksasa.bin"));
    expect(bawah()).toHaveTextContent("raksasa.bin dipilih");
    expect(bawah()).toHaveTextContent("Daftar ini belum diperbarui.");
    expect(explorer()).toBeDisabled();
    expect(sasaranPilihan()).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    await beres();
    sepakat("raksasa.bin");
  });

  it("r12_selagi_dimuat_ulang_tidak_ada_sasaran_tetapi_bilah_tidak_berkedip", async () => {
    await bukaBanyak();
    fireEvent.click(baris("Gudang"));
    tahan();
    // Sejak daftar pindaian dibaca ulang, baris yang tampil mungkin sudah usang.
    const daftar = tunda<ScanInfo[]>();
    timpa.list_scans = () => daftar.janji;
    act(() => void usePindai.getState().muat());
    const mati = () => {
      expect(sasaranPilihan()).toBeNull();
      expect(explorer()).toBeDisabled();
      expect(explorer()).toHaveClass("disabled:delay-300");
      expect(bawah()).toHaveTextContent("Gudang dipilih");
      expect(sorot()).toHaveLength(1);
    };
    mati();
    await act(async () => daftar.selesai([pindaian("C:\\")]));
    mati();
    // Muat ulang gagal: barisnya tetap mungkin usang.
    await tolak(antrean[0]);
    expect(sasaranPilihan()).toBeNull();
    expect(explorer()).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    await beres();
    sepakat("Gudang");
    expect(explorer()).not.toHaveClass("disabled:delay-300");
  });

  it("r12_daftar_pindaian_yang_gagal_dibaca_tetap_memuat_ulang_tampilan", async () => {
    await bukaBanyak();
    fireEvent.click(baris("Gudang"));
    timpa.list_scans = () => {
      throw { kode: "gagal", pesan: "x" };
    };
    timpa.view_children = (a) => balas(a, BANYAK.filter((c) => c.name !== "Gudang"));
    await act(async () => usePindai.getState().muat());
    await waitFor(kosong);
  });

  it("r12_pindaian_hilang_dan_daftar_gagal_dibaca_tidak_berputar_tanpa_henti", async () => {
    await bukaBanyak();
    timpa.list_scans = () => {
      throw { kode: "gagal", pesan: "x" };
    };
    let kali = 0;
    timpa.view_children = () => {
      if (++kali > 10) return tunda().janji; // supaya putaran tanpa henti gagal, bukan menggantung
      throw { kode: "tidak_ada_pindaian", pesan: "x" };
    };
    await act(async () => usePindai.getState().muat());
    await act(async () => void (await new Promise((r) => setTimeout(r, 100))));
    expect(kali).toBeLessThan(3);
    expect(sasaranPilihan()).toBeNull();
  });

  it("r12_halaman_dari_pohon_lain_mengosongkan_pilihan", async () => {
    await bukaBanyak();
    tahan();
    fireEvent.keyDown(tabel(), { key: "End" });
    fireEvent.click(petak(/^raksasa\.bin,/));
    await act(async () => antrean.shift()!.t.selesai(jawab({ root: "C:\\", node: null, sort: "size", desc: true, offset: 1000, limit: 200 }, BANYAK, 2)));
    kosong();
    await tolak(antrean.at(-1)!);
    kosong();
  });

  it("ru7_halaman_sesudah_isi_folder_berkurang_memuat_ulang_dan_tidak_menunggu_selamanya", async () => {
    await bukaBanyak();
    tahan();
    fireEvent.keyDown(tabel(), { key: "End" });
    const sisa = BANYAK.filter((c) => c.name !== "Gudang");
    await lepas(antrean[0], sisa); // baris terakhir yang dituju tidak ada lagi
    expect(sasaranPilihan()).toBeNull();
    for (let i = 0; antrean.length > 0 && i < 20; i++) await lepas(antrean[0], sisa);
    kosong();
    expect(tabel()).toHaveAttribute("aria-rowcount", String(sisa.length + 1));
  });

  it("r10_end_sesudah_kepala_kolom_selagi_urutan_dimuat_tidak_memilih_baris_dari_urutan_baru", async () => {
    await bukaBanyak();
    tahan();
    fireEvent.click(kepala("Nama"));
    fireEvent.keyDown(tabel(), { key: "End" });
    expect(bawah()).toHaveTextContent("Memuat baris");
    await beres();
    kosong();
  });

  it("r7_lainnya_selagi_pindah_folder_tidak_memindahkan_fokus_ke_tabel", async () => {
    await bukaBanyak();
    act(() => petak(/^Gudang,/).focus());
    tahan();
    fireEvent.click(petak(/^Gudang,/));
    fireEvent.click(petak(/^Lainnya/));
    await beres();
    kosong();
    expect(petaEl().contains(document.activeElement)).toBe(true);
  });

  /**
   * Langkah acak terhadap model kecil di test ini: `harap` adalah pilihan terakhir pengguna, dihitung dari tindakannya
   * dan dari nasib jawaban, tanpa membaca store layar. Tampilan hanya boleh kosong pada kasus yang ditulis di model.
   */
  it("r8_langkah_acak_pilihan_selalu_yang_terakhir_dipilih_pengguna", async () => {
    const LANGKAH = Number(import.meta.env.VITE_LANGKAH ?? 250);
    // Kueri DOM langsung: kueri peran terlalu lambat untuk ratusan langkah.
    const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
    const bagian = () => $("section");
    const tabel = () => $('[role="grid"]')!;
    const petak = () => [...document.querySelectorAll<HTMLElement>('[aria-label="Peta folder"] button')];
    const label = (b: Element) => b.getAttribute("aria-label")!.split(",")[0];
    const sorot = () => [...tabel().querySelectorAll<HTMLElement>('[role="row"][aria-selected="true"]')];
    const nomor = (r: Element) => Number(r.getAttribute("aria-rowindex"));
    const namaBaris = (r: Element) => r.querySelector("[title]:not(.rounded-full)")?.getAttribute("title") ?? null;
    const tombol = (akar: Element | null, teks: string) => [...(akar?.querySelectorAll("button") ?? [])].find((b) => b.textContent!.trim() === teks);
    const folder = () => $('nav [aria-current="location"]')!.getAttribute("title")!;
    const sibuk = () => bagian()?.getAttribute("aria-busy") === "true";
    const teks = () => $("footer")!.textContent!;
    const MEMUAT = "(memuat)";
    const tampil = () => (teks().startsWith("Tidak ada yang dipilih") ? null : teks().startsWith("Memuat baris") ? MEMUAT : /^(.*?) dipilih/.exec(teks())![1]);

    let benih = Number(import.meta.env.VITE_BENIH ?? 20261225);
    const acak = (n: number) => {
      benih = (Math.imul(benih, 1664525) + 1013904223) >>> 0;
      return Math.floor((benih / 2 ** 32) * n);
    };
    const salah = <T,>(x: T[]): T => x[acak(x.length)];
    const jejak: string[] = [];
    const info = (m: string) => `${m}\n${jejak.slice(-14).join("\n")}`;

    // --- Backend: pohon yang bisa diganti, item dan folder yang bisa hilang ---
    let versi = 1;
    let versiDaftar = 1;
    let hilang = new Set<string>();
    const isi = (node: unknown) => isiNode(node).filter((c) => !hilang.has(c.name));
    const nasib = (a: Record<string, unknown>) => (a.node !== null && a.versi !== versi ? "pohon_berganti" : a.node === 7 && hilang.has("Gudang") ? "node_tidak_ada" : "ok");

    // --- Model ---
    type Harap = { j: "kosong" } | { j: "lainnya" } | { j: "item"; nama: string } | { j: "posisi"; baris: number };
    let harap = { j: "kosong" } as Harap;
    /** Pindah folder yang ditunggu; `asal` = folder yang dipilih bila naik dan pengguna tidak memilih yang lain. */
    let nav: { asal: string | null } | null = null;
    let keKecil = false;
    let usang = false;
    /** Tampilan baru dan belum ada baris yang dipilih: panah pertama memilih baris pertama. */
    let segar = true;
    let versiTampil: number | null = 1;
    let gen = 0;
    /** Halaman yang ditunggu pilihan ini gagal: satu-satunya galat yang boleh mengosongkannya. */
    let halamanGagal = false;
    let utama: Tertunda | null = null;
    const tanda = new Map<Tertunda, number>();
    const memilih = (h: Harap) => {
      harap = h;
      if (nav) nav.asal = null;
      keKecil = false;
      if (h.j === "item" || h.j === "posisi") segar = false;
    };
    const posisiGugur = () => harap.j === "posisi" && memilih({ j: "kosong" });

    function periksa() {
      for (const q of antrean) {
        if (tanda.has(q)) continue;
        tanda.set(q, gen);
        if (q.a.offset === undefined && (sibuk() || !bagian())) utama = q;
      }
      if (!bagian()) return expect(sasaranPilihan(), info("tanpa tampilan tidak ada sasaran")).toBeNull();
      const n = tampil();
      const s = sorot();
      const h: Harap = harap;
      if (h.j === "posisi") {
        if (n === null && halamanGagal) harap = { j: "kosong" };
        else {
          expect(n, info("posisi yang dituju tidak boleh kosong")).not.toBeNull();
          expect(s.map(nomor), info("baris yang dituju")).toEqual([h.baris]);
          if (n !== MEMUAT) harap = { j: "item", nama: n! };
        }
      } else if (h.j === "item") {
        const ada = isi(folder() === "C:\\" ? null : 7).some((c) => c.name === h.nama);
        if (n === null && (!ada || halamanGagal)) harap = { j: "kosong" };
        else if (n === MEMUAT) expect(antrean.some((q) => q.a.pilih === h.nama), info(`${h.nama} harus sedang dicari`)).toBe(true);
        else expect(n, info("pilihan terakhir pengguna")).toBe(h.nama);
      } else expect(n, info("pilihan terakhir pengguna")).toBe(h.j === "lainnya" ? "Lainnya" : null);
      halamanGagal = false;

      const item = n !== null && n !== MEMUAT && harap.j === "item" ? n : null;
      if (item) expect(s.map(namaBaris), info("sorot vs bilah")).toEqual([item]);
      else if (harap.j !== "posisi") expect(s, info("tidak ada baris yang boleh tersorot")).toEqual([]);
      const aktif = item !== null && !sibuk() && !usang;
      const path = `${folder().replace(/\\$/, "")}\\${item}`;
      expect(sasaranPilihan()?.path ?? null, info("sasaran")).toBe(aktif ? path : null);
      expect((tombol($("footer"), "Buka di Explorer") as HTMLButtonElement).disabled, info("tombol aksi")).toBe(!aktif);
      if (antrean.length === 0) expect(n, info("masih memuat sesudah tenang")).not.toBe(MEMUAT);
    }

    async function jawabSatu(q: Tertunda, gagal: boolean) {
      const n = gagal ? "gagal" : nasib(q.a);
      const adaTampilan = bagian() !== null;
      const menunggu = adaTampilan && tampil() === MEMUAT;
      const barisTotal = adaTampilan ? Number(tabel().getAttribute("aria-rowcount")) - 1 : 0;
      const layar = adaTampilan ? (folder() === "C:\\" ? null : 7) : undefined;
      jejak.push(`jawab ${q === utama ? "utama" : "halaman"} ${q.a.node}/${q.a.sort}/${q.a.offset ?? "-"}/${q.a.pilih ?? "-"}: ${n}`);
      antrean = antrean.filter((x) => x !== q);
      await act(async () => (n === "ok" ? q.t.selesai(jawab(q.a, isi(q.a.node), versi)) : q.t.gagal({ kode: n, pesan: n })));
      if (q === utama) {
        utama = null;
        if (n === "ok") {
          if (nav) harap = nav.asal ? { j: "item", nama: nav.asal } : { j: "kosong" };
          else if (versiTampil !== versi) harap = { j: "kosong" };
          else if (keKecil) harap = { j: "posisi", baris: susunTampilan(isi(q.a.node), { sort: "size", desc: true }).peta.filter((c) => c.id !== null).length + 2 };
          else if (harap.j === "posisi") harap = { j: "kosong" };
          if (versiTampil !== versi || (layar !== q.a.node && !(layar === null && q.a.node === 1))) segar = true;
          if (harap.j === "item" || harap.j === "posisi") segar = false;
          gen++;
          versiTampil = versi;
          usang = false;
          nav = null;
          keKecil = false;
        } else if (n === "gagal") {
          nav = null;
          keKecil = false;
          halamanGagal = usang && menunggu;
        } else {
          harap = { j: "kosong" };
          nav = { asal: null };
          keKecil = false;
          usang = true;
          if (n === "pohon_berganti" || q.a.node === layar) gen++;
        }
      } else if (tanda.get(q) === gen && adaTampilan && (q.a.offset !== undefined || (menunggu && harap.j === "item" && q.a.pilih === harap.nama))) {
        if (n === "gagal") halamanGagal = menunggu;
        else if (n !== "ok" || versi !== versiTampil) {
          harap = { j: "kosong" };
          usang = true;
        } else if (isi(q.a.node).length !== barisTotal) {
          // Isi folder berubah sejak dibaca: posisi tidak berarti lagi, item tetap menurut namanya.
          if (harap.j === "posisi") harap = { j: "kosong" };
          usang = true;
        }
      }
    }

    async function kabar() {
      jejak.push(`daftar pindaian: versi ${versi}`);
      versiDaftar = versi;
      harap = { j: "kosong" };
      nav = { asal: null };
      keKecil = false;
      usang = false;
      versiTampil = null;
      gen++;
      await kabarVersi(versi);
    }
    const pindaiDiBackend = () => {
      versi++;
      hilang = new Set();
      jejak.push(`backend: pohon versi ${versi}`);
    };

    function langkahTampilan(k: number, paksa?: string) {
      if (k < 3) {
        const r = salah([...tabel().querySelectorAll('[role="row"]')].filter((x) => nomor(x) > 1 && namaBaris(x) !== null));
        if (!r) return;
        jejak.push(`klik ${namaBaris(r)}`);
        memilih({ j: "item", nama: namaBaris(r)! });
        fireEvent.click(r);
      } else if (k < 6) {
        const b = petak().find((x) => label(x) === paksa) ?? salah(petak());
        const l = label(b);
        jejak.push(`petak ${l}`);
        if (l === "Gudang") {
          posisiGugur();
          keKecil = false;
          nav = { asal: null };
        } else if (l !== "Lainnya") memilih({ j: "item", nama: l });
        else if (!sibuk() && tabel().querySelector('[aria-sort="descending"]')?.textContent === "Ukuran") memilih({ j: "posisi", baris: petak().length + 1 });
        else {
          memilih({ j: "lainnya" });
          keKecil = nav === null;
        }
        fireEvent.click(b);
      } else if (k < 8) {
        const semua = petak();
        const b = semua.find((x) => x.tabIndex === 0)!;
        const kunci = salah(["End", "Home", "ArrowRight", "ArrowDown"]);
        const tanpa = !semua.some((x) => x.getAttribute("aria-pressed") === "true");
        fireEvent.keyDown(b, { key: kunci });
        const l = label(document.activeElement!);
        jejak.push(`peta ${kunci} -> ${l}`);
        if (kunci === "Home" || kunci === "End") expect(l).toBe(label(semua.at(kunci === "Home" ? 0 : -1)!));
        else if (tanpa) expect(l, info("panah pertama di peta")).toBe(label(b));
        memilih(l === "Lainnya" ? { j: "lainnya" } : { j: "item", nama: l });
      } else if (k < 11) {
        const n = salah(["Nama", "Ukuran", "Diubah"]);
        jejak.push(`urut ${n}`);
        posisiGugur();
        keKecil = false;
        fireEvent.click(tombol(tabel(), n)!);
      } else if (k < 14) {
        const kunci = paksa ?? salah(["End", "Home", "ArrowDown", "PageDown"]);
        const lama = sorot()[0];
        const akhir = Number(tabel().getAttribute("aria-rowcount"));
        const tujuan = kunci === "End" ? akhir : kunci === "Home" ? 2 : kunci === "PageDown" ? null : lama ? Math.min(nomor(lama) + 1, akhir) : segar ? 2 : null;
        fireEvent.keyDown(tabel(), { key: kunci });
        jejak.push(`${kunci} -> ${tujuan}`);
        memilih({ j: "posisi", baris: tujuan ?? nomor(sorot()[0]) });
      } else if (folder() !== "C:\\") {
        jejak.push("Backspace");
        posisiGugur();
        keKecil = false;
        nav = { asal: "Gudang" };
        tekan("Backspace");
      }
    }

    async function laporan() {
      jejak.push("muat ulang sesudah laporan");
      if (bagian()) usang = true;
      await muatUlang();
      periksa();
    }
    async function tenang() {
      for (let i = 0; antrean.length > 0 && i < 50; i++) {
        await jawabSatu(antrean[0], false);
        periksa();
      }
    }

    timpa.view_children = (a) => balas(a);
    usePindai.setState({ scans: [pindaian("C:\\")], lihatRoot: "C:\\" });
    render(
      <Shell toolbar={null} sidebar={null}>
        <PetaDisk />
      </Shell>,
    );
    await screen.findByRole("group", { name: "Peta folder" });
    tahan();
    periksa();
    for (let langkah = 0; langkah < LANGKAH; langkah++) {
      const k = acak(34);
      const ulang = tombol(document.body, "Coba lagi");
      if (k < 15) {
        if (bagian()) langkahTampilan(k);
      } else if (k === 15) {
        const nama = harap.j === "item" ? harap.nama : salah(isi(null)).name;
        jejak.push(`backend: ${nama} hilang`);
        hilang.add(nama);
        if (acak(3)) {
          await laporan();
          if (acak(3)) await tenang();
        }
      } else if (k === 16) {
        jejak.push("backend: Gudang hilang");
        hilang.add("Gudang");
      } else if (k <= 18) await laporan();
      else if (k >= 31) {
        // Dua pilihan selagi urutan baru dimuat: baris yang belum dimuat, atau "Lainnya" lalu baris lain.
        if (bagian()) {
          langkahTampilan(8);
          periksa();
          if (acak(2)) langkahTampilan(11, "End");
          else {
            langkahTampilan(3, "Lainnya");
            periksa();
            langkahTampilan(0);
          }
          periksa();
          if (acak(3)) await tenang();
        }
      }
      else if (k === 19) {
        pindaiDiBackend();
        if (acak(2)) {
          await kabar();
          periksa();
          if (acak(2)) {
            pindaiDiBackend();
            await kabar();
          }
        }
      } else if (k === 20 && versiDaftar !== versi) await kabar();
      else if (k <= 22 && ulang) {
        jejak.push("Coba lagi");
        if (!bagian()) nav = { asal: null };
        fireEvent.click(ulang);
      } else if (antrean.length) await jawabSatu(salah(antrean), acak(9) === 0);
      periksa();
      if (langkah % 30 === 29) await tenang();
    }
  }, 60_000);
});
