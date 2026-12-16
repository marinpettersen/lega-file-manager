import { useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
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
  /** `listbox` (bisa dipilih, navigasi keyboard) atau `list` (hanya tampilan). */
  role?: "listbox" | "list";
  /** Baris aktif (terkontrol). Tanpa ini daftar mengurusnya sendiri. */
  activeIndex?: number;
  onActiveIndexChange?: (index: number) => void;
  /** Enter atau klik dua kali pada baris. */
  onActivate?: (index: number) => void;
  /** Baris yang ditandai terpilih (pilihan ganda). Bawaan: baris aktif. */
  isSelected?: (index: number) => boolean;
  multiselectable?: boolean;
  overscan?: number;
  className?: string;
}

/**
 * Daftar virtual (R-U7): 100 ribu baris tetap lancar karena hanya baris di layar (ditambah sedikit cadangan) yang
 * ada di DOM. `listbox` memakai `aria-activedescendant`, jadi fokus tetap di daftar dan tombol panah, Home, End,
 * PageUp/PageDown, dan Enter bekerja tanpa merender baris yang tidak terlihat.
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
  isSelected,
  multiselectable,
  overscan = 8,
  className,
}: VirtualListProps) {
  const induk = useRef<HTMLDivElement>(null);
  const idDaftar = useId();
  const [aktifSendiri, setAktifSendiri] = useState(0);
  const aktif = Math.min(Math.max(activeIndex ?? aktifSendiri, 0), Math.max(count - 1, 0));
  const interaktif = role === "listbox";

  const v = useVirtualizer({ count, getScrollElement: () => induk.current, estimateSize: () => rowHeight, overscan });

  function pindahKe(i: number) {
    if (count === 0) return;
    const baru = Math.min(Math.max(i, 0), count - 1);
    setAktifSendiri(baru);
    onActiveIndexChange?.(baru);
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
    if (!interaktif || e.ctrlKey || e.altKey || e.metaKey) return;
    const el = induk.current;
    const halaman = Math.max(1, Math.floor(((el?.clientHeight || el?.offsetHeight) ?? 0) / rowHeight) - 1);
    const langkah: Record<string, number | undefined> = {
      ArrowDown: aktif + 1,
      ArrowUp: aktif - 1,
      PageDown: aktif + halaman,
      PageUp: aktif - halaman,
      Home: 0,
      End: count - 1,
    };
    const tujuan = langkah[e.key];
    if (tujuan !== undefined) {
      e.preventDefault();
      pindahKe(tujuan);
    } else if (e.key === "Enter" && count > 0 && onActivate) {
      e.preventDefault();
      onActivate(aktif);
    }
  }

  const idBaris = (i: number) => `${idDaftar}-${i}`;
  const rowRole = interaktif ? "option" : "listitem";

  return (
    <div
      ref={induk}
      role={role}
      aria-label={label}
      aria-multiselectable={interaktif && multiselectable ? true : undefined}
      aria-activedescendant={interaktif && count > 0 ? idBaris(aktif) : undefined}
      tabIndex={interaktif ? 0 : undefined}
      onKeyDown={onKeyDown}
      className={cx("relative h-full overflow-auto rounded-card outline-none focus-visible:outline-2 focus-visible:outline-accent", className)}
    >
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {v.getVirtualItems().map((item) => (
          <div
            key={item.key}
            id={idBaris(item.index)}
            role={rowRole}
            aria-posinset={item.index + 1}
            aria-setsize={count}
            aria-selected={interaktif ? (isSelected ? isSelected(item.index) : item.index === aktif) : undefined}
            onClick={interaktif ? () => pindahKe(item.index) : undefined}
            onDoubleClick={interaktif && onActivate ? () => onActivate(item.index) : undefined}
            style={{ position: "absolute", top: 0, left: 0, width: "100%", height: rowHeight, transform: `translateY(${item.start}px)` }}
          >
            {renderRow(item.index)}
          </div>
        ))}
      </div>
    </div>
  );
}
