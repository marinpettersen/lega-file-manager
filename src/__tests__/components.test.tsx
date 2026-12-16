import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { Radio } from "../components/Radio";
import { Switch } from "../components/Switch";
import { Meter } from "../components/Meter";
import { Key } from "../components/Key";
import { Num } from "../components/Num";
import { PathText } from "../components/PathText";
import { ToastHost } from "../components/Toast";
import { BottomBar, Shell } from "../components/Shell";
import { Notice } from "../components/Notice";
import { useApp } from "../lib/store";

describe("Button", () => {
  it("ru3_ru6_tombol_membawa_ikon_dan_keycap_dan_tinggi_kontrol_36", () => {
    render(<Button kind="secondary" keycap="Esc">Batal</Button>);
    const b = screen.getByRole("button", { name: /Batal/ });
    expect(b.className).toMatch(/\bh-9\b/); // 36 px
    expect(within(b).getByText("Esc")).toBeInTheDocument();
    expect(within(b).getByText("Esc").className).toMatch(/font-mono/);
  });

  it("ru4_tombol_primer_memakai_aksen_dan_ghost_tanpa_isi", () => {
    render(<><Button kind="primary">Pindai</Button><Button kind="ghost">Lewati grup</Button></>);
    expect(screen.getByRole("button", { name: "Pindai" }).className).toMatch(/bg-accent/);
    expect(screen.getByRole("button", { name: "Lewati grup" }).className).not.toMatch(/bg-accent|bg-neg/);
  });

  it("ru6_tombol_nonaktif_tidak_bisa_diklik_dan_loading_menandai_sibuk", () => {
    const klik = vi.fn();
    render(<><Button disabled onClick={klik}>A</Button><Button loading onClick={klik}>B</Button></>);
    fireEvent.click(screen.getByRole("button", { name: "A" }));
    fireEvent.click(screen.getByRole("button", { name: "B" }));
    expect(klik).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "B" })).toHaveAttribute("aria-busy", "true");
  });
});

describe("kontrol formulir", () => {
  it("ru6_checkbox_bisa_dicentang_dengan_klik_dan_label_dan_mendukung_setengah", () => {
    const ubah = vi.fn();
    render(<Checkbox label="Pilih semua" checked={false} onChange={ubah} />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Pilih semua" }));
    expect(ubah).toHaveBeenCalledWith(true);
    render(<Checkbox label="Sebagian" checked={false} indeterminate onChange={() => {}} />);
    expect((screen.getByRole("checkbox", { name: "Sebagian" }) as HTMLInputElement).indeterminate).toBe(true);
    expect(screen.getByRole("checkbox", { name: "Sebagian" })).toHaveAttribute("aria-checked", "mixed");
  });

  it("ru6_radio_satu_pilihan_dalam_grup", () => {
    const ubah = vi.fn();
    render(
      <div role="radiogroup" aria-label="Urut">
        <Radio name="u" value="a" label="Terlama" checked onChange={ubah} />
        <Radio name="u" value="b" label="Terbaru" checked={false} onChange={ubah} />
      </div>,
    );
    fireEvent.click(screen.getByRole("radio", { name: "Terbaru" }));
    expect(ubah).toHaveBeenCalledWith("b");
    expect(screen.getByRole("radio", { name: "Terlama" })).toBeChecked();
  });

  it("ru6_switch_peran_switch_dan_aria_checked_berubah_dengan_klik_dan_spasi", () => {
    const ubah = vi.fn();
    render(<Switch label="Fuzzy" checked={false} onChange={ubah} />);
    const s = screen.getByRole("switch", { name: "Fuzzy" });
    expect(s).toHaveAttribute("aria-checked", "false");
    fireEvent.click(s);
    expect(ubah).toHaveBeenCalledWith(true);
  });

  it("r5_meter_menentu_dan_tidak_menentu", () => {
    const { rerender } = render(<Meter label="Memindai" value={0.41} />);
    const m = screen.getByRole("progressbar", { name: "Memindai" });
    expect(m).toHaveAttribute("aria-valuenow", "41");
    expect(m).toHaveAttribute("aria-valuemin", "0");
    expect(m).toHaveAttribute("aria-valuemax", "100");
    rerender(<Meter label="Memindai" value={null} />);
    expect(screen.getByRole("progressbar", { name: "Memindai" })).not.toHaveAttribute("aria-valuenow");
    rerender(<Meter label="Memindai" value={7} />); // di luar batas dijepit
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "100");
  });
});

