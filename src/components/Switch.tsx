import type { ReactNode } from "react";
import { cx } from "../lib/cx";

export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: ReactNode;
  disabled?: boolean;
  className?: string;
}

/** Sakelar hidup/mati (`role="switch"`): untuk pengaturan yang langsung berlaku, bukan pilihan dalam formulir. */
export function Switch({ checked, onChange, label, disabled, className }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx("inline-flex items-center gap-2 text-body text-text disabled:opacity-50", className)}
    >
      <span aria-hidden="true" className={cx("relative inline-flex h-5 w-10 shrink-0 items-center rounded-full border transition-colors", checked ? "border-accent bg-accent" : "border-sec bg-raised")}>
        <span className={cx("absolute size-4 rounded-full transition-transform", checked ? "translate-x-5 bg-on-accent" : "translate-x-0.5 bg-sec")} />
      </span>
      {label}
    </button>
  );
}
