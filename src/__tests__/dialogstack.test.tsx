import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { StrictMode, useState } from "react";
import { ToastHost } from "../components/Toast";
import { notify, useApp } from "../lib/store";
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
      <ConfirmDialog tone="primary" open={a} onClose={() => setA(false)} onConfirm={onA} title="Dialog A" confirmLabel="Setuju A">
        <button onClick={() => setB(true)}>Buka B</button>
        <ConfirmDialog tone="primary" open={b} onClose={() => setB(false)} onConfirm={onB} title="Dialog B" confirmLabel="Setuju B" />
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
          <ConfirmDialog tone="primary" open={a} onClose={() => setA(false)} onConfirm={onA} title="Dialog A" confirmLabel="Setuju A" />
          <button onClick={() => setB(true)}>Buka B</button>
          <ConfirmDialog tone="primary" open={b} onClose={() => setB(false)} onConfirm={onB} title="Dialog B" confirmLabel="Setuju B" />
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
      <ConfirmDialog tone="primary" open onClose={() => {}} onConfirm={() => {}} title="Kosongkan Recycle Bin drive C:?" confirmLabel="Kosongkan Recycle Bin"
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
      <ConfirmDialog tone="primary" open onClose={() => {}} onConfirm={() => {}} title="Kosongkan karantina?" confirmLabel="Kosongkan karantina"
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

interface Kendali {
  setA: (b: boolean) => void;
  setB: (b: boolean) => void;
  setC: (b: boolean) => void;
}

/** Tiga dialog saudara (bukan bersarang). "Buka B" ada di DALAM dialog A, jadi pembuka B berada di dalam A. */
function Tiga({ ctl }: { ctl: Kendali }) {
  const [a, setA] = useState(false);
  const [b, setB] = useState(false);
  const [c, setC] = useState(false);
  ctl.setA = setA;
  ctl.setB = setB;
  ctl.setC = setC;
  return (
    <>
      <button onClick={() => setA(true)}>Buka A</button>
      <ConfirmDialog tone="primary" open={a} onClose={() => setA(false)} onConfirm={() => {}} title="Dialog A" confirmLabel="Setuju A">
        <button onClick={() => setB(true)}>Buka B dari A</button>
      </ConfirmDialog>
      <ConfirmDialog tone="primary" open={b} onClose={() => setB(false)} onConfirm={() => {}} title="Dialog B" confirmLabel="Setuju B" />
      <ConfirmDialog tone="primary" open={c} onClose={() => setC(false)} onConfirm={() => {}} title="Dialog C" confirmLabel="Setuju C" />
    </>
  );
}
const dialogC = () => screen.getByRole("alertdialog", { name: "Dialog C" });
const kendali = (): Kendali => ({ setA: () => {}, setB: () => {}, setC: () => {} });

