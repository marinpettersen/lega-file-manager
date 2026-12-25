import { useEffect, useRef, type ReactNode } from "react";
import { Check, Minus } from "lucide-react";
import { cx } from "../lib/cx";

export interface CheckboxProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: ReactNode;
  /** Wajib bila tanpa `label` terlihat. */
  ariaLabel?: string;
  /** Setengah terpilih (mis. "Pilih semua" saat sebagian grup dipilih). */
  indeterminate?: boolean;
  disabled?: boolean;
  className?: string;
  /** `-1` untuk kotak di dalam daftar virtual: perhentian Tab-nya daftar itu sendiri (Spasi menandai). */
  tabIndex?: number;
}

/** Kotak centang asli (`input`) yang disembunyikan secara visual dan digambar ulang; keyboard dan pembaca layar tetap bawaan. */
export function Checkbox({ checked, onChange, label, ariaLabel, indeterminate = false, disabled, className, tabIndex }: CheckboxProps) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = indeterminate;
  }, [indeterminate]);
  const terisi = checked || indeterminate;
  return (
    <label className={cx("inline-flex items-center gap-2 text-body text-text", disabled ? "opacity-50" : "cursor-pointer", className)}>
      <input
        ref={ref}
        type="checkbox"
        tabIndex={tabIndex}
        className="peer sr-only"
        checked={checked}
        disabled={disabled}
        aria-label={ariaLabel}
        aria-checked={indeterminate ? "mixed" : undefined}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span
        aria-hidden="true"
        className={cx(
          "grid size-4 shrink-0 place-items-center rounded-sm border text-on-accent peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-accent",
          terisi ? "border-accent bg-accent" : "border-sec bg-card",
        )}
      >
        {indeterminate ? <Minus size={12} strokeWidth={3} /> : checked ? <Check size={12} strokeWidth={3} /> : null}
      </span>
      {label}
    </label>
  );
}
