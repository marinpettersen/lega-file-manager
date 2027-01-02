import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { useCallback, useState } from "react";
import { ColumnHeader, GridCell, usePilihan, VirtualList } from "../components/VirtualList";
import { Checkbox } from "../components/Checkbox";

type Kunci = string | number;

function Daftar({ count, onActivate }: { count: number; onActivate?: (i: number) => void }) {
  const [aktif, setAktif] = useState<Kunci>(0);
  return (
    <VirtualList
      label="Hasil uji"
      count={count}
      rowHeight={40}
      getKey={(i) => i}
      activeKey={aktif}
      onActiveKeyChange={setAktif}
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
    expect(onActivate).toHaveBeenCalledWith(99999, 99999);
    fireEvent.keyDown(lb, { key: "Home" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-0$/);
    fireEvent.keyDown(lb, { key: "ArrowUp" });
    expect(lb.getAttribute("aria-activedescendant")).toMatch(/-0$/);
  });

  it("ru7_elemen_aktif_selalu_ada_di_dom_walau_di_luar_jendela_gulir", () => {
    render(<Daftar count={100_000} />);
    const lb = screen.getByRole("listbox");
    fireEvent.keyDown(lb, { key: "End" });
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
    expect(onActivate).toHaveBeenCalledWith(3, 3);
  });
});

interface Item {
  id: string;
  nama: string;
}
const buat = (n: number): Item[] => Array.from({ length: n }, (_, i) => ({ id: `f${i + 1}`, nama: `Berkas ${i + 1}` }));
const urutan = (s: ReadonlySet<Kunci>) => Array.from(s).map(String).sort((a, b) => Number(a.slice(1)) - Number(b.slice(1)));

function Tabel({ items, onSelected, onActive }: { items: Item[]; onSelected?: (s: ReadonlySet<Kunci>) => void; onActive?: (k: Kunci) => void }) {
  const [aktif, setAktif] = useState<Kunci | undefined>(items[0]?.id);
  const [dipilih, setDipilih] = useState<ReadonlySet<Kunci>>(new Set());
  function ubah(s: ReadonlySet<Kunci>) {
    setDipilih(s);
    onSelected?.(s);
  }
  return (
    <VirtualList
      label="Tabel File Besar"
      role="grid"
      multiselectable
      count={items.length}
      getKey={(i) => items[i].id}
      columns="40px 1fr 80px 120px"
      header={
        <>
          <ColumnHeader>Pilih</ColumnHeader>
          <ColumnHeader sort="desc" onSort={() => {}}>Ukuran</ColumnHeader>
          <ColumnHeader>Aksi</ColumnHeader>
          <ColumnHeader>Catatan</ColumnHeader>
        </>
      }
      activeKey={aktif}
      onActiveKeyChange={(k) => {
        setAktif(k);
        onActive?.(k);
      }}
      selected={dipilih}
      onSelectedChange={ubah}
      renderRow={(i) => (
        <>
          <GridCell>
            <Checkbox
              ariaLabel={`Pilih ${items[i].nama}`}
              checked={dipilih.has(items[i].id)}
              onChange={(c) => {
                const s = new Set(dipilih);
                if (c) s.add(items[i].id);
                else s.delete(items[i].id);
                ubah(s);
              }}
            />
          </GridCell>
          <GridCell>{items[i].nama}</GridCell>
          <GridCell>
            <button>Buka {i + 1}</button>
          </GridCell>
          <GridCell>
            <input aria-label={`Catatan ${items[i].nama}`} />
            <select aria-label={`Jenis ${items[i].nama}`}><option>a</option><option>b</option></select>
          </GridCell>
        </>
      )}
    />
  );
}

const baris = (nama: string) => screen.getByText(nama, { selector: "[role=gridcell]" }).closest("[role=row]") as HTMLElement;