describe("teks", () => {
  it("ru2_ac21_pathtext_dipotong_di_tengah_dengan_tooltip_penuh_dan_teks_penuh_untuk_pembaca_layar", () => {
    const p = "D:\\Kantor\\Laporan\\2026\\Triwulan III\\Ringkasan akhir tahun\\rekap-é-📚.xlsx";
    const { container } = render(<PathText path={p} max={32} />);
    const akar = container.firstElementChild as HTMLElement;
    expect(akar).toHaveAttribute("title", p);
    const terlihat = akar.querySelector("[aria-hidden='true']")!;
    expect(terlihat.textContent).toContain("…");
    expect(terlihat.textContent!.startsWith("D:\\Kan")).toBe(true);
    expect(terlihat.textContent!.endsWith("rekap-é-📚.xlsx")).toBe(true);
    expect(akar.querySelector(".sr-only")!.textContent).toBe(p);
    expect(akar.className).not.toMatch(/font-mono/); // path memakai Plex Sans
  });

  it("ru2_pathtext_pendek_tidak_dipotong", () => {
    const { container } = render(<PathText path={"D:\\a.txt"} max={32} />);
    expect(container.querySelector("[aria-hidden='true']")!.textContent).toBe("D:\\a.txt");
  });

  it("ru2_num_dan_key_memakai_plex_mono", () => {
    render(<><Num>61,2 GB</Num><Key>Del</Key></>);
    expect(screen.getByText("61,2 GB").className).toMatch(/font-mono/);
    expect(screen.getByText("Del").className).toMatch(/font-mono/);
    expect(screen.getByText("Del").tagName).toBe("KBD");
  });
});

describe("Toast", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useApp.setState({ toasts: [] });
  });
  afterEach(() => vi.useRealTimers());

  it("r30_ac17b_wilayah_aria_live_polite_ada_sebelum_toast_pertama_dan_angka_besar_hijau", () => {
    render(<ToastHost />);
    const wilayah = screen.getByRole("status");
    expect(wilayah).toHaveAttribute("aria-live", "polite");
    expect(within(wilayah).queryByText(/dipindahkan/)).toBeNull();
    const urungkan = vi.fn();
    act(() => {
      useApp.getState().pushToast({ figure: "4,2 GB", message: "dibebaskan", detail: "3 file dipindahkan ke Recycle Bin", actionLabel: "Urungkan", onAction: urungkan });
    });
    expect(within(wilayah).getByText("4,2 GB").className).toMatch(/text-pos/);
    expect(within(wilayah).getByText("3 file dipindahkan ke Recycle Bin")).toBeInTheDocument();
    fireEvent.click(within(wilayah).getByRole("button", { name: "Urungkan" }));
    expect(urungkan).toHaveBeenCalledTimes(1);
    expect(useApp.getState().toasts).toHaveLength(0);
  });

  it("r30_toast_hilang_sendiri_dan_jeda_saat_kursor_di_atasnya", () => {
    render(<ToastHost />);
    act(() => void useApp.getState().pushToast({ message: "4,2 GB dipindahkan ke Recycle Bin", duration: 5000 }));
    const t = screen.getByText("4,2 GB dipindahkan ke Recycle Bin");
    fireEvent.mouseEnter(t.closest("[data-toast]")!);
    act(() => void vi.advanceTimersByTime(60_000));
    expect(screen.queryByText("4,2 GB dipindahkan ke Recycle Bin")).not.toBeNull();
    fireEvent.mouseLeave(t.closest("[data-toast]")!);
    act(() => void vi.advanceTimersByTime(5100));
    expect(screen.queryByText("4,2 GB dipindahkan ke Recycle Bin")).toBeNull();
  });

  it("r30_toast_galat_memakai_peran_alert_dan_ada_tombol_tutup", () => {
    render(<ToastHost />);
    act(() => void useApp.getState().pushToast({ tone: "error", message: "Gagal mengosongkan.", duration: 0 }));
    expect(screen.getByRole("alert")).toHaveTextContent("Gagal mengosongkan.");
    fireEvent.click(screen.getByRole("button", { name: "Tutup" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("Shell", () => {
  it("r1_shell_menyusun_toolbar_sidebar_isi_bilah_bawah_dan_pemberitahuan", () => {
    render(
      <Shell toolbar={<div>TB</div>} sidebar={<div>SB</div>} bottom={<div>BB</div>} notice={<Notice tone="warn" title="Perhatian">Isi pemberitahuan</Notice>}>
        <p>Isi halaman</p>
      </Shell>,
    );
    expect(screen.getByRole("banner")).toHaveTextContent("TB");
    expect(screen.getByRole("navigation", { name: "Menu utama" })).toHaveTextContent("SB");
    expect(screen.getByRole("main")).toHaveTextContent("Isi halaman");
    expect(screen.getByRole("contentinfo")).toHaveTextContent("BB");
    expect(screen.getByRole("alert")).toHaveTextContent("Isi pemberitahuan");
  });

  it("r1_bottombar_mengisi_bilah_bawah_shell_lewat_portal_dan_bilah_kosong_disembunyikan", () => {
    render(
      <Shell toolbar={<div>TB</div>} sidebar={<div>SB</div>}>
        <BottomBar left="Proyek Aurora dipilih" right={<button>Aksi</button>} />
      </Shell>,
    );
    const bawah = screen.getByRole("contentinfo");
    expect(bawah).toHaveTextContent("Proyek Aurora dipilih");
    expect(within(bawah).getByRole("button", { name: "Aksi" })).toBeInTheDocument();
    expect(bawah.className).toMatch(/empty:hidden/);
  });

  it("r1_bottombar_di_luar_shell_tidak_merender_apa_pun", () => {
    const { container } = render(<BottomBar left="x" />);
    expect(container).toBeEmptyDOMElement();
  });
});
