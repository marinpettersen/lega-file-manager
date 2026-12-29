import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Sidebar } from "../components/Sidebar";
import { DialogOperasi } from "../components/DialogOperasi";
import { StatusNotice } from "../components/StatusNotice";
import { AppToolbar } from "../components/AppToolbar";
import { driveFree, recycleText } from "../lib/drive";
import { useApp } from "../lib/store";
import { DRIVE_MATI, DRIVE_MEMERIKSA, DRIVE_RECYCLE_GAGAL, DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";

const semuaDrive = [DRIVE_SIAP, DRIVE_RECYCLE_GAGAL, DRIVE_TANPA_RECYCLE, DRIVE_MEMERIKSA, DRIVE_MATI];

beforeEach(() => {
  useApp.setState({ drives: semuaDrive, drivesError: null, selectedDrive: null, screen: "peta", status: null, statusError: null, historyCount: 4, toasts: [], scanRequest: null });
});
afterEach(() => clearMocks());

const utama = (root: string) => within(kartu(root)).getAllByRole("button")[0];
const kartu = (root: string) => screen.getByRole("group", { name: new RegExp(`\\(${root[0]}:\\)`) });

describe("Sidebar", () => {
  it("r1_sidebar_menampilkan_setiap_drive_dengan_keadaannya", () => {
    render(<Sidebar />);
    const c = kartu("C:\\");
    expect(within(c).getByText("Lokal (C:)")).toBeInTheDocument();
    expect(c).toHaveTextContent("27,2 GB");
    expect(c).toHaveTextContent("kosong dari");
    expect(c).toHaveTextContent("270 GB");
    expect(c).not.toHaveTextContent("270,0 GB");
    expect(kartu("F:\\")).toHaveTextContent("Memeriksa");
    expect(kartu("G:\\")).toHaveTextContent("Tidak tersedia");
    expect(within(kartu("E:\\")).getByText("Cadangan (E:)")).toBeInTheDocument();
    // Jenis dan filesystem (R-1) ada di tooltip kartu.
    expect(c).toHaveAttribute("title", "Lokal · NTFS");
    expect(kartu("E:\\")).toHaveAttribute("title", "Removable · exFAT");
  });

  it("ru5_angka_tidak_diketahui_tidak_pernah_menjadi_nol", () => {
    render(<Sidebar />);
    for (const root of ["F:\\", "G:\\"]) {
      const teks = kartu(root).textContent ?? "";
      expect(teks).not.toMatch(/\b0\s?(B|KB|MB|GB|TB)\b/);
      expect(teks).not.toMatch(/\b0 item\b/);
      expect(within(kartu(root)).queryByRole("progressbar")).toBeNull();
    }
    expect(kartu("G:\\")).not.toHaveTextContent("kosong");
  });

  it("ru5_recycle_bin_gagal_dibaca_tampil_tidak_tersedia_bukan_nol", () => {
    render(<Sidebar />);
    const d = kartu("D:\\");
    expect(d).toHaveTextContent("Recycle Bin");
    expect(d).toHaveTextContent("Tidak tersedia");
    expect(d.textContent).not.toMatch(/\b0 B\b|\b0 item\b/);
    expect(within(d).queryByRole("button", { name: /Kosongkan/ })).toBeNull();
  });

  it("r31a_recycle_bin_menampilkan_ukuran_dan_jumlah_item_dan_drive_tanpa_recycle_ditandai", () => {
    render(<Sidebar />);
    expect(kartu("C:\\")).toHaveTextContent("Recycle Bin");
    expect(kartu("C:\\")).toHaveTextContent("2,3 GB");
    expect(kartu("C:\\")).toHaveTextContent("41 item");
    expect(kartu("E:\\")).toHaveTextContent("Tanpa Recycle Bin");
  });

  it("r31_r31a_kosongkan_recycle_bin_minta_konfirmasi_permanen_lalu_memanggil_backend", async () => {
    const panggilan: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      panggilan.push([cmd, args]);
      if (cmd === "empty_recycle_bin") return { freed: 2_500_000_000, bytes: 2_469_606_195, peringatan: null };
      if (cmd === "list_drives" || cmd === "refresh_drives") return semuaDrive;
      return null;
    });
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
    render(<><Sidebar /><DialogOperasi /></>);
    fireEvent.click(within(kartu("C:\\")).getByRole("button", { name: /Kosongkan Recycle Bin/ }));
    const d = screen.getByRole("alertdialog");
    expect(d).toHaveTextContent("permanen");
    expect(d).toHaveTextContent("2,3 GB");
    expect(d).toHaveTextContent("41 item");
    expect(d).toHaveTextContent("dihapus di luar Lega");
    expect(panggilan.find(([c]) => c === "empty_recycle_bin")).toBeUndefined();
    act(() => void vi.advanceTimersByTime(400));
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Kosongkan Recycle Bin" })));
    vi.useRealTimers();
    expect(panggilan.find(([c]) => c === "empty_recycle_bin")?.[1]).toEqual({ drive: "C:\\", volume: "vol-C", bytes: 2469606195, items: 41 });
    const toast = useApp.getState().toasts.slice(-1)[0];
    expect(toast.figure).toBe("2,3 GB");
    expect(toast.message).toBe("dibebaskan");
    expect(toast.action).toBeUndefined();
  });

  it("menu_analisis_dan_riwayat_dengan_aria_current", () => {
    render(<Sidebar />);
    expect(screen.getByRole("button", { name: /Peta Disk/ })).toHaveAttribute("aria-current", "page");
    fireEvent.click(screen.getByRole("button", { name: /Duplikat/ }));
    expect(useApp.getState().screen).toBe("duplikat");
    expect(screen.getByRole("button", { name: /Duplikat/ })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("button", { name: /Peta Disk/ })).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("button", { name: /Riwayat/ })).toHaveTextContent("4");
  });

  it("ru2_ru5_kedua_baris_kartu_memakai_plex_mono_untuk_angka_dan_ukuran", () => {
    render(<Sidebar />);
    const c = kartu("C:\\");
    for (const angka of ["27,2 GB", "270 GB", "2,3 GB", "41"]) expect(within(c).getByText(angka).className, angka).toMatch(/font-mono/);
    // Kata-kata di sekitarnya tetap Plex Sans.
    expect(within(c).getByText("kosong dari").className).not.toMatch(/font-mono/);
    expect(c.querySelector("p")!.textContent).toBe("Recycle Bin 2,3 GB · 41 item");
  });

  it("drive_hampir_penuh_diberi_teks_dan_bilah_netral_terkuat_tanpa_amber", () => {
    render(<Sidebar />);
    const c = kartu("C:\\"); // 10% kosong
    expect(c).toHaveTextContent("Hampir penuh");
    expect(within(c).getByRole("progressbar").firstElementChild!.className).toMatch(/\bbg-text\b/);
    expect(kartu("E:\\")).not.toHaveTextContent("Hampir penuh"); // 59% kosong
    expect(within(kartu("E:\\")).getByRole("progressbar").firstElementChild!.className).toMatch(/\bbg-sec\b/);
    expect(document.body.innerHTML).not.toMatch(/warn|amber/);
  });

  it("kosongkan_terbaca_sebagai_aksi_hapus_ikon_sampah_merah_teks_netral_bukan_merah_penuh", () => {
    render(<Sidebar />);
    const b = within(kartu("C:\\")).getByRole("button", { name: /Kosongkan Recycle Bin/ });
    expect(b.className).toMatch(/text-text/);
    expect(b.className).not.toMatch(/accent|bg-neg|text-neg/);
    const ikon = b.querySelector("svg.lucide-trash-2");
    expect(ikon).not.toBeNull();
    expect(ikon!.getAttribute("class")).toMatch(/text-neg/);
  });

  it("nav_utama_selalu_terlihat_hanya_daftar_drive_yang_menggulir", () => {
    render(<Sidebar />);
    // Daftar drive punya gulir sendiri; menu analisis dan Riwayat tidak berada di dalam wilayah yang menggulir.
    const daftarDrive = kartu("C:\\").closest(".overflow-y-auto");
    expect(daftarDrive).not.toBeNull();
    expect(daftarDrive!.className).toMatch(/min-h-0/);
    for (const nama of [/Peta Disk/, /File Besar/, /Duplikat/, /Rapikan/, /Riwayat/]) {
      expect(screen.getByRole("button", { name: nama }).closest(".overflow-y-auto")).toBeNull();
    }
    expect(screen.getByText("Cache & Sampah").closest(".overflow-y-auto")).toBeNull();
  });

  it("v02_cache_dan_sampah_redup_segera_dan_tidak_bisa_difokus", () => {
    render(<Sidebar />);
    const item = screen.getByText("Cache & Sampah").closest("[aria-disabled]") as HTMLElement;
    expect(item).not.toBeNull();
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveTextContent("Segera");
    expect(item.matches("button, a, [tabindex]")).toBe(false);
    expect(item.querySelector("button, a, [tabindex]")).toBeNull();
    fireEvent.click(item);
    expect(useApp.getState().screen).toBe("peta");
    expect(screen.queryByRole("button", { name: /Cache & Sampah/ })).toBeNull();
    expect(screen.queryByRole("link", { name: /Cache & Sampah/ })).toBeNull();
  });

  it("sebelum_drive_terbaca_menampilkan_memeriksa_bukan_daftar_kosong", () => {
    useApp.setState({ drives: null });
    render(<Sidebar />);
    expect(screen.getByText("Memeriksa drive…")).toBeInTheDocument();
  });

  it("drive_gagal_dimuat_menampilkan_pesan_dan_tombol_coba_lagi", () => {
    useApp.setState({ drives: null, drivesError: { kode: "os", pesan: "Windows menolak." } });
    render(<Sidebar />);
    expect(screen.getByRole("alert")).toHaveTextContent("Windows menolak.");
    expect(screen.getByRole("button", { name: "Coba lagi" })).toBeInTheDocument();
  });

  it("galat_memperbarui_drive_tampil_walau_daftar_lama_masih_ada", () => {
    useApp.setState({ drivesError: { kode: "os", pesan: "Windows menolak." } });
    render(<Sidebar />);
    expect(screen.getByRole("alert")).toHaveTextContent("Tidak bisa memperbarui daftar drive");
    expect(screen.getByRole("alert")).toHaveTextContent("Windows menolak.");
    expect(kartu("C:\\")).toBeInTheDocument(); // daftar lama tetap ada
  });

  it("drive_terpilih_sama_di_sisi_kiri_dan_toolbar_termasuk_saat_mulai", () => {
    render(<><AppToolbar /><Sidebar /></>);
    // Belum ada pilihan dan drive sudah terbaca: pilihan otomatis hanya sekali, ke drive siap pertama.
    act(() => useApp.getState().applyDrives(semuaDrive));
    expect(useApp.getState().selectedDrive).toBe("C:\\");
    expect((screen.getByLabelText("Drive yang dipindai") as HTMLSelectElement).value).toBe("C:\\");
    expect(utama("C:\\")).toHaveAttribute("aria-pressed", "true");
    expect(utama("D:\\")).toHaveAttribute("aria-pressed", "false");
    // Pengguna memilih D: kedua tempat ikut.
    fireEvent.click(utama("D:\\"));
    expect((screen.getByLabelText("Drive yang dipindai") as HTMLSelectElement).value).toBe("D:\\");
    expect(utama("D:\\")).toHaveAttribute("aria-pressed", "true");
    expect(utama("C:\\")).toHaveAttribute("aria-pressed", "false");
  });

  it("drive_terpilih_hilang_atau_tidak_tersedia_tidak_pernah_diganti_diam_diam_dan_pindai_mati", () => {
    render(<><AppToolbar /><Sidebar /></>);
    act(() => useApp.getState().applyDrives(semuaDrive));
    fireEvent.click(utama("D:\\"));
    const pilih = () => screen.getByLabelText("Drive yang dipindai") as HTMLSelectElement;
    const pindai = () => screen.getByRole("button", { name: "Pindai" });
    expect(pindai()).toBeEnabled();
    // D: menjadi tidak tersedia: tetap terpilih (sisi kiri dan toolbar), Pindai mati, tidak melompat ke C:.
    act(() => useApp.getState().applyDrives([DRIVE_SIAP, { ...DRIVE_RECYCLE_GAGAL, status: "tidak_tersedia", label: null, kind: null, fs: null, total: null, free: null, recycle: null }]));
    expect(useApp.getState().selectedDrive).toBe("D:\\");
    expect(pilih().value).toBe("D:\\");
    expect(pindai()).toBeDisabled();
    fireEvent.click(pindai());
    expect(useApp.getState().scanRequest).toBeNull();
    // D: dicabut sepenuhnya: pilihan tetap menyebut D: dan tidak ditemukan; tetap tidak berpindah.
    act(() => useApp.getState().applyDrives([DRIVE_SIAP]));
    expect(useApp.getState().selectedDrive).toBe("D:\\");
    expect(pilih().value).toBe("D:\\");
    expect(pilih().selectedOptions[0].textContent).toMatch(/D:.*tidak ditemukan/);
    expect(pindai()).toBeDisabled();
    // Drive kembali siap: Pindai hidup lagi untuk D: dan permintaan memakai D:.
    act(() => useApp.getState().applyDrives(semuaDrive));
    expect(pindai()).toBeEnabled();
    fireEvent.click(pindai());
    expect(useApp.getState().scanRequest?.path).toBe("D:\\");
  });

  it("v02_tepi_helper_drive", () => {
    expect(driveFree(DRIVE_MEMERIKSA)).toEqual({ free: "Tidak tersedia", total: "Tidak tersedia" });
    expect(driveFree(DRIVE_MATI)).toEqual({ free: "Tidak tersedia", total: "Tidak tersedia" });
    expect(recycleText(DRIVE_MATI)).toBeNull();
    expect(recycleText(DRIVE_RECYCLE_GAGAL)).toBe("Recycle Bin: Tidak tersedia");
  });

  it("ru5_drive_belum_siap_tidak_punya_angka_dan_recycle_gagal_tidak_nol", () => {
    expect(driveFree(DRIVE_MEMERIKSA)).toEqual({ free: "Tidak tersedia", total: "Tidak tersedia" });
    expect(recycleText(DRIVE_RECYCLE_GAGAL)).not.toMatch(/\b0\b/);
  });
});

