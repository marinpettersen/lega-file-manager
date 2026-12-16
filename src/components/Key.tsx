import type { ReactNode } from "react";
import { cx } from "../lib/cx";

/** Keycap (R-U2: Plex Mono hanya untuk angka, ukuran, waktu, dan tombol keyboard). */
export function Key({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <kbd className={cx("inline-flex h-5 items-center rounded-sm bg-raised px-1.5 font-mono text-meta font-normal text-sec", className)}>
      {children}
    </kbd>
  );
}