describe("VirtualList (tabel dan pilihan ganda berbasis kunci)", () => {
  it("ru7_peran_grid_header_kolom_baris_dan_sel_dan_header_ikut_lebar_gulir", () => {
    render(<Tabel items={buat(100_000)} />);
    const g = screen.getByRole("grid", { name: "Tabel File Besar" });
    expect(g).toHaveAttribute("aria-rowcount", "100001");
    expect(g).toHaveAttribute("aria-multiselectable", "true");
    const judul = within(g).getAllByRole("columnheader");
    expect(judul.map((h) => h.textContent)).toEqual(["Pilih", "Ukuran", "Aksi", "Catatan"]);
    expect(judul[1]).toHaveAttribute("aria-sort", "descending");
    const barisJudul = judul[0].closest("[role=row]") as HTMLElement;
    expect(barisJudul).toHaveAttribute("aria-rowindex", "1");
    // Judul berada di dalam wadah gulir (lengket) supaya lebarnya sama dengan baris saat ada bilah gulir.
    expect(barisJudul.closest("[data-gulir]")).not.toBeNull();
    expect(barisJudul.className).toMatch(/\bsticky\b/);
    const b1 = baris("Berkas 1");
    expect(b1).toHaveAttribute("aria-rowindex", "2");
    expect(within(b1).getAllByRole("gridcell")).toHaveLength(4);
    expect(screen.getAllByRole("row").length).toBeLessThan(60);
  });

  it("ru7_pilihan_berbasis_kunci_bertahan_saat_diurutkan_ulang", () => {
    const sel: ReadonlySet<Kunci>[] = [];
    // 12 baris: semuanya ikut dirender (jendela 400 px + cadangan), jadi urutan mana pun bisa diperiksa.
    const { rerender } = render(<Tabel items={buat(12)} onSelected={(s) => sel.push(s)} />);
    fireEvent.click(within(baris("Berkas 3")).getByRole("checkbox"));
    fireEvent.click(within(baris("Berkas 5")).getByRole("checkbox"));
    expect(urutan(sel[sel.length - 1])).toEqual(["f3", "f5"]);
    const n = sel.length;
    rerender(<Tabel items={buat(12).reverse()} onSelected={(s) => sel.push(s)} />); // urut menurun: indeks berubah total
    expect(baris("Berkas 3")).toHaveAttribute("aria-selected", "true");
    expect(baris("Berkas 5")).toHaveAttribute("aria-selected", "true");
    expect(baris("Berkas 4")).toHaveAttribute("aria-selected", "false");
    expect(within(baris("Berkas 3")).getByRole("checkbox")).toBeChecked();
    expect(sel.length).toBe(n); // tidak ada perubahan pilihan karena semua item masih ada
  });

  it("ru7_item_yang_disaring_atau_dihapus_keluar_dari_pilihan", () => {
    const sel: ReadonlySet<Kunci>[] = [];
    const semua = buat(20);
    const { rerender } = render(<Tabel items={semua} onSelected={(s) => sel.push(s)} />);
    for (const n of [3, 5, 9]) fireEvent.click(within(baris(`Berkas ${n}`)).getByRole("checkbox"));
    expect(urutan(sel[sel.length - 1])).toEqual(["f3", "f5", "f9"]);
    // Disaring: hanya berkas bernomor ganjil > 4 yang tampil.
    rerender(<Tabel items={semua.filter((x) => Number(x.id.slice(1)) > 4)} onSelected={(s) => sel.push(s)} />);
    expect(urutan(sel[sel.length - 1])).toEqual(["f5", "f9"]); // f3 tersaring: keluar dari pilihan
    // Dihapus: f5 dihapus dari daftar.
    rerender(<Tabel items={semua.filter((x) => Number(x.id.slice(1)) > 4 && x.id !== "f5")} onSelected={(s) => sel.push(s)} />);
    expect(urutan(sel[sel.length - 1])).toEqual(["f9"]);
    // Daftar kosong: pilihan kosong.
    rerender(<Tabel items={[]} onSelected={(s) => sel.push(s)} />);
    expect(sel[sel.length - 1].size).toBe(0);
  });

  it("ru7_rentang_shift_dihitung_pada_urutan_sekarang_setelah_diurutkan", () => {
    const sel: ReadonlySet<Kunci>[] = [];
    const { rerender } = render(<Tabel items={buat(20)} onSelected={(s) => sel.push(s)} />);
    fireEvent.click(screen.getByText("Berkas 3")); // jangkar f3 (indeks 2)
    rerender(<Tabel items={buat(20).reverse()} onSelected={(s) => sel.push(s)} />); // f3 kini di indeks 17
    fireEvent.click(screen.getByText("Berkas 15"), { shiftKey: true }); // f15 di indeks 5
    expect(urutan(sel[sel.length - 1])).toEqual(Array.from({ length: 13 }, (_, i) => `f${i + 3}`)); // f3..f15
  });

  it("ru7_baris_aktif_mengikuti_item_yang_sama_setelah_diurutkan_dan_pindah_bila_dihapus", () => {
    const aktif: Kunci[] = [];
    const semua = buat(20);
    const { rerender } = render(<Tabel items={semua} onActive={(k) => aktif.push(k)} />);
    fireEvent.click(screen.getByText("Berkas 4"));
    const grid = () => screen.getByRole("grid");
    const teksAktif = () => document.getElementById(grid().getAttribute("aria-activedescendant")!)!.textContent;
    expect(teksAktif()).toContain("Berkas 4");
    rerender(<Tabel items={buat(20).reverse()} onActive={(k) => aktif.push(k)} />);
    expect(teksAktif()).toContain("Berkas 4"); // item yang sama, indeks berbeda
    const n = aktif.length;
    rerender(<Tabel items={semua.filter((x) => x.id !== "f4")} onActive={(k) => aktif.push(k)} />);
    expect(aktif.length).toBeGreaterThan(n); // baris aktif dihapus: berpindah ke tetangga dan dilaporkan
    expect(document.getElementById(grid().getAttribute("aria-activedescendant")!)).not.toBeNull();
  });

  it("ru7_kotak_centang_dan_tombol_di_dalam_baris_bekerja_tanpa_mengubah_pilihan_baris_lain", () => {
    const dipilih: ReadonlySet<Kunci>[] = [];
    render(<Tabel items={buat(200)} onSelected={(s) => dipilih.push(s)} />);
    fireEvent.click(within(baris("Berkas 3")).getByRole("checkbox"));
    fireEvent.click(within(baris("Berkas 5")).getByRole("checkbox"));
    expect(urutan(dipilih[dipilih.length - 1])).toEqual(["f3", "f5"]);
    fireEvent.click(within(baris("Berkas 8")).getByRole("button"));
    expect(urutan(dipilih[dipilih.length - 1])).toEqual(["f3", "f5"]);
    expect(baris("Berkas 3")).toHaveAttribute("aria-selected", "true");
    expect(baris("Berkas 4")).toHaveAttribute("aria-selected", "false");
    const n = dipilih.length;
    fireEvent.keyDown(within(baris("Berkas 3")).getByRole("checkbox"), { key: " " });
    expect(dipilih.length).toBe(n);
  });

  it("ru7_spasi_menandai_baris_aktif_shift_panah_memperluas_rentang_ctrl_a_semua", () => {
    const dipilih: ReadonlySet<Kunci>[] = [];
    render(<Tabel items={buat(200)} onSelected={(s) => dipilih.push(s)} />);
    const g = screen.getByRole("grid");
    g.focus();
    const terakhir = () => urutan(dipilih[dipilih.length - 1]);
    fireEvent.keyDown(g, { key: " " });
    expect(terakhir()).toEqual(["f1"]);
    fireEvent.keyDown(g, { key: " " });
    expect(terakhir()).toEqual([]);
    fireEvent.keyDown(g, { key: "ArrowDown" });
    fireEvent.keyDown(g, { key: "ArrowDown" }); // aktif f3, jangkar f3
    fireEvent.keyDown(g, { key: "ArrowDown", shiftKey: true });
    fireEvent.keyDown(g, { key: "ArrowDown", shiftKey: true });
    expect(terakhir()).toEqual(["f3", "f4", "f5"]);
    fireEvent.keyDown(g, { key: "ArrowUp", shiftKey: true });
    expect(terakhir()).toEqual(["f3", "f4"]);
    fireEvent.keyDown(g, { key: "End", shiftKey: true });
    expect(terakhir()[0]).toBe("f3");
    expect(terakhir()[terakhir().length - 1]).toBe("f200");
    fireEvent.keyDown(g, { key: "a", ctrlKey: true });
    expect(terakhir()).toHaveLength(200);
  });

  it("ru7_klik_shift_klik_dan_ctrl_klik_pada_baris", () => {
    const dipilih: ReadonlySet<Kunci>[] = [];
    render(<Tabel items={buat(200)} onSelected={(s) => dipilih.push(s)} />);
    const terakhir = () => urutan(dipilih[dipilih.length - 1]);
    fireEvent.click(screen.getByText("Berkas 3"));
    expect(terakhir()).toEqual(["f3"]);
    fireEvent.click(screen.getByText("Berkas 7"), { shiftKey: true });
    expect(terakhir()).toEqual(["f3", "f4", "f5", "f6", "f7"]);
    fireEvent.click(screen.getByText("Berkas 10"), { ctrlKey: true });
    expect(terakhir()).toEqual(["f3", "f4", "f5", "f6", "f7", "f10"]);
    fireEvent.click(screen.getByText("Berkas 10"), { ctrlKey: true });
    expect(terakhir()).toEqual(["f3", "f4", "f5", "f6", "f7"]);
    fireEvent.click(screen.getByText("Berkas 12"));
    expect(terakhir()).toEqual(["f12"]);
  });

  it("ru7_ctrl_a_seratus_ribu_baris_cepat_dan_elemen_aktif_ada_di_dom", () => {
    const dipilih: ReadonlySet<Kunci>[] = [];
    render(<Tabel items={buat(100_000)} onSelected={(s) => dipilih.push(s)} />);
    const g = screen.getByRole("grid");
    g.focus();
    const mulai = performance.now();
    fireEvent.keyDown(g, { key: "a", ctrlKey: true });
    expect(performance.now() - mulai).toBeLessThan(1500);
    expect(dipilih[dipilih.length - 1].size).toBe(100_000);
    fireEvent.keyDown(g, { key: "End" });
    expect(document.getElementById(g.getAttribute("aria-activedescendant")!)).toHaveAttribute("aria-rowindex", "100001");
  });

  it("ru7_panah_dari_kotak_centang_dalam_baris_memindahkan_baris_aktif", () => {
    render(<Tabel items={buat(200)} />);
    const cek = within(baris("Berkas 1")).getByRole("checkbox");
    cek.focus();
    fireEvent.keyDown(cek, { key: "ArrowDown" });
    expect(screen.getByRole("grid").getAttribute("aria-activedescendant")).toMatch(/-1$/);
    expect(document.activeElement).toBe(screen.getByRole("grid"));
  });

  it("ru7_panah_home_end_spasi_di_kolom_teks_atau_pilihan_dalam_baris_milik_kontrol_itu", () => {
    const aktif: Kunci[] = [];
    const sel: ReadonlySet<Kunci>[] = [];
    render(<Tabel items={buat(200)} onActive={(k) => aktif.push(k)} onSelected={(s) => sel.push(s)} />);
    const kolom = within(baris("Berkas 2")).getByLabelText("Catatan Berkas 2");
    const pilih = within(baris("Berkas 2")).getByLabelText("Jenis Berkas 2");
    for (const el of [kolom, pilih]) {
      el.focus();
      for (const key of ["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", "Home", "End", "PageDown", " ", "Enter"]) {
        const dibatalkan = !fireEvent.keyDown(el, { key });
        expect(dibatalkan, `${el.tagName} ${key}`).toBe(false); // tidak di-preventDefault: bawaan kontrol tetap jalan
      }
      fireEvent.keyDown(el, { key: "a", ctrlKey: true });
      expect(document.activeElement).toBe(el); // fokus tidak dicuri
    }
    expect(aktif).toEqual([]);
    expect(sel).toEqual([]);
  });
});

