import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Lock } from "lucide-react";
import { Num } from "../components/Num";
import { cx } from "../lib/cx";
import { formatBytes, formatPct } from "../lib/format";
import { KATEGORI } from "../lib/kategori";
import type { Child } from "../lib/types";
import { layoutTreemap, tetangga } from "./layout";

export const TERLINDUNGI = "File sistem, dilindungi";
export const kunciAnak = (c: Child): string => (c.id === null ? "lainnya" : String(c.id));
export const bisaDimasuki = (c: Child): boolean => c.is_dir && c.id !== null;

function keterangan(c: Child): string[] {
  return [
    c.name,
    c.id === null ? `${c.other_count} item kecil digabung` : c.is_dir ? "folder" : "file",
    formatBytes(c.size),
    formatPct(c.share),
    KATEGORI[c.category].nama,
    ...(c.protected ? [TERLINDUNGI] : []),
  ];
}

export interface TreemapProps {
  items: Child[];
  selected: string | null;
  onSelect: (kunci: string) => void;
  onOpen: (c: Child) => void;
}

/**
 * Treemap (R-7 sampai R-9). Klik folder untuk masuk. Keyboard: satu perhentian Tab, panah/Home/End memindahkan pilihan,
 * Enter masuk. Warna tidak pernah sendirian: kategori ada di nama aksesibel, tooltip, dan legenda.
 */
export function Treemap({ items, selected, onSelect, onOpen }: TreemapProps) {
  const wadah = useRef<HTMLDivElement>(null);
  const [ukuran, setUkuran] = useState({ w: 0, h: 0 });
  const adaFokus = useRef(false);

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
  // Masuk folder membuang petak yang sedang difokus: fokus dipindahkan ke petak terpilih di folder baru.
  useEffect(() => {
    if (adaFokus.current && perhentian !== null && (document.activeElement === document.body || document.activeElement === null)) tombol(perhentian)?.focus();
  });

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (e.ctrlKey || e.altKey || e.metaKey || !/^(Arrow(Left|Right|Up|Down)|Home|End)$/.test(e.key) || perhentian === null) return;
    e.preventDefault();
    const tujuan = tetangga(petak, (e.target as HTMLElement).dataset.kunci ?? perhentian, e.key);
    onSelect(tujuan);
    tombol(tujuan)?.focus();
  }

  return (
    <div
      ref={wadah}
      role="group"
      aria-label="Peta folder"
      onKeyDown={onKeyDown}
      onFocus={() => (adaFokus.current = true)}
      onBlur={(e) => {
        if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) adaFokus.current = false;
      }}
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
            onFocus={() => onSelect(p.key)}
            onClick={() => (bisaDimasuki(c) ? onOpen(c) : onSelect(p.key))}
            style={{ position: "absolute", left: p.x + 1, top: p.y + 1, width: Math.max(p.w - 2, 1), height: Math.max(p.h - 2, 1) }}
            className={cx(
              "flex flex-col items-start overflow-hidden rounded-control border-2 text-left text-text focus-visible:-outline-offset-4",
              KATEGORI[c.category].kelas,
              dipilih ? "border-text" : "border-transparent",
            )}
          >
            {berlabel ? (
              <span className="block w-full px-2 py-1">
                <span className="block truncate text-small font-medium">{c.name}</span>
                <Num className="block truncate text-meta">{formatBytes(c.size)}</Num>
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
