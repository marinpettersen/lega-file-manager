import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { useVirtualizer, defaultRangeExtractor } from "@tanstack/react-virtual";
import { cx } from "../lib/cx";
import { ROW } from "../lib/layout";
import { isTypingTarget } from "../lib/shortcuts";

export type Kunci = string | number;

export interface VirtualListProps {
  /**
   * Jumlah baris yang SUDAH DIMUAT dan bisa dirender (boleh ratusan ribu), bukan total di server. Hanya yang terlihat
   * yang dirender. Bila layar mengganti daftar dengan keadaan kosong, pakai `usePilihan` supaya pilihan ikut bersih.
   */
  count: number;
  /** Tinggi tetap tiap baris: ROW (40) atau ROW_TWO_LINES (52). */
  rowHeight?: number;
  renderRow: (index: number) => ReactNode;
  /**
   * Kunci stabil tiap baris (id node atau path), BUKAN indeks. Baris aktif, jangkar, dan pilihan disimpan menurut kunci,
   * jadi tetap menunjuk item yang sama setelah daftar diurutkan atau disaring. Bungkus dengan `useCallback` terhadap
   * datanya: identitasnya berubah tepat saat daftar berubah, dan pemangkasan pilihan hanya berjalan saat itu.
   */
  getKey: (index: number) => Kunci | null;
  /**
   * `getKey` mengembalikan `null` untuk baris yang belum dimuat (placeholder). Baris itu tidak bisa dipilih atau
   * diaktifkan lewat Enter/klik dua kali; posisinya tetap bisa dituju (`onActivePending`). Daftar tidak melaporkan
   * apa pun saat barisnya kemudian dimuat: menyelesaikan pilihan itu urusan layar. Ctrl+A atau rentang Shift yang melewatinya ditolak dengan pemberitahuan.
   */
  onActivePending?: (index: number) => void;
  /**
   * Posisi baris aktif, dikendalikan penuh oleh layar (pakai ini, bukan `activeKey`, bila barisnya bisa belum dimuat).
   * `null` = tidak ada yang dipilih: tanpa sorot, Enter dan Spasi diam, panah mulai dari posisi terakhir. Daftar tidak
   * pernah melapor sendiri; `onActiveKeyChange` dan `onActivePending` hanya datang dari tindakan pengguna.
   */
  activeIndex?: number | null;
  /** Nama daftar untuk pembaca layar. */
  label: string;
  /**
   * `listbox` (daftar yang bisa dipilih), `grid` (tabel: judul kolom, baris, sel), atau `list` (hanya tampilan).
   * Satu komponen untuk semuanya; tabel File Besar memakai `grid` dengan `columns` dan `header`.
   */
  role?: "listbox" | "grid" | "list";
  /** Kunci baris aktif (terkontrol). Tanpa ini daftar mengurusnya sendiri. */
  activeKey?: Kunci;
  /** Dipanggil saat baris aktif berubah, termasuk saat baris aktif hilang dari daftar (berpindah ke tetangga). */
  onActiveKeyChange?: (key: Kunci, index: number) => void;
  /** Enter atau klik dua kali pada baris. */
  onActivate?: (index: number, key: Kunci) => void;
  /** Pilihan ganda: Spasi menandai, Shift+panah/Shift+klik memilih rentang, Ctrl+klik menandai, Ctrl+A semua. */
  multiselectable?: boolean;
  /** Kunci yang terpilih (terkontrol). Kunci yang hilang dari daftar dipangkas otomatis lewat `onSelectedChange`. */
  selected?: ReadonlySet<Kunci>;
  onSelectedChange?: (selected: ReadonlySet<Kunci>) => void;
  /** `grid`: nilai `grid-template-columns` untuk judul dan semua baris, mis. "40px 1fr 96px". */
  columns?: string;
  /** `grid`: sel judul kolom (`<ColumnHeader>`); lengket di atas dan memakai lebar yang sama dengan baris. */
  header?: ReactNode;
  overscan?: number;
  className?: string;
  /** Baris aktif juga diberi garis tepi tebal (R-8). */
  tandaiTepi?: boolean;
  /** Bila diisi, daftar menggulir ke baris aktif tiap nilai ini atau baris aktif berubah, juga tanpa keyboard. */
  gulirKe?: unknown;
  /** Indeks baris yang sedang dirender, untuk memuat datanya per halaman. */
  onTampil?: (indeks: number[]) => void;
}

