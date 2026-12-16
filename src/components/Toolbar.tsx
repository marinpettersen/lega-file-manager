import type { ReactNode } from "react";
import { HardDrive } from "lucide-react";

/** Bilah atas: tanda Lega di kiri dan slot aksi di kanan. */
export function Toolbar({ children }: { children?: ReactNode }) {
  return (
    <>
      <div className="flex items-center gap-3">
        <span aria-hidden="true" className="grid size-6 place-items-center rounded-control bg-accent text-on-accent">
          <HardDrive size={14} />
        </span>
        <span className="text-panel font-semibold text-text">Lega</span>
      </div>
      <div className="ml-auto flex items-center gap-2">{children}</div>
    </>
  );
}
