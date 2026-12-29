import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { CircleCheck, CircleAlert, Info, X } from "lucide-react";
import { focusTopDialog } from "../lib/shortcuts";
import { useApp, type ToastItem } from "../lib/store";
import { cx } from "../lib/cx";
import { Button } from "./Button";
import { Num } from "./Num";

const DURASI_BAWAAN = 8000;

const IKON = { success: CircleCheck, info: Info, error: CircleAlert } as const;
const IKON_WARNA = { success: "text-pos-ink", info: "text-sec", error: "text-text" } as const;

function Kartu({ t }: { t: ToastItem }) {
  const dismiss = useApp((s) => s.dismissToast);
  const [jeda, setJeda] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  // Menutup toast yang sedang difokus: fokus pindah ke dialog teratas (bila ada) supaya Esc dan Enter tetap bekerja.
  const tutup = () => {
    if (ref.current?.contains(document.activeElement)) focusTopDialog();
    dismiss(t.id);
  };
  const durasi = t.duration ?? (t.tone === "error" ? 0 : DURASI_BAWAAN);
  useEffect(() => {
    if (durasi === 0 || jeda) return;
    const h = setTimeout(tutup, durasi);
    return () => clearTimeout(h);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [durasi, jeda, dismiss, t.id]);
  const Ikon = IKON[t.tone];
  return (
    <div
      ref={ref}
      data-toast
      role={t.tone === "error" ? "alert" : undefined}
      onMouseEnter={() => setJeda(true)}
      onMouseLeave={() => setJeda(false)}
      onFocus={() => setJeda(true)}
      onBlur={() => setJeda(false)}
      className="pointer-events-auto flex items-center gap-4 rounded-card border border-line bg-card p-4 shadow-pop"
    >
      <Ikon aria-hidden="true" size={20} className={cx("shrink-0", IKON_WARNA[t.tone])} />
      <div className="min-w-0">
        <p className="text-body text-text">
          {t.figure ? <Num className="mr-2 text-title font-medium text-pos">{t.figure}</Num> : null}
          {t.message}
        </p>
        {t.detail ? <p className="text-meta text-sec">{t.detail}</p> : null}
      </div>
      {t.action ? (
        <Button
          size="sm"
          onClick={() => {
            t.action?.onClick();
            tutup();
          }}
        >
          {t.action.label}
        </Button>
      ) : null}
      {durasi === 0 ? (
        <button type="button" aria-label="Tutup" onClick={tutup} className="grid size-7 shrink-0 place-items-center rounded-control text-sec hover:bg-raised hover:text-text">
          <X aria-hidden="true" size={16} />
        </button>
      ) : null}
    </div>
  );
}

/**
 * Tempat toast. Wilayah `aria-live="polite"` selalu ada di DOM sebelum toast pertama supaya pembaca layar
 * mengumumkan isinya; toast galat memakai `role="alert"` tersendiri. Dirender langsung di `body`, di luar `#root`,
 * supaya tetap diumumkan (tidak ikut `inert`) selagi dialog terbuka atau menutup. Pasang satu kali di App.
 */
export function ToastHost() {
  const toasts = useApp((s) => s.toasts);
  // Riwayat tidak punya bilah bawah: toast turun ke sudutnya.
  const riwayat = useApp((s) => s.screen === "riwayat");
  return createPortal(
    <div data-toast-host className={cx("pointer-events-none fixed right-6 z-[60] flex w-[420px] max-w-[calc(100%-48px)] flex-col items-end gap-2", riwayat ? "bottom-4" : "bottom-20")}>
      <div role="status" aria-live="polite" className="flex w-full flex-col items-end gap-2">
        {toasts.filter((t) => t.tone !== "error").map((t) => <Kartu key={t.id} t={t} />)}
      </div>
      {toasts.filter((t) => t.tone === "error").map((t) => <Kartu key={t.id} t={t} />)}
    </div>,
    document.body,
  );
}