const NAVIGASI = new Set(["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End"]);
const KONTROL = "button, input, select, textarea, a, label, [role=button], [role=checkbox], [role=switch]";

/**
 * Daftar dan tabel virtual (R-U7): 100 ribu baris tetap lancar karena hanya baris di layar (ditambah sedikit cadangan,
 * dan selalu baris aktif) yang ada di DOM. Fokus tetap di wadah (`aria-activedescendant`), jadi panah, Home, End,
 * PageUp/PageDown, Enter, Spasi, Shift, dan Ctrl+A bekerja tanpa merender baris yang tidak terlihat. Kotak centang dan
 * tombol boleh ada di dalam baris; klik padanya tidak mengubah pilihan baris dan Spasi/Enter tetap milik kontrolnya.
 * Panah, Home, End, dan Ctrl+A di kolom teks atau pilihan di dalam baris adalah milik kontrol itu.
 */
export function VirtualList({
  count,
  rowHeight = ROW,
  renderRow,
  getKey,
  label,
  role = "listbox",
  activeKey,
  onActiveKeyChange,
  onActivate,
  onActivePending,
  activeIndex,
  multiselectable,
  selected,
  onSelectedChange,
  columns,
  header,
  overscan = 8,
  className,
  tandaiTepi,
  gulirKe,
  onTampil,
}: VirtualListProps) {
  const induk = useRef<HTMLDivElement>(null);
  const wadah = useRef<HTMLDivElement>(null);
  const idDaftar = useId();
  const [aktifSendiri, setAktifSendiri] = useState<Kunci | undefined>(undefined);
  const [terpilihSendiri, setTerpilihSendiri] = useState<ReadonlySet<Kunci>>(new Set());
  const jangkar = useRef<Kunci | undefined>(undefined);
  const indeksTerakhir = useRef(0);
  // Posisi tanpa kunci pun harus memicu render: baris aktifnya pindah.
  const [, setPosisi] = useState(0);
  const [pesan, setPesan] = useState<string | null>(null);
  const grid = role === "grid";
  const interaktif = role !== "list";
  const adaJudul = grid && header !== undefined;
  const margin = adaJudul ? ROW : 0;
  const dikendalikan = activeIndex !== undefined;
  const adaSorot = activeIndex !== null;
  const kunciAktif = dikendalikan ? undefined : (activeKey ?? aktifSendiri);
  const terpilih = selected ?? terpilihSendiri;
  const barisPertama = adaJudul ? 2 : 1; // aria-rowindex baris data pertama

  /** Indeks sekarang milik sebuah kunci, atau -1. Jalur cepat: indeks terakhir yang diketahui; selebihnya satu pindaian. */
  const peta = useMemo(() => {
    let m: Map<Kunci, number> | null = null;
    return () => {
      if (!m) {
        m = new Map();
        for (let i = 0; i < count; i++) {
          const k = getKey(i);
          if (k !== null) m.set(k, i);
        }
      }
      return m;
    };
  }, [count, getKey]);
  const cariIndeks = (kunci: Kunci | undefined): number => {
    if (kunci === undefined || count === 0) return -1;
    const t = indeksTerakhir.current;
    if (t < count && getKey(t) === kunci) return t;
    return peta().get(kunci) ?? -1;
  };

  const adaIndeks = cariIndeks(kunciAktif);
  // Baris aktif yang hilang jatuh ke tetangga pada posisi lama; efek di bawah melaporkannya.
  const aktif = adaIndeks >= 0 ? adaIndeks : Math.min(Math.max(activeIndex ?? indeksTerakhir.current, 0), Math.max(count - 1, 0));
  indeksTerakhir.current = aktif;

  const v = useVirtualizer({
    count,
    getScrollElement: () => induk.current,
    estimateSize: () => rowHeight,
    overscan,
    scrollMargin: margin,
    // Baris aktif selalu ada di DOM supaya aria-activedescendant tidak menunjuk elemen yang tidak ada.
    rangeExtractor: (range) => {
      const dasar = defaultRangeExtractor(range);
      if (count === 0 || dasar.includes(aktif)) return dasar;
      return aktif < dasar[0] ? [aktif, ...dasar] : [...dasar, aktif];
    },
  });

  function ubahPilihan(baru: ReadonlySet<Kunci>) {
    setTerpilihSendiri(baru);
    onSelectedChange?.(baru);
  }
  function setAktifKunci(i: number): Kunci | null {
    const k = getKey(i);
    indeksTerakhir.current = i;
    setAktifSendiri(k ?? undefined);
    setPosisi(i);
    if (k === null) onActivePending?.(i);
    else onActiveKeyChange?.(k, i);
    return k;
  }
  /** Kunci semua baris di rentang; `null` bila ada yang belum dimuat (pilihan tidak boleh mengaku memuatnya). */
  function kunciRentang(a: number, b: number, penolakan: string): Set<Kunci> | null {
    const s = new Set<Kunci>();
    for (let i = Math.min(a, b); i <= Math.max(a, b); i++) {
      const k = getKey(i);
      if (k === null) {
        setPesan(penolakan);
        return null;
      }
      s.add(k);
    }
    setPesan(null);
    return s;
  }
  const pilihRentang = (a: number, b: number) => {
    const s = kunciRentang(a, b, "Rentang itu memuat baris yang belum dimuat, jadi tidak dipilih.");
    if (s) ubahPilihan(s);
  };
  const indeksJangkar = () => {
    const i = cariIndeks(jangkar.current);
    return i >= 0 ? i : aktif;
  };

  // Daftar berubah (urut, saring, hapus): kunci yang hilang keluar dari pilihan, jangkar, dan baris aktif.
  useEffect(() => {
    if (terpilih.size > 0) {
      const ada = new Set<Kunci>();
      for (let i = 0; i < count; i++) {
        const k = getKey(i);
        if (k !== null) ada.add(k);
      }
      const baru = new Set<Kunci>();
      terpilih.forEach((k) => ada.has(k) && baru.add(k));
      if (baru.size !== terpilih.size) ubahPilihan(baru);
    }
    if (jangkar.current !== undefined && cariIndeks(jangkar.current) < 0) jangkar.current = undefined;
    if (count > 0 && kunciAktif !== undefined && cariIndeks(kunciAktif) < 0) setAktifKunci(aktif);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [count, getKey]);

  function pindahKe(i: number, opsi: { perluas?: boolean } = {}) {
    if (count === 0) return;
    const baru = Math.min(Math.max(i, 0), count - 1);
    const k = setAktifKunci(baru);
    if (multiselectable && opsi.perluas) pilihRentang(indeksJangkar(), baru);
    else if (k !== null) {
      jangkar.current = k;
      setPesan(null);
    }
    gulirKeBaris(baru);
  }

  // Tinggi baris tetap, jadi posisi gulir dihitung langsung (scrollToIndex bawaan pustaka tidak menggulir di WebView).
  function gulirKeBaris(i: number) {
    const el = induk.current;
    if (!el) return;
    const atas = i * rowHeight;
    const tinggi = (el.clientHeight || el.offsetHeight) - margin; // judul lengket menutup bagian atas
    if (atas < el.scrollTop) el.scrollTop = atas;
    else if (atas + rowHeight > el.scrollTop + tinggi) el.scrollTop = atas + rowHeight - tinggi;
  }

  useEffect(() => {
    if (gulirKe !== undefined && count > 0) gulirKeBaris(aktif);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gulirKe, aktif]);

  const tampil = v.getVirtualItems().map((x) => x.index).join(",");
  useEffect(() => {
    if (onTampil && tampil) onTampil(tampil.split(",").map(Number));
  }, [tampil, onTampil]);

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!interaktif || e.altKey || e.metaKey) return;
    const target = e.target as HTMLElement;
    // Kolom teks dan pilihan di dalam baris memakai panah, Home, End, Spasi, dan Ctrl+A untuk dirinya sendiri.
    if (target !== wadah.current && isTypingTarget(target)) return;
    const dalamKontrol = target !== wadah.current && target.closest(KONTROL) !== null;
    if (e.ctrlKey) {
      if (e.key.toLowerCase() === "a" && multiselectable && !dalamKontrol) {
        e.preventDefault();
        const semua = kunciRentang(0, count - 1, "Sebagian baris belum dimuat, jadi Ctrl+A tidak memilih apa pun.");
        if (semua && count > 0) ubahPilihan(semua);
      }
      return;
    }
    const el = induk.current;
    const halaman = Math.max(1, Math.floor(((el?.clientHeight || el?.offsetHeight) ?? 0) / rowHeight) - 1);
    if (NAVIGASI.has(e.key)) {
      const tujuan: Record<string, number> = { ArrowDown: aktif + 1, ArrowUp: aktif - 1, PageDown: aktif + halaman, PageUp: aktif - halaman, Home: 0, End: count - 1 };
      e.preventDefault();
      // Tanpa sorot, panah atas/bawah memilih baris kursor itu sendiri.
      if (!adaSorot && (e.key === "ArrowDown" || e.key === "ArrowUp")) pindahKe(aktif);
      else pindahKe(tujuan[e.key], { perluas: e.shiftKey });
      if (dalamKontrol) wadah.current?.focus(); // fokus kembali ke tabel agar panah berikutnya tetap bekerja
      return;
    }
    // Spasi dan Enter milik kontrol di dalam baris (kotak centang, tombol).
    if (dalamKontrol || !adaSorot) return;
    if (e.key === " " && multiselectable && count > 0) {
      e.preventDefault();
      const k = getKey(aktif);
      if (k === null) return;
      const s = new Set(terpilih);
      if (s.has(k)) s.delete(k);
      else s.add(k);
      jangkar.current = k;
      ubahPilihan(s);
    } else if (e.key === "Enter" && count > 0 && onActivate) {
      e.preventDefault();
      const k = getKey(aktif);
      if (k !== null) onActivate(aktif, k);
    }
  }

  function onKlikBaris(e: MouseEvent<HTMLDivElement>, i: number) {
    if (!interaktif) return;
    const dariKontrol = (e.target as HTMLElement).closest(KONTROL) !== null;
    const k = setAktifKunci(i);
    if (k === null || dariKontrol) return; // kotak centang dan tombol mengurus dirinya sendiri; pilihan baris tidak berubah
    if (!multiselectable) return;
    setPesan(null);
    if (e.shiftKey) pilihRentang(indeksJangkar(), i);
    else if (e.ctrlKey || e.metaKey) {
      const s = new Set(terpilih);
      if (s.has(k)) s.delete(k);
      else s.add(k);
      jangkar.current = k;
      ubahPilihan(s);
    } else {
      jangkar.current = k;
      ubahPilihan(new Set([k]));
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
      aria-rowcount={grid ? count + (adaJudul ? 1 : 0) : undefined}
      aria-activedescendant={interaktif && count > 0 && adaSorot ? idBaris(aktif) : undefined}
      tabIndex={interaktif ? 0 : undefined}
      onKeyDown={onKeyDown}
      className={cx("group flex h-full flex-col overflow-hidden rounded-card focus-visible:outline-2 focus-visible:outline-accent", className)}
    >
      {/* Di daftar interaktif fokus ada di wadah; tanpa -1 browser menambah perhentian Tab pada wadah gulir. */}
      <div ref={induk} data-gulir tabIndex={interaktif ? -1 : undefined} role={grid ? "rowgroup" : undefined} className="relative min-h-0 flex-1 overflow-auto">
        {adaJudul ? (
          // Di dalam wadah gulir dan lengket: lebarnya otomatis sama dengan baris, termasuk saat ada bilah gulir.
          <div role="row" aria-rowindex={1} style={{ ...gayaKolom }} className="sticky top-0 z-10 h-10 items-center border-b border-line bg-card px-4 text-small text-sec">
            {header}
          </div>
        ) : null}
        <div style={{ height: v.getTotalSize(), position: "relative" }}>
          {v.getVirtualItems().map((item) => {
            const kunci = getKey(item.index);
            const sorot = adaSorot && item.index === aktif;
            const dipilih = multiselectable ? kunci !== null && terpilih.has(kunci) : sorot;
            return (
            <div
              key={item.key}
              id={idBaris(item.index)}
              role={peranBaris}
              aria-posinset={grid ? undefined : item.index + 1}
              aria-setsize={grid ? undefined : count}
              aria-rowindex={grid ? item.index + barisPertama : undefined}
              aria-selected={interaktif ? dipilih : undefined}
              onClick={interaktif ? (e) => onKlikBaris(e, item.index) : undefined}
              onDoubleClick={interaktif && onActivate && kunci !== null ? () => onActivate(item.index, kunci) : undefined}
              style={{ ...gayaKolom, position: "absolute", top: 0, left: 0, width: "100%", height: rowHeight, transform: `translateY(${item.start - margin}px)` }}
              className={cx(
                interaktif && "items-center px-4",
                interaktif && dipilih && "bg-raised",
                // Pilihan memakai border, fokus memakai garis putus di dalamnya: keduanya terlihat sekaligus.
                tandaiTepi && "border-2",
                tandaiTepi && (sorot ? "border-text" : "border-transparent"),
                interaktif && sorot && "group-focus-visible:outline-2 group-focus-visible:-outline-offset-6 group-focus-visible:outline-text group-focus-visible:outline-dashed",
              )}
            >
              {renderRow(item.index)}
            </div>
            );
          })}
        </div>
      </div>
      {pesan ? <p role="status" className="shrink-0 border-t border-line bg-card px-4 py-1 text-meta text-text">{pesan}</p> : null}
    </div>
  );
}

/**
 * Pilihan ganda yang aman secara bawaan: hanya berisi kunci yang ada di daftar sekarang, juga saat layar mengganti
 * daftar dengan keadaan kosong (VirtualList tidak dirender, jadi tidak bisa memangkasnya sendiri). Panggil di layar,
 * sebarkan hasilnya ke `VirtualList`, dan pakai `selected` untuk hitungan serta aksi. `count` adalah jumlah baris yang
 * sudah dimuat, bukan total di server.
 */
export function usePilihan(count: number, getKey: (index: number) => Kunci | null) {
  const [mentah, setMentah] = useState<ReadonlySet<Kunci>>(new Set());
  const selected = useMemo(() => {
    if (mentah.size === 0) return mentah;
    const ada = new Set<Kunci>();
    for (let i = 0; i < count; i++) {
      const k = getKey(i);
      if (k !== null && mentah.has(k)) ada.add(k);
    }
    return ada.size === mentah.size ? mentah : ada;
  }, [mentah, count, getKey]);
  // Kunci yang keluar dibuang untuk seterusnya, supaya tidak hidup lagi saat saringan dilepas.
  if (selected !== mentah) setMentah(selected);
  return { selected, onSelectedChange: setMentah };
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
