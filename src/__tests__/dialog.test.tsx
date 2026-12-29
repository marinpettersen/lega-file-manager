import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Button } from "../components/Button";

function Harness({ onConfirm, paths }: { onConfirm: () => void | Promise<void>; paths?: string[] }) {
  const [buka, setBuka] = useState(false);
  return (
    <>
      <button onClick={() => setBuka(true)}>Buka dialog</button>
      <ConfirmDialog
        open={buka}
        onClose={() => setBuka(false)}
        onConfirm={onConfirm}
        title="Pindahkan 3 file ke Recycle Bin?"
        confirmLabel="Pindahkan ke Recycle Bin"
        summary="Total 24,3 MB. File masih bisa dipulihkan dari Recycle Bin."
        paths={paths}
      />
    </>
  );
}

const dialog = () => screen.getByRole("alertdialog");
const konfirmasi = () => screen.getByRole("button", { name: /Pindahkan ke Recycle Bin/ });
const maju = (ms: number) => act(() => void vi.advanceTimersByTime(ms));

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date(2026, 11, 16, 10, 0, 0));
});
afterEach(() => {
  // Lepas tombol yang mungkin masih "tertahan" pada pelacak global antar test.
  fireEvent.keyUp(window, { key: "Enter" });
  vi.useRealTimers();
});

