import type { ReactNode } from "react";
import { cx } from "../lib/cx";

/** Angka, ukuran, atau waktu dalam Plex Mono (R-U2). Teks biasa dan path tidak boleh memakai ini. */
export function Num({ children, className }: { children: ReactNode; className?: string }) {
  return <span className={cx("font-mono tabular-nums", className)}>{children}</span>;
}
