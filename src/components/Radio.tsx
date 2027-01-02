import type { ReactNode } from "react";
import { cx } from "../lib/cx";

export interface RadioProps {
  name: string;
  value: string;
  checked: boolean;
  onChange: (value: string) => void;
  label: ReactNode;
  disabled?: boolean;
  className?: string;
}

/** Pilihan tunggal. Bungkus beberapa `Radio` dengan `name` sama dalam `role="radiogroup"` bernama; panah berpindah bawaan browser. */
export function Radio({ name, value, checked, onChange, label, disabled, className }: RadioProps) {
  return (
    <label className={cx("inline-flex items-center gap-2 text-body text-text", disabled ? "opacity-50" : "cursor-pointer", className)}>
      <input type="radio" className="peer sr-only" name={name} value={value} checked={checked} disabled={disabled} onChange={() => onChange(value)} />
      <span
        aria-hidden="true"
        className={cx(
          "grid size-4 shrink-0 place-items-center rounded-full border peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-accent",
          checked ? "border-accent" : "border-sec",
        )}
      >
        {checked ? <span className="size-2 rounded-full bg-accent" /> : null}
      </span>
      {label}
    </label>
  );
}
