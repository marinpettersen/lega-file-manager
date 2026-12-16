import { useId, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { useVirtualizer, defaultRangeExtractor } from "@tanstack/react-virtual";
import { cx } from "../lib/cx";
import { ROW } from "../lib/layout";

export interface VirtualListProps {
  /** Jumlah baris seluruhnya (boleh ratusan ribu). Hanya yang terlihat yang dirender. */
  count: number;
  /** Tinggi tetap tiap baris: ROW (40) atau ROW_TWO_LINES (52). */
  rowHeight?: number;
  renderRow: (index: number) => ReactNode;
  /** Nama daftar untuk pembaca layar. */
  label: string;
  /**
   * `listbox` (daftar yang bisa dipilih), `grid` (tabel: judul kolom, baris, sel), atau `list` (hanya tampilan).
   * Satu komponen untuk semuanya; tabel File Besar memakai `grid` dengan `columns` dan `header`.
   */
  role?: "listbox" | "grid" | "list";
  /** Baris aktif (terkontrol). Tanpa ini daftar mengurusnya sendiri. */
  activeIndex?: number;
  onActiveIndexChange?: (index: number) => void;
  /** Enter atau klik dua kali pada baris. */
  onActivate?: (index: number) => void;
  /** Pilihan ganda: Spasi menandai, Shift+panah/Shift+klik memilih rentang, Ctrl+klik menandai, Ctrl+A semua. */
  multiselectable?: boolean;
  /** Baris yang terpilih (terkontrol). Tanpa ini daftar menyimpannya sendiri. */
  selected?: ReadonlySet<number>;
  onSelectedChange?: (selected: ReadonlySet<number>) => void;
  /** `grid`: nilai `grid-template-columns` untuk judul dan semua baris, mis. "40px 1fr 96px". */
  columns?: string;
  /** `grid`: sel judul kolom (`<ColumnHeader>`), di luar area gulir. */
  header?: ReactNode;
  overscan?: number;
  className?: string;
}

const NAVIGASI = new Set(["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End"]);
const KONTROL = "button, input, select, textarea, a, label, [role=button], [role=checkbox], [role=switch]";

/**
 * Daftar dan tabel virtual (R-U7): 100 ribu baris tetap lancar karena hanya baris di layar (ditambah sedikit cadangan,
 * dan selalu baris aktif) yang ada di DOM. Fokus tetap di wadah (`aria-activedescendant`), jadi panah, Home, End,
 * PageUp/PageDown, Enter, Spasi, Shift, dan Ctrl+A bekerja tanpa merender baris yang tidak terlihat. Kotak centang dan
 * tombol boleh ada di dalam baris; klik padanya tidak mengubah pilihan baris dan Spasi/Enter tetap milik kontrolnya.
 */
export function VirtualList({
  count,
  rowHeight = ROW,
  renderRow,
  label,
  role = "listbox",
  activeIndex,
  onActiveIndexChange,
  onActivate,
  multiselectable,
  selected,
  onSelectedChange,
  columns,
  header,
  overscan = 8,
  className,
}: VirtualListProps) {
  const induk = useRef<HTMLDivElement>(null);
  const wadah = useRef<HTMLDivElement>(null);
  const idDaftar = useId();
  const [aktifSendiri, setAktifSendiri] = useState(0);
  const [terpilihSendiri, setTerpilihSendiri] = useState<ReadonlySet<number>>(new Set());
  const jangkar = useRef(0);
  const grid = role === "grid";
  const interaktif = role !== "list";
  const aktif = Math.min(Math.max(activeIndex ?? aktifSendiri, 0), Math.max(count - 1, 0));
  const terpilih = selected ?? terpilihSendiri;
  const barisPertama = grid && header ? 2 : 1; // aria-rowindex baris data pertama

  const v = useVirtualizer({
    count,
    getScrollElement: () => induk.current,
    estimateSize: () => rowHeight,
    overscan,
    // Baris aktif selalu ada di DOM supaya aria-activedescendant tidak menunjuk elemen yang tidak ada.
    rangeExtractor: (range) => {
      const dasar = defaultRangeExtractor(range);
      if (count === 0 || dasar.includes(aktif)) return dasar;
      return aktif < dasar[0] ? [aktif, ...dasar] : [...dasar, aktif];
    },
  });

  function ubahPilihan(baru: Set<number>) {
    setTerpilihSendiri(baru);
    onSelectedChange?.(baru);
  }
  const rentang = (a: number, b: number) => {
    const s = new Set<number>();
    for (let i = Math.min(a, b); i <= Math.max(a, b); i++) s.add(i);
    return s;
  };

  function pindahKe(i: number, opsi: { perluas?: boolean } = {}) {
    if (count === 0) return;
    const baru = Math.min(Math.max(i, 0), count - 1);
    setAktifSendiri(baru);
    onActiveIndexChange?.(baru);
    if (multiselectable && opsi.perluas) ubahPilihan(rentang(jangkar.current, baru));
    else jangkar.current = baru;
    // Tinggi baris tetap, jadi posisi gulir dihitung langsung (scrollToIndex bawaan pustaka tidak menggulir di WebView).
    const el = induk.current;
    if (el) {
      const atas = baru * rowHeight;
      const tinggi = el.clientHeight || el.offsetHeight;
      if (atas < el.scrollTop) el.scrollTop = atas;
      else if (atas + rowHeight > el.scrollTop + tinggi) el.scrollTop = atas + rowHeight - tinggi;
    }
  }

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!interaktif || e.altKey || e.metaKey) return;
    const target = e.target as HTMLElement;
    const dalamKontrol = target !== wadah.current && target.closest(KONTROL) !== null;
    if (e.ctrlKey) {
      if (e.key.toLowerCase() === "a" && multiselectable && !dalamKontrol) {
        e.preventDefault();
        ubahPilihan(new Set(Array.from({ length: count }, (_, i) => i)));
      }
      return;
    }
    const el = induk.current;
    const halaman = Math.max(1, Math.floor(((el?.clientHeight || el?.offsetHeight) ?? 0) / rowHeight) - 1);
    if (NAVIGASI.has(e.key)) {
      const tujuan: Record<string, number> = { ArrowDown: aktif + 1, ArrowUp: aktif - 1, PageDown: aktif + halaman, PageUp: aktif - halaman, Home: 0, End: count - 1 };
      e.preventDefault();
      pindahKe(tujuan[e.key], { perluas: e.shiftKey });
      if (dalamKontrol) wadah.current?.focus(); // fokus kembali ke tabel agar panah berikutnya tetap bekerja
      return;
    }
    // Spasi dan Enter milik kontrol di dalam baris (kotak centang, tombol).
    if (dalamKontrol) return;
    if (e.key === " " && multiselectable && count > 0) {
      e.preventDefault();
      const s = new Set(terpilih);
      if (s.has(aktif)) s.delete(aktif);
      else s.add(aktif);
      jangkar.current = aktif;
      ubahPilihan(s);
    } else if (e.key === "Enter" && count > 0 && onActivate) {
      e.preventDefault();
      onActivate(aktif);
    }
  }

  function onKlikBaris(e: MouseEvent<HTMLDivElement>, i: number) {
    if (!interaktif) return;
    const dariKontrol = (e.target as HTMLElement).closest(KONTROL) !== null;
    setAktifSendiri(i);
    onActiveIndexChange?.(i);
    if (dariKontrol) return; // kotak centang dan tombol mengurus dirinya sendiri; pilihan baris tidak berubah
    if (!multiselectable) return;
    if (e.shiftKey) ubahPilihan(rentang(jangkar.current, i));
    else if (e.ctrlKey || e.metaKey) {
      const s = new Set(terpilih);
      if (s.has(i)) s.delete(i);
      else s.add(i);
      jangkar.current = i;
      ubahPilihan(s);
    } else {
      jangkar.current = i;
      ubahPilihan(new Set([i]));
    }
  }

  const idBaris = (i: number) => `${idDaftar}-${i}`;
  const peranBaris = grid ? "row" : interaktif ? "option" : "listitem";
  const gayaKolom = grid && columns ? ({ display: "grid", gridTemplateColumns: columns } as const) : undefined;

  return (
    <div
      ref={wadah}
      role={role}
      aria-label={label}
      aria-multiselectable={interaktif && multiselectable ? true : undefined}
      aria-rowcount={grid ? count + (header ? 1 : 0) : undefined}
      aria-activedescendant={interaktif && count > 0 ? idBaris(aktif) : undefined}
      tabIndex={interaktif ? 0 : undefined}
      onKeyDown={onKeyDown}
      className={cx("group flex h-full flex-col overflow-hidden rounded-card outline-none focus-visible:outline-2 focus-visible:outline-accent", className)}
    >
      {grid && header ? (
        <div role="row" aria-rowindex={1} style={gayaKolom} className="h-10 shrink-0 items-center border-b border-line bg-card px-4 text-small text-sec">
          {header}
        </div>
      ) : null}
      <div ref={induk} data-gulir role={grid ? "rowgroup" : undefined} className="relative min-h-0 flex-1 overflow-auto">
        <div style={{ height: v.getTotalSize(), position: "relative" }}>
          {v.getVirtualItems().map((item) => (
            <div
              key={item.key}
              id={idBaris(item.index)}
              role={peranBaris}
              aria-posinset={grid ? undefined : item.index + 1}
              aria-setsize={grid ? undefined : count}
              aria-rowindex={grid ? item.index + barisPertama : undefined}
              aria-selected={interaktif ? (multiselectable ? terpilih.has(item.index) : item.index === aktif) : undefined}
              onClick={interaktif ? (e) => onKlikBaris(e, item.index) : undefined}
              onDoubleClick={interaktif && onActivate ? () => onActivate(item.index) : undefined}
              style={{ ...gayaKolom, position: "absolute", top: 0, left: 0, width: "100%", height: rowHeight, transform: `translateY(${item.start}px)` }}
              className={cx(
                interaktif && "items-center px-4",
                interaktif && (multiselectable ? terpilih.has(item.index) : item.index === aktif) && "bg-raised",
                interaktif && item.index === aktif && "group-focus-visible:ring-2 group-focus-visible:ring-inset group-focus-visible:ring-accent",
              )}
            >
              {renderRow(item.index)}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

/** Sel tabel (`role="gridcell"`). */
export function GridCell({ children, className }: { children?: ReactNode; className?: string }) {
  return (
    <div role="gridcell" className={cx("flex min-w-0 items-center text-body text-text", className)}>
      {children}
    </div>
  );
}

/** Judul kolom. Dengan `onSort`, judul menjadi tombol dan memuat `aria-sort` sesuai `sort`. */
export function ColumnHeader({ children, sort, onSort, className }: { children: ReactNode; sort?: "asc" | "desc" | null; onSort?: () => void; className?: string }) {
  const aria = sort === "asc" ? "ascending" : sort === "desc" ? "descending" : undefined;
  return (
    <div role="columnheader" aria-sort={aria} className={cx("flex min-w-0 items-center", className)}>
      {onSort ? (
        <button type="button" onClick={onSort} className="inline-flex items-center gap-1 rounded-control text-small text-sec hover:text-text">
          {children}
          {sort === "asc" ? <ChevronUp aria-hidden="true" size={14} /> : sort === "desc" ? <ChevronDown aria-hidden="true" size={14} /> : null}
        </button>
      ) : (
        children
      )}
    </div>
  );
}