describe("ConfirmDialog", () => {
  it("r29_dialog_konfirmasi_alertdialog_dengan_tombol_merah_penuh_dan_ringkasan", () => {
    render(<Harness onConfirm={() => {}} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    const d = dialog();
    expect(d).toHaveAttribute("aria-modal", "true");
    expect(d).toHaveAccessibleName("Pindahkan 3 file ke Recycle Bin?");
    expect(d).toHaveAccessibleDescription(/Total 24,3 MB/);
    // Tombol merah penuh hanya ada di dialog (R-29).
    expect(konfirmasi().className).toMatch(/(^|\s)bg-neg(\s|$)/);
  });

  it("r28_daftar_path_maksimal_5_sisanya_dan_n_lainnya", () => {
    const paths = Array.from({ length: 1204 }, (_, i) => `D:\\Contoh\\Folder ${i}\\berkas é ${i}.txt`);
    render(<Harness onConfirm={() => {}} paths={paths} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    expect(screen.getAllByRole("listitem")).toHaveLength(5);
    expect(screen.getByText("dan 1.199 lainnya")).toBeInTheDocument();
  });

  it("r28_lima_path_tepat_tanpa_dan_lainnya", () => {
    render(<Harness onConfirm={() => {}} paths={["D:\\a", "D:\\b", "D:\\c", "D:\\d", "D:\\e"]} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    expect(screen.getAllByRole("listitem")).toHaveLength(5);
    expect(screen.queryByText(/lainnya/)).toBeNull();
  });

  it("r29_ru6_enter_di_luar_tombol_merah_yang_difokus_tidak_mengirim_apa_pun", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    maju(400);
    dialog().focus(); // seperti sesudah mengklik teks penjelasnya
    expect(fireEvent.keyDown(dialog(), { key: "Enter" })).toBe(false);
    await act(async () => {});
    expect(onConfirm).not.toHaveBeenCalled();
    expect(dialog()).toBeInTheDocument();
    // Pada tombol merah yang difokus, Enter dibiarkan menjadi klik bawaan.
    konfirmasi().focus();
    expect(fireEvent.keyDown(konfirmasi(), { key: "Enter" })).toBe(true);
  });

  it("ru6_enter_di_dialog_biasa_tetap_mengonfirmasi", async () => {
    const onConfirm = vi.fn();
    render(<ConfirmDialog open tone="primary" onClose={() => {}} onConfirm={onConfirm} title="Buka?" confirmLabel="Buka" />);
    maju(400);
    fireEvent.keyDown(dialog(), { key: "Enter" });
    await act(async () => {});
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("ru6_enter_tertahan_yang_membuka_dialog_tidak_pernah_mengonfirmasi", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    const pembuka = screen.getByText("Buka dialog");
    // Enter ditekan pada tombol pembuka dan terus ditahan: keydown pertama membuka dialog.
    fireEvent.keyDown(pembuka, { key: "Enter" });
    fireEvent.click(pembuka);
    // Pengulangan otomatis datang ke dalam dialog, lama sesudah dialog siap sekalipun.
    expect(fireEvent.keyDown(konfirmasi(), { key: "Enter", repeat: true })).toBe(false);
    maju(2000);
    expect(fireEvent.keyDown(konfirmasi(), { key: "Enter", repeat: true })).toBe(false);
    // Masih tertahan (belum ada keyup): keydown baru tanpa tanda repeat pun tidak boleh mengonfirmasi.
    expect(fireEvent.keyDown(konfirmasi(), { key: "Enter" })).toBe(false);
    await act(async () => {});
    expect(onConfirm).not.toHaveBeenCalled();
    // Sesudah dilepas dan jeda, penekanan baru yang disengaja bekerja.
    fireEvent.keyUp(dialog(), { key: "Enter" });
    maju(400);
    konfirmasi().focus();
    expect(fireEvent.keyDown(konfirmasi(), { key: "Enter" })).toBe(true);
  });

  it("ru6_enter_sesaat_setelah_dialog_terbuka_diabaikan", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    fireEvent.click(screen.getByText("Buka dialog")); // dibuka dengan klik
    maju(50);
    expect(fireEvent.keyDown(konfirmasi(), { key: "Enter" })).toBe(false);
    await act(async () => {});
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("ru6_enter_berulang_pada_tombol_konfirmasi_tidak_mengklik_lagi", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    maju(400);
    const ok = fireEvent.keyDown(konfirmasi(), { key: "Enter", repeat: true });
    expect(ok).toBe(false); // dibatalkan: tidak jadi klik bawaan
  });

  it("dialog_konfirmasi_tidak_bisa_terkirim_dua_kali", async () => {
    let selesai: () => void = () => {};
    const onConfirm = vi.fn(() => new Promise<void>((r) => (selesai = r)));
    render(<Harness onConfirm={onConfirm} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    maju(400);
    fireEvent.click(konfirmasi());
    fireEvent.click(konfirmasi());
    fireEvent.keyDown(dialog(), { key: "Enter" });
    maju(400);
    fireEvent.keyDown(dialog(), { key: "Enter" });
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(konfirmasi()).toBeDisabled();
    expect(konfirmasi()).toHaveAttribute("aria-busy", "true");
    // Selama berjalan, Esc dan Batal tidak menutup (operasi tidak bisa ditarik dari sini).
    fireEvent.keyDown(dialog(), { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).not.toBeNull();
    await act(async () => selesai());
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("dialog_dua_klik_dalam_satu_tick_tetap_satu_konfirmasi", () => {
    const onConfirm = vi.fn(() => new Promise<void>(() => {}));
    render(<Harness onConfirm={onConfirm} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    maju(400);
    const tombol = konfirmasi();
    act(() => {
      tombol.click();
      tombol.click();
    });
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("dialog_gagal_menampilkan_galat_dan_boleh_dicoba_lagi", async () => {
    const onConfirm = vi.fn().mockRejectedValueOnce({ kode: "terlindungi", pesan: "Area terlindungi." }).mockResolvedValueOnce(undefined);
    render(<Harness onConfirm={onConfirm} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    maju(400);
    await act(async () => void fireEvent.click(konfirmasi()));
    expect(screen.getByRole("alert")).toHaveTextContent("Area terlindungi.");
    expect(konfirmasi()).not.toBeDisabled();
    await act(async () => void fireEvent.click(konfirmasi()));
    expect(onConfirm).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("ru6_esc_membatalkan_dan_fokus_kembali_ke_pembuka", () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    const pembuka = screen.getByText("Buka dialog");
    pembuka.focus();
    fireEvent.click(pembuka);
    expect(dialog().contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(dialog(), { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(document.activeElement).toBe(pembuka);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("ru6_fokus_terjebak_di_dalam_dialog", () => {
    render(<Harness onConfirm={() => {}} />);
    fireEvent.click(screen.getByText("Buka dialog"));
    const batal = screen.getByRole("button", { name: /Batal/ });
    const ok = konfirmasi();
    ok.focus();
    fireEvent.keyDown(ok, { key: "Tab" });
    expect(document.activeElement).toBe(batal); // dari tombol terakhir ke yang pertama
    fireEvent.keyDown(batal, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(ok);
    // Fokus yang lolos keluar ditarik kembali.
    screen.getByText("Buka dialog").focus();
    expect(dialog().contains(document.activeElement)).toBe(true);
  });

  it("r29_tombol_danger_di_luar_dialog_menjadi_garis_merah", () => {
    render(<Button kind="danger">Pindahkan ke Recycle Bin</Button>);
    const b = screen.getByRole("button");
    expect(b.className).not.toMatch(/(^|\s)bg-neg(\s|$)/);
    expect(b.className).toMatch(/border-neg/);
  });
});
