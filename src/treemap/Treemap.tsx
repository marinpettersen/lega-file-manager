import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Lock } from "lucide-react";
import { Num } from "../components/Num";
import { cx } from "../lib/cx";
import { formatBytes, formatCount, formatPct, NA } from "../lib/format";
import { KATEGORI } from "../lib/kategori";
import type { Child } from "../lib/types";
import { layoutTreemap, tetangga } from "./layout";

export const TERLINDUNGI = "File sistem, dilindungi";
export const kunciAnak = (c: Child): string => (c.id === null ? "lainnya" : String(c.id));
export const bisaDimasuki = (c: Child): boolean => c.is_dir && c.id !== null && !c.link && !c.unreadable;

/** Ukuran untuk ditampilkan (R-4): tidak diketahui bukan 0 B, dan yang terbaca sebagian ditandai "≥". */
export const ukuranTeks = (c: Pick<Child, "size" | "unreadable" | "tidak_lengkap">): string =>
  c.unreadable || (c.tidak_lengkap && c.size === 0) ? NA : `${c.tidak_lengkap ? "≥ " : ""}${formatBytes(c.size)}`;

/** Mengapa sebuah item tidak bisa dibuka, atau apa yang dilakukan "Lainnya". null bila tidak perlu penjelasan. */
export function penjelasan(c: Child): string | null {
  if (c.id === null) return `Gabungan ${formatCount(c.other_count)} item kecil. Enter menampilkannya di tabel.`;
  if (c.link) return "Tautan ke tempat lain, jadi tidak dibuka.";
  if (c.unreadable) return `Tidak bisa dibaca${c.alasan ? `: ${c.alasan}` : ""}. Tidak dibuka.`;
  return null;
}

function keterangan(c: Child): string[] {
  return [
    c.name,
    c.id === null ? `${formatCount(c.other_count)} item kecil digabung` : c.link ? "tautan" : c.is_dir ? "folder" : "file",
    ukuranTeks(c),
    ...(c.tidak_lengkap ? ["tidak lengkap"] : []),
    formatPct(c.share),
    KATEGORI[c.category].nama,
    ...(c.protected ? [TERLINDUNGI] : []),
    ...(penjelasan(c) && c.id !== null ? [penjelasan(c)!] : []),
  ];
}

export interface TreemapProps {
  items: Child[];
  selected: string | null;
  onSelect: (kunci: string) => void;
  onOpen: (c: Child) => void;
  /** Klik atau Enter pada "Lainnya": tunjukkan item-itemnya di tabel. */
  onLainnya: () => void;
}

/**
 * Treemap (R-7 sampai R-9). Klik folder untuk masuk. Keyboard: satu perhentian Tab, panah/Home/End memindahkan pilihan,
 * Enter masuk. Warna tidak pernah sendirian: kategori ada di nama aksesibel, tooltip, dan legenda.
 */
export function Treemap({ items, selected, onSelect, onOpen, onLainnya }: TreemapProps) {
  const wadah = useRef<HTMLDivElement>(null);
  const [ukuran, setUkuran] = useState({ w: 0, h: 0 });

  useLayoutEffect(() => {
    const el = wadah.current;
    if (!el) return;
    const ukur = () => setUkuran((u) => (u.w === el.offsetWidth && u.h === el.offsetHeight ? u : { w: el.offsetWidth, h: el.offsetHeight }));
    ukur();
    const amati = new ResizeObserver(ukur);
    amati.observe(el);
    return () => amati.disconnect();
  }, []);

  const petak = layoutTreemap(items.map((c) => ({ key: kunciAnak(c), size: c.size })), ukuran.w, ukuran.h);
  const item = new Map(items.map((c) => [kunciAnak(c), c]));
  const perhentian = petak.some((p) => p.key === selected) ? selected : (petak[0]?.key ?? null);

  const tombol = (kunci: string) => wadah.current?.querySelector<HTMLButtonElement>(`[data-kunci="${kunci}"]`);
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (e.ctrlKey || e.altKey || e.metaKey || !/^(Arrow(Left|Right|Up|Down)|Home|End)$/.test(e.key) || perhentian === null) return;
    e.preventDefault();
    const kini = (e.target as HTMLElement).dataset.kunci ?? perhentian;
    // Belum ada petak terpilih: panah memilih petak yang difokus itu sendiri, seperti di tabel.
    const tujuan = selected === null && e.key.startsWith("Arrow") ? kini : tetangga(petak, kini, e.key);
    onSelect(tujuan);
    tombol(tujuan)?.focus();
  }

  return (
    <div
      ref={wadah}
      role="group"
      aria-label="Peta folder"
      onKeyDown={onKeyDown}
      className="relative h-full w-full overflow-hidden"
    >
      {petak.map((p) => {
        const c = item.get(p.key)!;
        const berlabel = p.w > 64 && p.h > 48;
        const dipilih = p.key === selected;
        return (
          <button
            key={p.key}
            type="button"
            data-kunci={p.key}
            tabIndex={p.key === perhentian ? 0 : -1}
            aria-pressed={dipilih}
            aria-label={keterangan(c).join(", ")}
            title={keterangan(c).join(" · ")}
            onClick={() => (c.id === null ? onLainnya() : bisaDimasuki(c) ? onOpen(c) : onSelect(p.key))}
            style={{ position: "absolute", left: p.x + 1, top: p.y + 1, width: Math.max(p.w - 2, 1), height: Math.max(p.h - 2, 1) }}
            className={cx(
              "flex flex-col items-start overflow-hidden rounded-control border-2 text-left text-text focus-visible:outline-2 focus-visible:-outline-offset-4 focus-visible:outline-dashed focus-visible:outline-text",
              KATEGORI[c.category].kelas,
              dipilih ? "border-text" : "border-transparent",
            )}
          >
            {berlabel ? (
              <span className="block w-full px-2 py-1">
                <span className="block truncate text-small font-medium">{c.name}</span>
                <Num className="block truncate text-meta">{ukuranTeks(c)}</Num>
                {c.id === null && p.h > 72 ? <span className="block truncate text-meta">{formatCount(c.other_count)} item, masing-masing di bawah 0,5%</span> : null}
              </span>
            ) : null}
            {c.protected && p.w > 24 && p.h > 24 ? (
              <span title={TERLINDUNGI} className={cx("block px-2", berlabel ? "" : "py-1")}>
                <Lock aria-hidden="true" size={12} />
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
