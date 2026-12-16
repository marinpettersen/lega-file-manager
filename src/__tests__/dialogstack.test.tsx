import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { ConfirmDialog } from "../components/ConfirmDialog";

const maju = (ms: number) => act(() => void vi.advanceTimersByTime(ms));

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date(2026, 11, 16, 10, 0, 0));
});
afterEach(() => {
  fireEvent.keyUp(window, { key: "Enter" });
  vi.useRealTimers();
});

function pasangRoot() {
  const root = document.createElement("div");
  root.id = "root";
  document.body.appendChild(root);
  return root;
}

/** Dialog B terbuka dari dalam dialog A (bersarang di pohon React: kejadian keyboard menggelembung lewat portal). */
function Bersarang({ onA, onB }: { onA: () => void; onB: () => void }) {
  const [a, setA] = useState(false);
  const [b, setB] = useState(false);
  return (
    <>
      <button onClick={() => setA(true)}>Buka A</button>
      <ConfirmDialog open={a} onClose={() => setA(false)} onConfirm={onA} title="Dialog A" confirmLabel="Setuju A">
        <button onClick={() => setB(true)}>Buka B</button>
        <ConfirmDialog open={b} onClose={() => setB(false)} onConfirm={onB} title="Dialog B" confirmLabel="Setuju B" />
      </ConfirmDialog>
    </>
  );
}

const dialogA = () => screen.getByRole("alertdialog", { name: "Dialog A", hidden: true });
const dialogB = () => screen.getByRole("alertdialog", { name: "Dialog B" });

