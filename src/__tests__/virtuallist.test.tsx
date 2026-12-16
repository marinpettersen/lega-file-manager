import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { VirtualList } from "../components/VirtualList";

function Daftar({ count, onActivate }: { count: number; onActivate?: (i: number) => void }) {
  const [aktif, setAktif] = useState(0);
  return (
    <VirtualList
      label="Hasil uji"
      count={count}
      rowHeight={40}
      activeIndex={aktif}
      onActiveIndexChange={setAktif}
      onActivate={onActivate}
      renderRow={(i) => <span>Baris {i + 1}</span>}
    />
  );
}

describe("VirtualList", () => {
  it("ru7_seratus_ribu_baris_hanya_merender_yang_terlihat", () => {
    const mulai = performance.now();
    render(<Daftar count={100_000} />);
    const waktu = performance.now() - mulai;
    const opsi = screen.getAllByRole("option");
    expect(opsi.length).toBeGreaterThan(5);
    expect(opsi.length).toBeLessThan(60); // bukan 100.000
    expect(waktu).toBeLessThan(1500);
    expect(opsi[0]).toHaveAttribute("aria-setsize", "100000");
    expect(opsi[0]).toHaveAttribute("aria-posinset", "1");
  });

  it("ru7_peran_aria_dan_nama", () => {
    render(<Daftar count={50} />);
    const lb = screen.getByRole("listbox", { name: "Hasil uji" });
    expect(lb).toHaveAttribute("tabindex", "0");
    expect(lb).toHaveAttribute("aria-activedescendant");
    expect(screen.getAllByRole("option")[0]).toHaveAttribute("aria-selected", "true");
    const target = lb.getAttribute("aria-activedescendant")!;
    expect(document.getElementById(target)).not.toBeNull();
  });

  it("ru7_navigasi_keyboard_panah_home_end_page_dan_enter", () => {
    const onActivate = vi.fn();
    render(<Daftar count={100_000} onActivate={onActivate} />);
    const lb = screen.getByRole("listbox");
    lb.focus();
    fireEvent.keyDown(lb, { key: "ArrowDown" });
    fireEvent.keyDown(lb, { key: "ArrowDown" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-2$/);
    fireEvent.keyDown(lb, { key: "ArrowUp" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-1$/);
    fireEvent.keyDown(lb, { key: "PageDown" });
    const setelahPage = Number(lb.getAttribute("aria-activedescendant")!.split("-").pop());
    expect(setelahPage).toBeGreaterThan(5);
    fireEvent.keyDown(lb, { key: "End" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-99999$/);
    fireEvent.keyDown(lb, { key: "ArrowDown" }); // tidak melewati ujung
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-99999$/);
    fireEvent.keyDown(lb, { key: "Enter" });
    expect(onActivate).toHaveBeenCalledWith(99999);
    fireEvent.keyDown(lb, { key: "Home" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-0$/);
    fireEvent.keyDown(lb, { key: "ArrowUp" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-0$/);
  });

  it("ru7_baris_terakhir_muncul_saat_digulir_ke_ujung_dan_baris_awal_dibuang", () => {
    render(<Daftar count={100_000} />);
    const lb = screen.getByRole("listbox");
    // jsdom tidak punya tata letak: tiru posisi gulir pengguna di ujung daftar (100.000 x 40 px, jendela 400 px).
    Object.defineProperty(lb, "scrollTop", { configurable: true, writable: true, value: 100_000 * 40 - 400 });
    fireEvent.scroll(lb);
    const opsi = screen.getAllByRole("option");
    expect(opsi.length).toBeLessThan(60);
    const terakhir = opsi[opsi.length - 1];
    expect(terakhir).toHaveAttribute("aria-posinset", "100000");
    expect(terakhir).toHaveTextContent("Baris 100000");
    expect(screen.queryByText("Baris 1")).toBeNull();
  });

  it("ru7_daftar_kosong_dan_klik_memilih_baris", () => {
    const { unmount } = render(<Daftar count={0} />);
    expect(screen.queryAllByRole("option")).toHaveLength(0);
    unmount();
    const onActivate = vi.fn();
    render(<Daftar count={30} onActivate={onActivate} />);
    fireEvent.click(screen.getByText("Baris 4"));
    expect(screen.getByRole("listbox").getAttribute("aria-activedescendant")).toMatch(/-3$/);
    fireEvent.doubleClick(screen.getByText("Baris 4"));
    expect(onActivate).toHaveBeenCalledWith(3);
  });
});
