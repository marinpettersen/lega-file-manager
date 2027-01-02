import type { ReactNode } from "react";
import { cx } from "../lib/cx";

export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: ReactNode;
  disabled?: boolean;
  className?: string;
  /** Nama lengkap bila label yang tampil dipendekkan. */
  ariaLabel?: string;
}

/** Sakelar hidup/mati (`role="switch"`): untuk pengaturan yang langsung berlaku, bukan pilihan dalam formulir. */
export function Switch({ checked, onChange, label, disabled, className, ariaLabel }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      title={ariaLabel}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx("inline-flex items-center gap-2 text-body text-text disabled:opacity-50", className)}
    >
      <span aria-hidden="true" className={cx("relative inline-flex h-6 w-11 shrink-0 items-center rounded-full ring-1 ring-inset transition-colors", checked ? "bg-accent ring-accent" : "bg-raised ring-sec")}>
        <span className={cx("absolute size-4 rounded-full transition-transform", checked ? "translate-x-6 bg-on-accent" : "translate-x-1 bg-sec")} />
      </span>
      {label}
    </button>
  );
}