describe("Dialog bertumpuk", () => {
  it("ru6_hanya_dialog_teratas_menangani_esc_dan_enter_dan_fokus", async () => {
    const root = pasangRoot();
    const onA = vi.fn();
    const onB = vi.fn();
    render(<Bersarang onA={onA} onB={onB} />, { container: root });
    fireEvent.click(screen.getByText("Buka A"));
    maju(400);
    fireEvent.click(within(dialogA()).getByText("Buka B"));
    maju(400);
    expect(screen.getAllByRole("alertdialog", { hidden: true })).toHaveLength(2);
    // Enter di B hanya mengonfirmasi B, bukan A yang berada di bawahnya.
    fireEvent.keyDown(dialogB(), { key: "Enter" });
    await act(async () => {});
    expect(onB).toHaveBeenCalledTimes(1);
    expect(onA).not.toHaveBeenCalled();
    expect(screen.queryByRole("alertdialog", { name: "Dialog B" })).toBeNull(); // B tertutup, A tetap
    expect(dialogA()).toBeInTheDocument();
  });

  it("ru6_esc_menutup_hanya_dialog_teratas_dan_latar_inert_sampai_dialog_terakhir_tutup", () => {
    const root = pasangRoot();
    render(<Bersarang onA={() => {}} onB={() => {}} />, { container: root });
    const pembukaA = screen.getByText("Buka A");
    pembukaA.focus();
    fireEvent.click(pembukaA);
    maju(400);
    const pembukaB = within(dialogA()).getByText("Buka B");
    pembukaB.focus();
    fireEvent.click(pembukaB);
    expect(root).toHaveAttribute("inert");
    // A tidak bisa dijangkau selagi B terbuka.
    expect(dialogA().closest("[inert]")).not.toBeNull();
    expect(dialogB().closest("[inert]")).toBeNull();
    // Esc di B menutup B saja; A aktif lagi; latar masih inert; fokus kembali ke pembuka B di dalam A.
    fireEvent.keyDown(dialogB(), { key: "Escape" });
    expect(screen.queryByRole("alertdialog", { name: "Dialog B" })).toBeNull();
    expect(dialogA().closest("[inert]")).toBeNull();
    expect(root).toHaveAttribute("inert");
    expect(document.activeElement).toBe(pembukaB);
    // Esc di A menutup A; baru sekarang latar aktif lagi dan fokus kembali ke pembuka A.
    fireEvent.keyDown(dialogA(), { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(root).not.toHaveAttribute("inert");
    expect(document.activeElement).toBe(pembukaA);
  });

  it("ru6_fokus_terjebak_hanya_di_dialog_teratas", () => {
    render(<Bersarang onA={() => {}} onB={() => {}} />, { container: pasangRoot() });
    fireEvent.click(screen.getByText("Buka A"));
    maju(400);
    fireEvent.click(within(dialogA()).getByText("Buka B"));
    const tombolB = within(dialogB()).getAllByRole("button");
    tombolB[tombolB.length - 1].focus();
    fireEvent.keyDown(tombolB[tombolB.length - 1], { key: "Tab" });
    expect(dialogB().contains(document.activeElement)).toBe(true);
    // Fokus yang lari ke dialog A ditarik kembali ke B.
    within(dialogA()).getByText("Buka B").focus();
    expect(dialogB().contains(document.activeElement)).toBe(true);
  });

  it("ru6_dialog_bersebelahan_bukan_bersarang_juga_hanya_yang_teratas_menangani_tombol", async () => {
    const onA = vi.fn();
    const onB = vi.fn();
    function Dua() {
      const [a, setA] = useState(true);
      const [b, setB] = useState(false);
      return (
        <>
          <ConfirmDialog open={a} onClose={() => setA(false)} onConfirm={onA} title="Dialog A" confirmLabel="Setuju A" />
          <button onClick={() => setB(true)}>Buka B</button>
          <ConfirmDialog open={b} onClose={() => setB(false)} onConfirm={onB} title="Dialog B" confirmLabel="Setuju B" />
        </>
      );
    }
    render(<Dua />, { container: pasangRoot() });
    maju(400);
    act(() => void screen.getByText("Buka B", { selector: "button" }).click());
    maju(400);
    fireEvent.keyDown(dialogB(), { key: "Escape" });
    expect(screen.queryByRole("alertdialog", { name: "Dialog B" })).toBeNull();
    expect(onA).not.toHaveBeenCalled();
    expect(dialogA()).toBeInTheDocument();
  });
});

describe("ConfirmDialog permanen (R-31)", () => {
  it("r31_ringkasan_permanen_disusun_di_satu_tempat_dengan_ukuran_jumlah_dan_tidak_tersedia", () => {
    const { rerender } = render(
      <ConfirmDialog open onClose={() => {}} onConfirm={() => {}} title="Kosongkan Recycle Bin drive C:?" confirmLabel="Kosongkan Recycle Bin"
        permanent={{ scope: "Recycle Bin drive C:", size: 2_469_606_195, count: 41, extra: "Item yang dihapus di luar Lega ikut terhapus." }}
        paths={Array.from({ length: 9 }, (_, i) => `C:\\Contoh\\Folder ${i}`)} />,
    );
    let d = screen.getByRole("alertdialog");
    expect(d).toHaveAccessibleDescription(/permanen dan tidak bisa diurungkan/);
    expect(d).toHaveAccessibleDescription(/Recycle Bin drive C:/);
    expect(d).toHaveAccessibleDescription(/2,3 GB/);
    expect(d).toHaveAccessibleDescription(/41 item/);
    expect(d).toHaveAccessibleDescription(/ikut terhapus/);
    expect(screen.getAllByRole("listitem")).toHaveLength(5);
    expect(screen.getByText("dan 4 lainnya")).toBeInTheDocument();
    // Catatan permanen memakai ikon peringatan, bukan centang.
    const catatan = d.querySelector("[data-catatan='permanen']")!;
    expect(catatan).toHaveTextContent(/tidak bisa diurungkan/);
    expect(catatan.querySelector(".lucide-triangle-alert")).not.toBeNull();
    expect(catatan.querySelector(".lucide-check")).toBeNull();

    rerender(
      <ConfirmDialog open onClose={() => {}} onConfirm={() => {}} title="Kosongkan karantina?" confirmLabel="Kosongkan karantina"
        permanent={{ scope: "karantina drive E:", size: null, count: null }} />,
    );
    d = screen.getByRole("alertdialog");
    expect(d).toHaveAccessibleDescription(/ukuran Tidak tersedia/);
    expect(d).toHaveAccessibleDescription(/jumlah item Tidak tersedia/);
    expect(d.textContent).not.toMatch(/\b0 (B|item)\b/);
  });

  it("ru4_ikon_dialog_merah_hanya_untuk_hapus_dan_catatan_centang_untuk_hal_positif", () => {
    render(<ConfirmDialog open onClose={() => {}} onConfirm={() => {}} title="Pindahkan 3 file?" confirmLabel="Pindahkan" tone="primary" note="Satu salinan tetap disimpan" />);
    const d = screen.getByRole("alertdialog");
    expect(d.innerHTML).not.toMatch(/neg/); // pindah bukan hapus: tanpa merah
    expect(d.querySelector(".lucide-check")).not.toBeNull();
  });
});
