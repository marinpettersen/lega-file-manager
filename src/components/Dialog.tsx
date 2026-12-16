import { useEffect, useRef, useState, useSyncExternalStore, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "../lib/cx";
import { dialogCount, isTopDialog, registerDialog, subscribeDialogs } from "../lib/shortcuts";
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
  /** Menangani tombol sebelum perilaku dasar; hanya dipanggil bila dialog ini yang teratas. */
  onPanelKeyDown?: (e: KeyboardEvent<HTMLDivElement>) => void;
  className?: string;
  children: ReactNode;
}

/**
 * Dialog modal dasar: terjebak fokus, Esc menutup, fokus kembali ke pembuka, latar tidak bisa dijangkau
 * (`inert`), dan pintasan tunggal global dimatikan selama terbuka. Bisa bertumpuk: hanya dialog teratas yang
 * menangani tombol dan fokus, yang di bawahnya `inert`, dan latar aplikasi baru aktif lagi saat dialog terakhir
 * tutup. Dipakai oleh ConfirmDialog dan dialog Pindahkan (Tugas 18).
 */
export function Dialog(props: DialogProps) {
  return props.open ? <DialogTerbuka {...props} /> : null;
}

function DialogTerbuka({ onClose, labelledBy, describedBy, role = "dialog", dismissible = true, onPanelKeyDown, className, children }: DialogProps) {
  const panel = useRef<HTMLDivElement>(null);
  // Elemen yang memegang fokus saat dialog dibuka (pembuka): fokus dikembalikan ke sana.
  const pembuka = useRef<Element | null>(typeof document === "undefined" ? null : document.activeElement);
  const [daftar] = useState(() => ({ id: null as symbol | null }));
  // Versi tumpukan, supaya render ulang saat dialog lain dibuka atau ditutup.
  useSyncExternalStore(subscribeDialogs, dialogCount);

  useEffect(() => {
    const reg = registerDialog();
    daftar.id = reg.id;
    const akar = document.getElementById("root");
    akar?.setAttribute("inert", "");
    panel.current?.focus();
    const tarikBalik = (e: FocusEvent) => {
      if (!isTopDialog(reg.id) || !panel.current) return;
      if (!(e.target instanceof Node) || panel.current.contains(e.target)) return;
      // Toast (di luar #root) boleh dijangkau tanpa menutup dialog; selain itu fokus ditarik kembali.
      if (e.target instanceof Element && e.target.closest("[data-toast-host]")) return;
      panel.current.focus();
    };
    document.addEventListener("focusin", tarikBalik);
    return () => {
      document.removeEventListener("focusin", tarikBalik);
      reg.release();
      daftar.id = null;
      if (dialogCount() === 0) akar?.removeAttribute("inert");
      const p = pembuka.current;
      if (p instanceof HTMLElement && p.isConnected) p.focus();
    };
  }, [daftar]);

  const teratas = daftar.id !== null && isTopDialog(daftar.id);

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    // Kejadian dari dialog di atas menggelembung lewat portal ke pohon React induknya: bukan milik dialog ini.
    if (!daftar.id || !isTopDialog(daftar.id)) return;
    onPanelKeyDown?.(e);
    if (e.defaultPrevented) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (dismissible) onClose?.();
      return;
    }
    if (e.key === "Tab" && panel.current) {
      const fokus = Array.from(panel.current.querySelectorAll<HTMLElement>(BISA_FOKUS));
      if (fokus.length === 0) {
        e.preventDefault();
        return;
      }
      const pertama = fokus[0];
      const terakhir = fokus[fokus.length - 1];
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
      // Dialog yang tertutup oleh dialog lain tidak bisa dijangkau (fokus maupun pembaca layar).
      inert={!teratas && daftar.id !== null}
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-6"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && dismissible && daftar.id && isTopDialog(daftar.id)) onClose?.();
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
