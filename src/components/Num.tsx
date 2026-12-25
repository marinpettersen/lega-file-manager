import type { ReactNode } from "react";
import { cx } from "../lib/cx";
import { NA } from "../lib/format";

/** Angka, ukuran, atau waktu dalam Plex Mono (R-U2). Teks biasa dan path tidak boleh memakai ini. */
export function Num({ children, className }: { children: ReactNode; className?: string }) {
  // "Tidak tersedia" adalah teks, bukan angka.
  const angka = !(typeof children === "string" && children.startsWith(NA));
  return <span className={cx(angka && "font-mono tabular-nums", className)}>{children}</span>;
}
