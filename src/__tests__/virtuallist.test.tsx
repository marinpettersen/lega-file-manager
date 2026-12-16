import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { ColumnHeader, GridCell, VirtualList } from "../components/VirtualList";
import { Checkbox } from "../components/Checkbox";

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

describe("VirtualList (daftar)", () => {
  it("ru7_seratus_ribu_baris_hanya_merender_yang_terlihat", () => {
    const mulai = performance.now();
    render(<Daftar count={100_000} />);
    const waktu = performance.now() - mulai;
    const opsi = screen.getAllByRole("option");
    expect(opsi.length).toBeGreaterThan(5);
    expect(opsi.length).toBeLessThan(60);
    expect(waktu).toBeLessThan(1500);
    expect(opsi[0]).toHaveAttribute("aria-setsize", "100000");
    expect(opsi[0]).toHaveAttribute("aria-posinset", "1");
  });

  it("ru7_peran_aria_dan_nama", () => {
    render(<Daftar count={50} />);
    const lb = screen.getByRole("listbox", { name: "Hasil uji" });
    expect(lb).toHaveAttribute("tabindex", "0");
    expect(screen.getAllByRole("option")[0]).toHaveAttribute("aria-selected", "true");
    expect(document.getElementById(lb.getAttribute("aria-activedescendant")!)).not.toBeNull();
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
    expect(Number(lb.getAttribute("aria-activedescendant")!.split("-").pop())).toBeGreaterThan(5);
    fireEvent.keyDown(lb, { key: "End" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-99999$/);
    fireEvent.keyDown(lb, { key: "ArrowDown" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-99999$/);
    fireEvent.keyDown(lb, { key: "Enter" });
    expect(onActivate).toHaveBeenCalledWith(99999);
    fireEvent.keyDown(lb, { key: "Home" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-0$/);
    fireEvent.keyDown(lb, { key: "ArrowUp" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-0$/);
  });

  it("ru7_elemen_aktif_selalu_ada_di_dom_walau_di_luar_jendela_gulir", () => {
    render(<Daftar count={100_000} />);
    const lb = screen.getByRole("listbox");
    fireEvent.keyDown(lb, { key: "End" }); // belum ada gulir: jendela masih di awal
    const id = lb.getAttribute("aria-activedescendant")!;
    expect(document.getElementById(id)).not.toBeNull();
    expect(document.getElementById(id)).toHaveAttribute("aria-posinset", "100000");
    expect(screen.getAllByRole("option").length).toBeLessThan(60);
  });

  it("ru7_baris_terakhir_muncul_saat_digulir_ke_ujung_dan_baris_awal_dibuang", () => {
    render(<Daftar count={100_000} />);
    const lb = screen.getByRole("listbox");
    const gulir = lb.querySelector("[data-gulir]")!;
    Object.defineProperty(gulir, "scrollTop", { configurable: true, writable: true, value: 100_000 * 40 - 400 });
    fireEvent.scroll(gulir);
    const opsi = screen.getAllByRole("option");
    expect(opsi.length).toBeLessThan(60);
    const terakhir = opsi[opsi.length - 1];
    expect(terakhir).toHaveAttribute("aria-posinset", "100000");
    expect(terakhir).toHaveTextContent("Baris 100000");
    expect(screen.queryByText("Baris 500")).toBeNull();
    // Baris aktif (0) tetap ada di DOM walau jauh di luar jendela, supaya aria-activedescendant valid.
    expect(document.getElementById(lb.getAttribute("aria-activedescendant")!)).not.toBeNull();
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

function Tabel({ count = 200, onSelected }: { count?: number; onSelected?: (s: ReadonlySet<number>) => void }) {
  const [aktif, setAktif] = useState(0);
  const [dipilih, setDipilih] = useState<ReadonlySet<number>>(new Set());
  const [urut, setUrut] = useState<"asc" | "desc">("desc");
  function ubah(s: ReadonlySet<number>) {
    setDipilih(s);
    onSelected?.(s);
  }
  return (
    <VirtualList
      label="Tabel File Besar"
      role="grid"
      multiselectable
      count={count}
      columns="40px 1fr 80px"
      header={
        <>
          <ColumnHeader>Pilih</ColumnHeader>
          <ColumnHeader sort={urut} onSort={() => setUrut(urut === "desc" ? "asc" : "desc")}>Ukuran</ColumnHeader>
          <ColumnHeader>Aksi</ColumnHeader>
        </>
      }
      activeIndex={aktif}
      onActiveIndexChange={setAktif}
      selected={dipilih}
      onSelectedChange={ubah}
      renderRow={(i) => (
        <>
          <GridCell>
            <Checkbox
              ariaLabel={`Pilih baris ${i + 1}`}
              checked={dipilih.has(i)}
              onChange={(c) => {
                const s = new Set(dipilih);
                if (c) s.add(i);
                else s.delete(i);
                ubah(s);
              }}
            />
          </GridCell>
          <GridCell>Berkas {i + 1}</GridCell>
          <GridCell>
            <button>Buka {i + 1}</button>
          </GridCell>
        </>
      )}
    />
  );
}

const urutan = (s: ReadonlySet<number>) => Array.from(s).sort((a, b) => a - b);
const baris = (n: number) => screen.getByText(`Berkas ${n}`).closest("[role=row]") as HTMLElement;

describe("VirtualList (tabel dan pilihan ganda)", () => {
  it("ru7_peran_grid_header_kolom_baris_dan_sel", () => {
    render(<Tabel count={100_000} />);
    const g = screen.getByRole("grid", { name: "Tabel File Besar" });
    expect(g).toHaveAttribute("aria-rowcount", "100001"); // termasuk baris judul
    expect(g).toHaveAttribute("aria-multiselectable", "true");
    const judul = within(g).getAllByRole("columnheader");
    expect(judul.map((h) => h.textContent)).toEqual(["Pilih", "Ukuran", "Aksi"]);
    expect(judul[1]).toHaveAttribute("aria-sort", "descending");
    expect(judul[0]).not.toHaveAttribute("aria-sort");
    expect(judul[0].closest("[role=row]")).toHaveAttribute("aria-rowindex", "1");
    const baris1 = baris(1);
    expect(baris1).toHaveAttribute("aria-rowindex", "2");
    expect(within(baris1).getAllByRole("gridcell")).toHaveLength(3);
    expect(screen.getAllByRole("row").length).toBeLessThan(60);
    // Urutan kolom lewat tombol di judul.
    fireEvent.click(within(judul[1]).getByRole("button"));
    expect(screen.getAllByRole("columnheader")[1]).toHaveAttribute("aria-sort", "ascending");
  });

  it("ru7_kotak_centang_dan_tombol_di_dalam_baris_bekerja_tanpa_mengubah_pilihan_baris_lain", () => {
    const dipilih: ReadonlySet<number>[] = [];
    render(<Tabel onSelected={(s) => dipilih.push(s)} />);
    fireEvent.click(within(baris(3)).getByRole("checkbox"));
    fireEvent.click(within(baris(5)).getByRole("checkbox"));
    expect(urutan(dipilih[dipilih.length - 1])).toEqual([2, 4]);
    // Klik tombol di baris: tidak mengganti pilihan.
    fireEvent.click(within(baris(8)).getByRole("button"));
    expect(urutan(dipilih[dipilih.length - 1])).toEqual([2, 4]);
    expect(within(baris(3)).getByRole("checkbox")).toBeChecked();
    expect(baris(3)).toHaveAttribute("aria-selected", "true");
    expect(baris(4)).toHaveAttribute("aria-selected", "false");
    // Spasi pada kotak centang adalah milik kotak centang, bukan pintasan daftar.
    const n = dipilih.length;
    fireEvent.keyDown(within(baris(3)).getByRole("checkbox"), { key: " " });
    expect(dipilih.length).toBe(n);
  });

  it("ru7_spasi_menandai_baris_aktif_shift_panah_memperluas_rentang_ctrl_a_semua", () => {
    const dipilih: ReadonlySet<number>[] = [];
    render(<Tabel onSelected={(s) => dipilih.push(s)} />);
    const g = screen.getByRole("grid");
    g.focus();
    const terakhir = () => urutan(dipilih[dipilih.length - 1]);
    fireEvent.keyDown(g, { key: " " });
    expect(terakhir()).toEqual([0]);
    fireEvent.keyDown(g, { key: " " }); // spasi lagi: lepas
    expect(terakhir()).toEqual([]);
    fireEvent.keyDown(g, { key: "ArrowDown" });
    fireEvent.keyDown(g, { key: "ArrowDown" }); // aktif 2, jangkar 2 (panah biasa memindahkan jangkar)
    fireEvent.keyDown(g, { key: "ArrowDown", shiftKey: true });
    fireEvent.keyDown(g, { key: "ArrowDown", shiftKey: true });
    expect(terakhir()).toEqual([2, 3, 4]);
    fireEvent.keyDown(g, { key: "ArrowUp", shiftKey: true });
    expect(terakhir()).toEqual([2, 3]);
    fireEvent.keyDown(g, { key: "End", shiftKey: true });
    expect(terakhir()[0]).toBe(2);
    expect(terakhir()[terakhir().length - 1]).toBe(199);
    fireEvent.keyDown(g, { key: "a", ctrlKey: true });
    expect(terakhir()).toHaveLength(200);
  });

  it("ru7_klik_shift_klik_dan_ctrl_klik_pada_baris", () => {
    const dipilih: ReadonlySet<number>[] = [];
    render(<Tabel onSelected={(s) => dipilih.push(s)} />);
    const terakhir = () => urutan(dipilih[dipilih.length - 1]);
    fireEvent.click(screen.getByText("Berkas 3"));
    expect(terakhir()).toEqual([2]);
    fireEvent.click(screen.getByText("Berkas 7"), { shiftKey: true });
    expect(terakhir()).toEqual([2, 3, 4, 5, 6]);
    fireEvent.click(screen.getByText("Berkas 10"), { ctrlKey: true });
    expect(terakhir()).toEqual([2, 3, 4, 5, 6, 9]);
    fireEvent.click(screen.getByText("Berkas 10"), { ctrlKey: true });
    expect(terakhir()).toEqual([2, 3, 4, 5, 6]);
    fireEvent.click(screen.getByText("Berkas 12")); // klik biasa mengganti pilihan
    expect(terakhir()).toEqual([11]);
  });

  it("ru7_ctrl_a_seratus_ribu_baris_dan_elemen_aktif_ada_di_dom", () => {
    const dipilih: ReadonlySet<number>[] = [];
    render(<Tabel count={100_000} onSelected={(s) => dipilih.push(s)} />);
    const g = screen.getByRole("grid");
    g.focus();
    fireEvent.keyDown(g, { key: "a", ctrlKey: true });
    expect(dipilih[dipilih.length - 1].size).toBe(100_000);
    fireEvent.keyDown(g, { key: "End" });
    expect(document.getElementById(g.getAttribute("aria-activedescendant")!)).toHaveAttribute("aria-rowindex", "100001");
  });

  it("ru7_panah_dari_kotak_centang_dalam_baris_memindahkan_baris_aktif", () => {
    render(<Tabel />);
    const cek = within(baris(1)).getByRole("checkbox");
    cek.focus();
    fireEvent.keyDown(cek, { key: "ArrowDown" });
    expect(screen.getByRole("grid").getAttribute("aria-activedescendant")).toMatch(/-1$/);
    expect(document.activeElement).toBe(screen.getByRole("grid")); // fokus kembali ke tabel
  });
});