describe("StatusNotice", () => {
  it("notice_riwayat_tidak_tersedia_memunculkan_pemberitahuan_tetap_beserta_alasan", () => {
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: false, riwayat_pesan: "Folder data Lega tidak bisa ditulis." } });
    render(<StatusNotice />);
    const n = screen.getByRole("alert");
    expect(n).toHaveTextContent("Riwayat tidak tersedia");
    expect(n).toHaveTextContent("Folder data Lega tidak bisa ditulis.");
    expect(n).toHaveTextContent(/ditolak|tidak bisa/);
    expect(within(n).queryByRole("button")).toBeNull();
  });

  it("notice_riwayat_normal_tanpa_pemberitahuan_dan_alasan_kosong_tetap_dijelaskan", () => {
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: true, riwayat_pesan: null } });
    const { rerender } = render(<StatusNotice />);
    expect(screen.queryByRole("alert")).toBeNull();
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: false, riwayat_pesan: null } });
    rerender(<StatusNotice />);
    expect(screen.getByRole("alert")).toHaveTextContent("Alasan tidak tersedia");
  });

  it("notice_status_tidak_terbaca_juga_diberitahukan_walau_status_lama_ada", () => {
    useApp.setState({ status: null, statusError: { kode: "gagal", pesan: "Tidak ada jawaban." } });
    const { rerender } = render(<StatusNotice />);
    expect(screen.getByRole("alert")).toHaveTextContent("Tidak ada jawaban.");
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: true, riwayat_pesan: null }, statusError: { kode: "gagal", pesan: "Tidak ada jawaban." } });
    rerender(<StatusNotice />);
    expect(screen.getByRole("alert")).toHaveTextContent("Tidak ada jawaban.");
  });
});