describe("Dialog bertumpuk (putaran 2)", () => {
  it("ru6_tukar_dialog_tanpa_mengubah_jumlah_tetap_memperbarui_inert", () => {
    const ctl = kendali();
    const root = pasangRoot();
    render(<Tiga ctl={ctl} />, { container: root });
    act(() => ctl.setA(true));
    maju(10);
    act(() => ctl.setB(true));
    // Tumpukan [A, B]. Tutup A dan buka C dalam satu pembaruan: [B, C], jumlah tetap 2.
    act(() => {
      ctl.setA(false);
      ctl.setC(true);
    });
    expect(screen.queryByRole("alertdialog", { name: "Dialog A", hidden: true })).toBeNull();
    expect(dialogB().closest("[inert]")).not.toBeNull(); // B kini di bawah C
    expect(dialogC().closest("[inert]")).toBeNull();
    expect(root).toHaveAttribute("inert");
    // Tukar lagi: tutup C dan buka A: [B, A]; B tetap di bawah.
    act(() => {
      ctl.setC(false);
      ctl.setA(true);
    });
    expect(dialogB().closest("[inert]")).not.toBeNull();
    expect(screen.getByRole("alertdialog", { name: "Dialog A" }).closest("[inert]")).toBeNull();
    // Tutup semua: latar aktif lagi.
    act(() => {
      ctl.setA(false);
      ctl.setB(false);
    });
    expect(root).not.toHaveAttribute("inert");
  });

  it("ru6_menutup_dialog_bawah_lebih_dulu_tidak_mencuri_fokus_dan_pembuka_asal_tidak_hilang", () => {
    const ctl = kendali();
    render(<Tiga ctl={ctl} />, { container: pasangRoot() });
    const pembukaA = screen.getByText("Buka A");
    pembukaA.focus();
    fireEvent.click(pembukaA);
    maju(10);
    const pembukaB = within(screen.getByRole("alertdialog", { name: "Dialog A" })).getByText("Buka B dari A");
    pembukaB.focus();
    fireEvent.click(pembukaB); // pembuka B berada di dalam A
    expect(dialogB().contains(document.activeElement)).toBe(true);
    // A (di bawah) ditutup dulu dari luar: B tetap memegang fokus.
    act(() => ctl.setA(false));
    expect(screen.queryByRole("alertdialog", { name: "Dialog A", hidden: true })).toBeNull();
    expect(dialogB().contains(document.activeElement)).toBe(true);
    expect(dialogB().closest("[inert]")).toBeNull();
    // B ditutup: fokus kembali ke pembuka ASLI (tombol Buka A), bukan hilang ke body karena pembuka B sudah terlepas.
    fireEvent.keyDown(dialogB(), { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(document.activeElement).toBe(pembukaA);
  });

  it("ru6_toast_ditutup_saat_dialog_terbuka_fokus_kembali_ke_dialog_teratas_dan_esc_enter_tetap_bekerja", async () => {
    useApp.setState({ toasts: [] });
    const onConfirm = vi.fn();
    function Layar() {
      const [buka, setBuka] = useState(true);
      return (
        <>
          <ConfirmDialog tone="primary" open={buka} onClose={() => setBuka(false)} onConfirm={onConfirm} title="Hapus?" confirmLabel="Pindahkan ke Recycle Bin" />
          <ToastHost />
        </>
      );
    }
    render(<Layar />, { container: pasangRoot() });
    maju(400);
    const urungkan = vi.fn();
    act(() => void notify.dipindahkan({ bytes: 1024, items: 1, onUndo: urungkan }));
    const tombol = screen.getByRole("button", { name: "Urungkan" });
    tombol.focus(); // fokus boleh ke toast
    expect(document.activeElement).toBe(tombol);
    fireEvent.click(tombol); // toast tertutup: elemen fokus terlepas dari DOM
    expect(urungkan).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("alertdialog").contains(document.activeElement)).toBe(true);
    // Esc dan Enter tetap bekerja.
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Enter" });
    await act(async () => {});
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("ru6_fokus_jatuh_ke_body_karena_sebab_lain_esc_di_body_tetap_menutup_dialog_teratas", () => {
    const onConfirm = vi.fn();
    function Layar() {
      const [buka, setBuka] = useState(true);
      return <ConfirmDialog tone="primary" open={buka} onClose={() => setBuka(false)} onConfirm={onConfirm} title="Hapus?" confirmLabel="Pindahkan ke Recycle Bin" />;
    }
    render(<Layar />, { container: pasangRoot() });
    (document.activeElement as HTMLElement).blur(); // fokus lepas ke body
    expect(document.activeElement).toBe(document.body);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("ru6_enter_saat_fokus_di_body_hanya_mengembalikan_fokus_penekanan_berikutnya_baru_mengonfirmasi", async () => {
    const onConfirm = vi.fn();
    render(<ConfirmDialog tone="primary" open onClose={() => {}} onConfirm={onConfirm} title="Kosongkan?" confirmLabel="Kosongkan Recycle Bin" />, { container: pasangRoot() });
    maju(400);
    (document.activeElement as HTMLElement).blur(); // fokus lepas ke body
    const dibatalkan = !fireEvent.keyDown(document.body, { key: "Enter" });
    await act(async () => {});
    expect(onConfirm).not.toHaveBeenCalled();
    expect(dibatalkan).toBe(true);
    expect(document.activeElement).toBe(screen.getByRole("alertdialog"));
    // Penekanan kedua yang disengaja, dengan fokus di dialog, baru mengonfirmasi.
    fireEvent.keyUp(document.activeElement!, { key: "Enter" });
    fireEvent.keyDown(document.activeElement!, { key: "Enter" });
    await act(async () => {});
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("ru6_enter_ditahan_dari_body_tidak_pernah_mengonfirmasi", async () => {
    const onConfirm = vi.fn();
    render(<ConfirmDialog tone="primary" open onClose={() => {}} onConfirm={onConfirm} title="Kosongkan?" confirmLabel="Kosongkan Recycle Bin" />, { container: pasangRoot() });
    maju(400);
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, { key: "Enter" });
    for (let i = 0; i < 3; i++) {
      maju(100);
      fireEvent.keyDown(document.activeElement!, { key: "Enter", repeat: true });
    }
    // Fokus lepas lagi selagi tombol masih ditahan.
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, { key: "Enter", repeat: true });
    fireEvent.keyDown(document.activeElement!, { key: "Enter", repeat: true });
    await act(async () => {});
    expect(onConfirm).not.toHaveBeenCalled();
  });
});

describe("Dialog bertumpuk (putaran 3)", () => {
  async function bukaDua(onA: () => void) {
    render(<Bersarang onA={onA} onB={() => {}} />, { container: pasangRoot() });
    fireEvent.click(screen.getByText("Buka A"));
    maju(400);
    const pembukaB = within(dialogA()).getByText("Buka B");
    pembukaB.focus();
    fireEvent.click(pembukaB);
    maju(400);
    return pembukaB;
  }

  it("ru6_penekanan_yang_menutup_dialog_atas_tidak_pernah_mengonfirmasi_dialog_bawah", async () => {
    const onA = vi.fn();
    const pembukaB = await bukaDua(onA);
    fireEvent.keyDown(dialogB(), { key: "Enter" }); // mengonfirmasi B
    await act(async () => {});
    expect(screen.queryByRole("alertdialog", { name: "Dialog B" })).toBeNull();
    expect(document.activeElement).toBe(pembukaB); // fokus kembali ke pembuka di dalam A
    // Ditahan, atau ditekan lagi seketika: tidak mengonfirmasi A dan tidak membuka B lagi.
    expect(fireEvent.keyDown(pembukaB, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(pembukaB, { key: "Enter" })).toBe(false);
    fireEvent.keyDown(dialogA(), { key: "Enter", repeat: true });
    fireEvent.keyDown(dialogA(), { key: "Enter" });
    await act(async () => {});
    expect(onA).not.toHaveBeenCalled();
    // Sesudah dilepas dan jeda, penekanan baru yang disengaja bekerja.
    fireEvent.keyUp(window, { key: "Enter" });
    maju(400);
    fireEvent.keyDown(dialogA(), { key: "Enter" });
    await act(async () => {});
    expect(onA).toHaveBeenCalledTimes(1);
  });

  it("ru6_jeda_enter_dialog_bawah_dimulai_lagi_setelah_dialog_atas_ditutup_dengan_cara_apa_pun", async () => {
    const onA = vi.fn();
    await bukaDua(onA);
    maju(5000);
    fireEvent.keyDown(dialogB(), { key: "Escape" });
    dialogA().focus();
    maju(50);
    fireEvent.keyDown(dialogA(), { key: "Enter" });
    await act(async () => {});
    expect(onA).not.toHaveBeenCalled();
    maju(400);
    fireEvent.keyDown(dialogA(), { key: "Enter" });
    await act(async () => {});
    expect(onA).toHaveBeenCalledTimes(1);
  });

  it("ru6_tukar_dari_tombol_di_dialog_a_ke_b_lalu_menutup_b_kembali_ke_pembuka_a", () => {
    function Tukar() {
      const [kini, setKini] = useState<"a" | "b" | "c" | null>(null);
      return (
        <>
          <button onClick={() => setKini("a")}>Buka A</button>
          <ConfirmDialog tone="primary" open={kini === "a"} onClose={() => setKini(null)} onConfirm={() => {}} title="Dialog A" confirmLabel="Setuju A">
            <button onClick={() => setKini("b")}>Ganti ke B</button>
          </ConfirmDialog>
          <ConfirmDialog tone="primary" open={kini === "b"} onClose={() => setKini(null)} onConfirm={() => {}} title="Dialog B" confirmLabel="Setuju B">
            <button onClick={() => setKini("c")}>Ganti ke C</button>
          </ConfirmDialog>
          <ConfirmDialog tone="primary" open={kini === "c"} onClose={() => setKini(null)} onConfirm={() => {}} title="Dialog C" confirmLabel="Setuju C" />
        </>
      );
    }
    // StrictMode menjalankan efek dua kali: pembuka yang sudah diselesaikan tidak boleh hilang pada pendaftaran kedua.
    render(
      <StrictMode>
        <Tukar />
      </StrictMode>,
      { container: pasangRoot() },
    );
    const asal = screen.getByText("Buka A");
    for (const rantai of [["Ganti ke B"], ["Ganti ke B", "Ganti ke C"]]) {
      asal.focus();
      fireEvent.click(asal);
      for (const nama of rantai) {
        const t = screen.getByText(nama);
        t.focus();
        fireEvent.click(t);
      }
      fireEvent.keyDown(screen.getByRole("alertdialog"), { key: "Escape" });
      expect(screen.queryByRole("alertdialog")).toBeNull();
      expect(document.activeElement).toBe(asal);
    }
  });
});