function LayarDenganKosong({ items, onAksi }: { items: Item[]; onAksi: (k: Kunci[]) => void }) {
  const getKey = useCallback((i: number) => items[i].id, [items]);
  const pilihan = usePilihan(items.length, getKey);
  return (
    <>
      <button onClick={() => onAksi(Array.from(pilihan.selected))}>Hapus</button>
      {items.length === 0 ? (
        <p>Tidak ada hasil</p>
      ) : (
        <VirtualList label="Hasil" count={items.length} getKey={getKey} multiselectable {...pilihan} renderRow={(i) => <span>{items[i].nama}</span>} />
      )}
    </>
  );
}

describe("usePilihan", () => {
  it("ru7_pilihan_tidak_tersisa_saat_layar_mengganti_daftar_dengan_keadaan_kosong", () => {
    const aksi: Kunci[][] = [];
    const semua = buat(5);
    const pasang = (items: Item[]) => <LayarDenganKosong items={items} onAksi={(k) => aksi.push(k)} />;
    const { rerender } = render(pasang(semua));
    fireEvent.click(screen.getByText("Berkas 2"));
    fireEvent.click(screen.getByText("Berkas 4"), { ctrlKey: true });
    fireEvent.click(screen.getByText("Hapus"));
    expect(aksi.at(-1)).toEqual(["f2", "f4"]);
    rerender(pasang(semua.slice(2))); // f2 tersaring
    fireEvent.click(screen.getByText("Hapus"));
    expect(aksi.at(-1)).toEqual(["f4"]);
    rerender(pasang([])); // daftar tidak dirender sama sekali
    fireEvent.click(screen.getByText("Hapus"));
    expect(aksi.at(-1)).toEqual([]);
    rerender(pasang(semua)); // yang sudah keluar tidak hidup lagi
    fireEvent.click(screen.getByText("Hapus"));
    expect(aksi.at(-1)).toEqual([]);
  });
});

