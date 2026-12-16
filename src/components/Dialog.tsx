import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "../lib/cx";
import { registerDialog } from "../lib/shortcuts";
import { InDialogContext } from "./Button";

const BISA_FOKUS = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export interface DialogProps {
  open: boolean;
  /** Dipanggil saat Esc atau klik di luar (hanya bila `dismissible`). */
  onClose?: () => void;
  labelledBy: string;
  describedBy?: string;
  /** `alertdialog` untuk konfirmasi tindakan berisiko. */
  role?: "dialog" | "alertdialog";
  /** Esc dan klik di luar menutup. Matikan selagi operasi berjalan. */
  dismissible?: boolean;
  /** Menangani tombol sebelum perilaku dasar; panggil `preventDefault()` untuk mengambil alih. */
  onPanelKeyDown?: (e: KeyboardEvent<HTMLDivElement>) => void;
  className?: string;
  children: ReactNode;
}

/**
 * Dialog modal dasar: terjebak fokus, Esc menutup, fokus kembali ke pembuka, latar tidak bisa dijangkau
 * (`inert`), dan pintasan tunggal global dimatikan selama terbuka. Dipakai oleh ConfirmDialog dan dialog
 * Pindahkan (Tugas 18).
 */
export function Dialog(props: DialogProps) {
  return props.open ? <DialogTerbuka {...props} /> : null;
}

function DialogTerbuka({ onClose, labelledBy, describedBy, role = "dialog", dismissible = true, onPanelKeyDown, className, children }: DialogProps) {
  const panel = useRef<HTMLDivElement>(null);
  // Elemen yang memegang fokus saat dialog dibuka (pembuka): fokus dikembalikan ke sana.
  const pembuka = useRef<Element | null>(typeof document === "undefined" ? null : document.activeElement);

  useEffect(() => {
    const lepaskan = registerDialog();
    const akar = document.getElementById("root");
    akar?.setAttribute("inert", "");
    panel.current?.focus();
    const tarikBalik = (e: FocusEvent) => {
      if (panel.current && e.target instanceof Node && !panel.current.contains(e.target)) panel.current.focus();
    };
    document.addEventListener("focusin", tarikBalik);
    return () => {
      document.removeEventListener("focusin", tarikBalik);
      lepaskan();
      akar?.removeAttribute("inert");
      const p = pembuka.current;
      if (p instanceof HTMLElement && p.isConnected) p.focus();
    };
  }, []);

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    onPanelKeyDown?.(e);
    if (e.defaultPrevented) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (dismissible) onClose?.();
      return;
    }
    if (e.key === "Tab" && panel.current) {
      const daftar = Array.from(panel.current.querySelectorAll<HTMLElement>(BISA_FOKUS));
      if (daftar.length === 0) {
        e.preventDefault();
        return;
      }
      const pertama = daftar[0];
      const terakhir = daftar[daftar.length - 1];
      const aktif = document.activeElement;
      if (e.shiftKey && (aktif === pertama || aktif === panel.current)) {
        e.preventDefault();
        terakhir.focus();
      } else if (!e.shiftKey && (aktif === terakhir || aktif === panel.current)) {
        e.preventDefault();
        pertama.focus();
      }
    }
  }

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-6"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && dismissible) onClose?.();
      }}
    >
      <InDialogContext.Provider value={true}>
        <div
          ref={panel}
          role={role}
          aria-modal="true"
          aria-labelledby={labelledBy}
          aria-describedby={describedBy}
          tabIndex={-1}
          onKeyDown={onKeyDown}
          className={cx("max-h-full w-full max-w-[480px] overflow-auto rounded-dialog border border-line bg-card p-6 shadow-pop outline-none", className)}
        >
          {children}
        </div>
      </InDialogContext.Provider>
    </div>,
    document.body,
  );
}
