import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Sidebar } from "../components/Sidebar";
import { driveFree, recycleText } from "../lib/drive";
import { StatusNotice } from "../components/StatusNotice";
import { useApp } from "../lib/store";
import { DRIVE_MATI, DRIVE_MEMERIKSA, DRIVE_RECYCLE_GAGAL, DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";

const semuaDrive = [DRIVE_SIAP, DRIVE_RECYCLE_GAGAL, DRIVE_TANPA_RECYCLE, DRIVE_MEMERIKSA, DRIVE_MATI];

beforeEach(() => {
  useApp.setState({ drives: semuaDrive, screen: "peta", status: null, statusError: null, historyCount: 4, toasts: [] });
});
afterEach(() => clearMocks());

const kartu = (root: string) => screen.getByRole("group", { name: new RegExp(`\\(${root[0]}:\\)`) });

describe("Sidebar", () => {
  it("r1_sidebar_menampilkan_setiap_drive_dengan_keadaannya", () => {
    render(<Sidebar />);
    // Siap: label, huruf, ruang kosong dari total (format Indonesia).
    const c = kartu("C:\\");
    expect(within(c).getByText("Lokal (C:)")).toBeInTheDocument();
    expect(c).toHaveTextContent("27,2 GB");
    expect(c).toHaveTextContent("kosong dari");
    expect(c).toHaveTextContent("270,0 GB");
    // Memeriksa dan tidak tersedia punya teks sendiri.
    expect(kartu("F:\\")).toHaveTextContent("Memeriksa");
    expect(kartu("G:\\")).toHaveTextContent("Tidak tersedia");
    // Drive removable memakai namanya.
    expect(within(kartu("E:\\")).getByText("Cadangan (E:)")).toBeInTheDocument();
  });

  it("ru5_r1_angka_tidak_diketahui_tidak_pernah_menjadi_nol", () => {
    render(<Sidebar />);
    for (const root of ["F:\\", "G:\\"]) {
      const teks = kartu(root).textContent ?? "";
      expect(teks).not.toMatch(/\b0\s?(B|KB|MB|GB|TB)\b/);
      expect(teks).not.toMatch(/\b0 item\b/);
      expect(within(kartu(root)).queryByRole("progressbar")).toBeNull();
    }
    expect(kartu("G:\\")).not.toHaveTextContent("kosong");
  });

  it("ru5_r31a_recycle_bin_gagal_dibaca_tampil_tidak_tersedia_bukan_nol", () => {
    render(<Sidebar />);
    const d = kartu("D:\\");
    expect(d).toHaveTextContent("Recycle Bin");
    expect(d).toHaveTextContent("Tidak tersedia");
    expect(d.textContent).not.toMatch(/\b0 B\b|\b0 item\b/);
    // Tidak ada tombol kosongkan bila isinya tidak diketahui: tidak ada angka untuk disebut di dialog.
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
      if (cmd === "list_drives") return semuaDrive;
      return null;
    });
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
    render(<Sidebar />);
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
    expect(panggilan.find(([c]) => c === "empty_recycle_bin")?.[1]).toEqual({ drive: "C:\\" });
    // Toast "dibebaskan" memakai angka ruang kosong yang diukur ulang.
    const toast = useApp.getState().toasts.slice(-1)[0];
    expect(toast.figure).toBe("2,3 GB");
    expect(toast.message).toMatch(/dibebaskan/);
  });

  it("r1_menu_analisis_dan_riwayat_dengan_aria_current", () => {
    render(<Sidebar />);
    expect(screen.getByRole("button", { name: /Peta Disk/ })).toHaveAttribute("aria-current", "page");
    fireEvent.click(screen.getByRole("button", { name: /Duplikat/ }));
    expect(useApp.getState().screen).toBe("duplikat");
    expect(screen.getByRole("button", { name: /Duplikat/ })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("button", { name: /Peta Disk/ })).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("button", { name: /Riwayat/ })).toHaveTextContent("4");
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

  it("r1_sebelum_drive_terbaca_menampilkan_memeriksa_bukan_daftar_kosong", () => {
    useApp.setState({ drives: null });
    render(<Sidebar />);
    expect(screen.getByText("Memeriksa drive…")).toBeInTheDocument();
  });

  it("r1_drive_gagal_dimuat_menampilkan_pesan_dan_tombol_coba_lagi", () => {
    useApp.setState({ drives: null, drivesError: { kode: "os", pesan: "Windows menolak." } });
    render(<Sidebar />);
    expect(screen.getByRole("alert")).toHaveTextContent("Windows menolak.");
    expect(screen.getByRole("button", { name: "Coba lagi" })).toBeInTheDocument();
  });
});

describe("drive (turunan)", () => {
  it("ru5_r1_drive_belum_siap_tidak_punya_angka_dan_recycle_gagal_tidak_nol", () => {
    expect(driveFree(DRIVE_MEMERIKSA)).toEqual({ free: "Tidak tersedia", total: "Tidak tersedia" });
    expect(driveFree(DRIVE_MATI)).toEqual({ free: "Tidak tersedia", total: "Tidak tersedia" });
    expect(recycleText(DRIVE_MATI)).toBeNull();
    expect(recycleText(DRIVE_RECYCLE_GAGAL)).toBe("Recycle Bin: Tidak tersedia");
  });
});

describe("StatusNotice", () => {
  it("r33_riwayat_tidak_tersedia_memunculkan_pemberitahuan_tetap_beserta_alasan", () => {
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: false, riwayat_pesan: "Folder data Lega tidak bisa ditulis." } });
    render(<StatusNotice />);
    const n = screen.getByRole("alert");
    expect(n).toHaveTextContent("Riwayat tidak tersedia");
    expect(n).toHaveTextContent("Folder data Lega tidak bisa ditulis.");
    expect(n).toHaveTextContent(/ditolak|tidak bisa/);
    expect(within(n).queryByRole("button")).toBeNull(); // tetap, tanpa tombol tutup
  });

  it("r33_riwayat_normal_tanpa_pemberitahuan_dan_alasan_kosong_tetap_dijelaskan", () => {
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: true, riwayat_pesan: null } });
    const { rerender } = render(<StatusNotice />);
    expect(screen.queryByRole("alert")).toBeNull();
    useApp.setState({ status: { versi: "0.1.0", riwayat_tersedia: false, riwayat_pesan: null } });
    rerender(<StatusNotice />);
    expect(screen.getByRole("alert")).toHaveTextContent("Alasan tidak tersedia");
  });

  it("r33_status_tidak_terbaca_juga_diberitahukan", () => {
    useApp.setState({ status: null, statusError: { kode: "gagal", pesan: "Tidak ada jawaban." } });
    render(<StatusNotice />);
    expect(screen.getByRole("alert")).toHaveTextContent("Tidak ada jawaban.");
  });
});