describe("VirtualList: baris yang belum dimuat", () => {
  function Sebagian({ muat = 3, onPilih, onAktif, onTunggu, onBuka }: { muat?: number; onPilih?: (s: ReadonlySet<Kunci>) => void; onAktif?: (k: Kunci) => void; onTunggu?: (i: number) => void; onBuka?: () => void }) {
    const getKey = useCallback((i: number) => (i < muat ? `k${i}` : null), [muat]);
    const [pilih, setPilih] = useState<ReadonlySet<Kunci>>(new Set());
    return (
      <VirtualList
        label="Sebagian"
        count={10}
        getKey={getKey}
        multiselectable
        selected={pilih}
        onSelectedChange={(s) => (setPilih(s), onPilih?.(s))}
        onActiveKeyChange={onAktif}
        onActivePending={onTunggu}
        onActivate={onBuka}
        renderRow={(i) => <span>{i < muat ? `Baris ${i}` : "Memuat"}</span>}
      />
    );
  }

  it("ru7_placeholder_tidak_bisa_dipilih_atau_diaktifkan", () => {
    const [onPilih, onAktif, onTunggu, onBuka] = [vi.fn(), vi.fn(), vi.fn(), vi.fn()];
    const r = render(<Sebagian {...{ onPilih, onAktif, onTunggu, onBuka }} />);
    const lb = screen.getByRole("listbox");
    fireEvent.keyDown(lb, { key: "End" });
    expect(onTunggu).toHaveBeenLastCalledWith(9);
    expect(onAktif).not.toHaveBeenCalled();
    fireEvent.keyDown(lb, { key: " " });
    fireEvent.keyDown(lb, { key: "Enter" });
    fireEvent.click(screen.getAllByRole("option")[5]);
    fireEvent.doubleClick(screen.getAllByRole("option")[5]);
    expect(onPilih).not.toHaveBeenCalled();
    expect(onBuka).not.toHaveBeenCalled();
    for (const o of screen.getAllByRole("option").slice(3)) expect(o).toHaveAttribute("aria-selected", "false");
    // Daftar tidak mengingat posisi untuk dilaporkan belakangan: halaman yang datang bukan pilihan pengguna.
    fireEvent.keyDown(lb, { key: "End" });
    r.rerender(<Sebagian {...{ onPilih, onAktif, onTunggu, onBuka }} muat={10} />);
    expect(onAktif).not.toHaveBeenCalled();
  });

  it("ru7_ctrl_a_dan_rentang_yang_memuat_placeholder_ditolak_terang_terangan", () => {
    const onPilih = vi.fn();
    render(<Sebagian onPilih={onPilih} />);
    const lb = screen.getByRole("listbox");
    fireEvent.keyDown(lb, { key: "a", ctrlKey: true });
    expect(onPilih).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveTextContent("belum dimuat");
    fireEvent.keyDown(lb, { key: "End", shiftKey: true });
    expect(onPilih).not.toHaveBeenCalled();
    fireEvent.keyDown(lb, { key: "Home" });
    fireEvent.keyDown(lb, { key: "ArrowDown", shiftKey: true });
    expect([...onPilih.mock.lastCall![0]]).toEqual(["k0", "k1"]);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("ru4_baris_fokus_bergaris_putus_dan_daftar_tidak_mematikan_outline", () => {
    render(<Sebagian />);
    const lb = screen.getByRole("listbox");
    expect(lb).not.toHaveClass("outline-none");
    expect(screen.getAllByRole("option")[0]).toHaveClass("group-focus-visible:outline-dashed", "group-focus-visible:outline-2", "group-focus-visible:outline-text");
  });
});

describe("VirtualList: posisi dikendalikan layar", () => {
  it("ru7_tanpa_pilihan_tidak_ada_sorot_enter_diam_dan_panah_memilih_baris_kursor", () => {
    const [onAktif, onBuka] = [vi.fn(), vi.fn()];
    const getKey = (i: number) => `k${i}`;
    const gambar = (activeIndex: number | null) => <VirtualList label="Kendali" count={10} getKey={getKey} activeIndex={activeIndex} onActiveKeyChange={onAktif} onActivate={onBuka} renderRow={(i) => <span>{i}</span>} />;
    const r = render(gambar(3));
    const lb = screen.getByRole("listbox");
    r.rerender(gambar(null));
    expect(screen.getAllByRole("option").filter((o) => o.getAttribute("aria-selected") === "true")).toEqual([]);
    expect(lb).not.toHaveAttribute("aria-activedescendant");
    fireEvent.keyDown(lb, { key: "Enter" });
    expect(onBuka).not.toHaveBeenCalled();
    expect(onAktif).not.toHaveBeenCalled();
    fireEvent.keyDown(lb, { key: "ArrowDown" });
    expect(onAktif).toHaveBeenLastCalledWith("k3", 3);
  });
});
