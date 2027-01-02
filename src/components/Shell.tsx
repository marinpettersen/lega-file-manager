import { createContext, useContext, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

const BottomSlot = createContext<HTMLElement | null>(null);

export interface ShellProps {
  /** Isi bilah atas (56 px): biasanya `<Toolbar>`. */
  toolbar: ReactNode;
  /** Isi sisi kiri (248 px): biasanya `<Sidebar>`. */
  sidebar: ReactNode;
  /** Pemberitahuan tetap di atas isi halaman, mis. `<StatusNotice>`. */
  notice?: ReactNode;
  /** Isi bilah aksi bawah yang tetap. Layar biasanya memakai `<BottomBar>` yang masuk ke sini lewat portal. */
  bottom?: ReactNode;
  children: ReactNode;
}

/**
 * Kerangka aplikasi: bilah atas, sisi kiri, isi halaman, dan bilah aksi bawah yang disembunyikan selama kosong.
 * Layar mengisi bilah bawah dengan `<BottomBar>` dari mana saja di dalam `children`.
 */
export function Shell({ toolbar, sidebar, notice, bottom, children }: ShellProps) {
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  return (
    <div className="flex h-full min-w-[960px] flex-col bg-bg text-text">
      <header role="banner" className="flex h-14 shrink-0 items-center gap-2 border-b border-line bg-card px-4">{toolbar}</header>
      <div className="flex min-h-0 flex-1">
        <nav aria-label="Menu utama" className="w-62 shrink-0 border-r border-line bg-side px-3 py-4">{sidebar}</nav>
        <div className="flex min-w-0 flex-1 flex-col">
          {notice}
          <BottomSlot.Provider value={slot}>
            <main className="min-h-0 flex-1 overflow-auto p-6">{children}</main>
          </BottomSlot.Provider>
        </div>
      </div>
      <footer ref={setSlot} role="contentinfo" className="flex h-15 shrink-0 items-center justify-between gap-4 border-t border-line bg-card px-6 empty:hidden">
        {bottom}
      </footer>
    </div>
  );
}

export interface BottomBarProps {
  /** Ringkasan di kiri, mis. "AppData dipilih 61,2 GB". */
  left?: ReactNode;
  /** Aksi di kanan; tombol hapus berupa garis merah (R-29). */
  right?: ReactNode;
}

/** Mengisi bilah aksi bawah milik `Shell`. Tidak merender apa pun di luar `Shell`. */
export function BottomBar({ left, right }: BottomBarProps) {
  const slot = useContext(BottomSlot);
  if (!slot) return null;
  return createPortal(
    <>
      <div className="min-w-0 text-body text-text">{left}</div>
      <div className="flex shrink-0 items-center gap-2">{right}</div>
    </>,
    slot,
  );
}
