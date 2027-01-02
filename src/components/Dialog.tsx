import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "../lib/cx";
import { dialogCount, isTopDialog, registerDialog } from "../lib/shortcuts";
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
  /** Dialog ini menjadi teratas lagi setelah dialog di atasnya ditutup (dipanggil sebelum fokus dikembalikan). */
  onRevealed?: () => void;
  /** Panel sedikit lebih lebar, untuk tiga tombol sebaris. */
  lebar?: boolean;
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

function DialogTerbuka({ onClose, labelledBy, describedBy, role = "dialog", dismissible = true, onPanelKeyDown, className, children, onRevealed, lebar }: DialogProps) {
  const panel = useRef<HTMLDivElement>(null);
  // Elemen yang memegang fokus saat dialog dibuka (pembuka): fokus dikembalikan ke sana.
  const pembuka = useRef<Element | null>(typeof document === "undefined" ? null : document.activeElement);
  const [daftar] = useState(() => ({ id: null as symbol | null }));
  const saatKembali = useRef(onRevealed);
  saatKembali.current = onRevealed;

  useEffect(() => {
    const reg = registerDialog(panel.current, pembuka.current, () => saatKembali.current?.());
    daftar.id = reg.id;
    pembuka.current = reg.opener;
    const akar = document.getElementById("root");
    akar?.setAttribute("inert", "");
    panel.current?.focus();
    const diToast = (n: EventTarget | null) => n instanceof Element && n.closest("[data-toast-host]") !== null;
    const tarikBalik = (e: FocusEvent) => {
      if (!isTopDialog(reg.id) || !panel.current) return;
      if (!(e.target instanceof Node) || panel.current.contains(e.target)) return;
      // Toast (di luar #root) boleh dijangkau tanpa menutup dialog; selain itu fokus ditarik kembali.
      if (diToast(e.target)) return;
      panel.current.focus();
    };
    // Fokus lepas ke body (mis. toast yang difokus ditutup): kembalikan ke dialog teratas.
    const lepasFokus = () => {
      setTimeout(() => {
        const aktif = document.activeElement;
        if (isTopDialog(reg.id) && panel.current && (aktif === document.body || aktif === null)) panel.current.focus();
      }, 0);
    };
    // Tombol ditekan saat fokus di luar dialog (body): kembalikan fokus ke dialog teratas dan teruskan tombolnya supaya
    // Esc tetap bekerja. Enter TIDAK diteruskan: Enter yang diarahkan ke body tidak boleh mengonfirmasi apa pun (mis.
    // penghapusan permanen); hanya penekanan berikutnya, dengan fokus sudah di dialog, yang boleh.
    const selamatkanTombol = (e: globalThis.KeyboardEvent) => {
      if (!isTopDialog(reg.id) || !panel.current || e.target === panel.current) return;
      if (e.target instanceof Node && panel.current.contains(e.target)) return;
      if (diToast(e.target) || e.isComposing) return;
      e.stopPropagation();
      e.preventDefault();
      panel.current.focus();
      if (e.key === "Enter") return;
      panel.current.dispatchEvent(
        new globalThis.KeyboardEvent("keydown", { key: e.key, code: e.code, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, repeat: e.repeat, bubbles: true, cancelable: true }),
      );
    };
    document.addEventListener("focusin", tarikBalik);
    document.addEventListener("focusout", lepasFokus);
    window.addEventListener("keydown", selamatkanTombol, true);
    return () => {
      document.removeEventListener("focusin", tarikBalik);
      document.removeEventListener("focusout", lepasFokus);
      window.removeEventListener("keydown", selamatkanTombol, true);
      // Latar harus aktif lagi SEBELUM fokus dikembalikan ke pembuka (elemen `inert` tidak bisa difokus).
      if (dialogCount() === 1) akar?.removeAttribute("inert");
      reg.release(); // juga mengembalikan fokus ke pembuka (hanya bila ini dialog teratas)
      daftar.id = null;
    };
  }, [daftar]);

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    // Kejadian dari dialog di atas menggelembung lewat portal ke pohon React induknya: bukan milik dialog ini.
    if (!daftar.id || !isTopDialog(daftar.id)) return;
    // Enter yang ditahan tidak boleh menutup dialog hasil yang baru muncul di bawahnya.
    if (e.key === "Enter" && e.repeat) {
      e.preventDefault();
      return;
    }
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
      // `inert` pada dialog yang tertutup dialog lain diatur tumpukan di shortcuts.ts.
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
          className={cx("max-h-full w-full overflow-auto rounded-dialog border border-line bg-card p-6 shadow-pop", lebar ? "max-w-[560px]" : "max-w-[480px]", className)}
        >
          {children}
        </div>
      </InDialogContext.Provider>
    </div>,
    document.body,
  );
}
