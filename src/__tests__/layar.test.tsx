import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import App from "../App";
import { resetPeta } from "../screens/PetaDisk";
import { resetPindai, usePindai } from "../lib/scan";
import { formatLalu } from "../lib/format";
import { useApp } from "../lib/store";
import { auditKontras } from "../test/contrast";
import type { BigFile, Child, ChildrenView, DriveDto, OpReport, ScanInfo } from "../lib/types";
import { DRIVE_MATI, DRIVE_MEMERIKSA, DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";

const GB = 1024 ** 3;
const anak = (o: Partial<Child> & { id: number | null; name: string }): Child => ({
  is_dir: true, size: GB, files: 10, mtime: 1_797_000_000, category: "doc", share: 0.1, other_count: 0, link: false, unreadable: false, protected: false, ...o,
});

const AKAR: Child[] = [
  anak({ id: 2, name: "Proyek Aurora", size: 60 * GB, share: 0.6, category: "app", files: 412_380 }),
  anak({ id: 3, name: "Foto 📷 Zéta", size: 25 * GB, share: 0.25, category: "media" }),
  anak({ id: 4, name: "Sistem Contoh", size: 14 * GB, share: 0.14, protected: true, category: "lainnya" }),
  anak({ id: 5, name: "Terkunci Contoh", size: 0, files: 0, share: 0, unreadable: true }),
  anak({ id: 6, name: "Pintasan Contoh", size: 0, files: 0, share: 0, link: true }),
  anak({ id: null, name: "Lainnya", size: GB, share: 0.01, is_dir: false, other_count: 7, category: "lainnya" }),
];
const ISI: Record<number, Child[]> = {
  1: AKAR,
  2: [anak({ id: 20, name: "Sketsa", size: 40 * GB, share: 0.66 }), anak({ id: 21, name: "catatan.txt", is_dir: false, size: 20 * GB, share: 0.34, files: 1 })],
  3: [],
  20: [anak({ id: 200, name: "satu.bin", is_dir: false, size: 40 * GB, share: 1, files: 1 })],
};
const NAMA: Record<number, string> = { 1: "C:\\", 2: "Proyek Aurora", 3: "Foto 📷 Zéta", 20: "Sketsa" };
const INDUK: Record<number, number> = { 2: 1, 3: 1, 20: 2 };

function tampilan(root: string, node: number | null | undefined, items?: Child[]): ChildrenView {
  const id = node ?? 1;
  const crumbs: [number, string][] = [];
  for (let n: number | undefined = id; n !== undefined; n = INDUK[n]) crumbs.unshift([n, n === 1 ? root : NAMA[n]]);
  const isi = items ?? ISI[id] ?? [];
  return { root, crumbs, node: id, total: isi.reduce((a, c) => a + c.size, 0), unreadable: id === 1 ? 3 : 0, node_unreadable: false, items: isi, items_total: isi.length, terpotong: false };
}

const pindaian = (root: string, o: Partial<ScanInfo> = {}): ScanInfo => ({
  root, files: 412_380, bytes: 100 * GB, perlu_pindai_ulang: false, terluar: true, tidak_terbaca: 3, waktu: Math.floor(Date.now() / 1000) - 125, ...o,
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
        case "view_children": return tampilan(String(a.root), a.node as number | null);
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

const petaEl = () => screen.getByRole("group", { name: "Peta folder" });
const petak = (nama: RegExp) => within(petaEl()).getByRole("button", { name: nama });
const tabel = () => screen.getByRole("grid");
const baris = (nama: string) => within(tabel()).getAllByRole("row").find((r) => r.textContent?.includes(nama))!;
const remah = () => screen.getByRole("navigation", { name: "Lokasi folder" });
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

  it("r8_petak_dan_baris_terpilih_bergaris_tepi_tebal", async () => {
    await buka();
    expect(petak(/^Proyek Aurora,/)).toHaveClass("border-2", "border-text");
    expect(baris("Proyek Aurora")).toHaveClass("outline-2", "outline-text");
    expect(baris("Sistem Contoh")).not.toHaveClass("outline-2");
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

  it("r7_r9_r12_petak_menyebut_kategori_kunci_dan_lainnya_tidak_bisa_dimasuki", async () => {
    await buka();
    expect(petak(/^Proyek Aurora,/)).toHaveAccessibleName(expect.stringContaining("Aplikasi & cache"));
    expect(petak(/^Proyek Aurora,/).getAttribute("title")).toContain("Aplikasi & cache");
    expect(petak(/^Sistem Contoh,/).getAttribute("title")).toContain("File sistem, dilindungi");
    expect(within(petak(/^Sistem Contoh,/)).getByTitle("File sistem, dilindungi")).toBeInTheDocument();
    expect(within(baris("Sistem Contoh")).getByTitle("File sistem, dilindungi")).toBeInTheDocument();
    const legenda = screen.getByRole("list", { name: "Arti warna" });
    for (const k of ["Aplikasi & cache", "Dokumen", "Media", "Arsip & unduhan", "Kode & toolchain", "Lainnya"]) expect(legenda).toHaveTextContent(k);
    const n = dipanggil("view_children").length;
    fireEvent.click(petak(/^Lainnya/));
    expect(petak(/^Lainnya/)).toHaveAttribute("aria-pressed", "true");
    expect(dipanggil("view_children").length).toBe(n);
    expect(baris("Lainnya (7 item)")).toBeInTheDocument();
    expect(within(bawah()).getByRole("button", { name: /Buka di Explorer/ })).toBeDisabled();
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
    expect(dipanggil("unreadable_list")).toEqual([{ root: "C:\\", node: 1 }]);
  });

  it("r10_kolom_tabel_mengurutkan_lewat_backend_default_ukuran_terbesar", async () => {
    await buka();
    expect(dipanggil("view_children")[0]).toEqual({ root: "C:\\", node: null, sort: "size", desc: true });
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
    timpa.view_children = (a) => (a.node === 2 ? lambat.janji : tampilan("C:\\", a.node as number));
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
    timpa.view_children = () => tampilan("C:\\", 1, [anak({ id: 30, name: "kosong-a", size: 0, share: 0 }), anak({ id: 31, name: "kosong-b", size: 0, share: 0 })]);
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

  it("r38_file_terpilih_bisa_dibuka_di_explorer", async () => {
    await bukaBesar();
    fireEvent.click(baris("halaman.sys"));
    expect(bawah()).toHaveTextContent("halaman.sys dipilih");
    expect(bawah()).toHaveTextContent("File sistem, dilindungi");
    fireEvent.click(within(bawah()).getByRole("button", { name: /Buka di Explorer/ }));
    expect(dipanggil("reveal_path")).toEqual([{ path: "C:\\Contoh\\Sistem\\halaman.sys" }]);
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
