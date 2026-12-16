import { createContext, forwardRef, useContext, type ButtonHTMLAttributes, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { cx } from "../lib/cx";
import { Key } from "./Key";
import { Spinner } from "./Spinner";

/** Dialog memberi tahu tombol di dalamnya bahwa merah penuh boleh dipakai (R-29). */
export const InDialogContext = createContext(false);

export type ButtonKind = "primary" | "secondary" | "dangerOutline" | "danger" | "ghost";
export type ButtonSize = "md" | "sm";

const GAYA: Record<Exclude<ButtonKind, "danger">, string> = {
  primary: "bg-accent text-on-accent border border-transparent hover:bg-accent/90",
  secondary: "bg-card text-text border border-line hover:bg-raised",
  dangerOutline: "bg-card text-neg border border-neg hover:bg-neg/10",
  ghost: "bg-transparent text-sec border border-transparent hover:bg-raised hover:text-text",
};
// Tempat satu-satunya merah penuh di seluruh UI. Hanya dipakai di dalam dialog konfirmasi.
const GAYA_DANGER = "bg-neg text-on-neg border border-neg hover:bg-neg/90";

const UKURAN: Record<ButtonSize, string> = {
  md: "h-9 px-4 gap-2 text-small",
  sm: "h-7 px-3 gap-1.5 text-meta",
};

export interface ButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "type"> {
  kind?: ButtonKind;
  size?: ButtonSize;
  icon?: LucideIcon;
  /** Keycap di ujung kanan tombol, mis. "Esc" atau "Del". */
  keycap?: string;
  /** Sibuk: tombol nonaktif, `aria-busy`, dan penanda putar. */
  loading?: boolean;
  type?: "button" | "submit";
  children?: ReactNode;
}

/**
 * Tombol. `kind="danger"` (merah penuh) hanya menjadi merah penuh di dalam dialog; di luar dialog tampil
 * sebagai garis merah (`dangerOutline`), supaya aturan R-29 tidak bisa dilanggar tanpa sengaja.
 */
export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { kind = "secondary", size = "md", icon: Icon, keycap, loading, disabled, className, children, type = "button", ...rest },
  ref,
) {
  const dalamDialog = useContext(InDialogContext);
  const gaya = kind === "danger" ? (dalamDialog ? GAYA_DANGER : GAYA.dangerOutline) : GAYA[kind];
  const solid = kind === "danger" && dalamDialog;
  return (
    <button
      ref={ref}
      type={type}
      disabled={disabled || loading}
      aria-busy={loading ? true : undefined}
      className={cx(
        "inline-flex shrink-0 items-center justify-center rounded-control font-medium whitespace-nowrap transition-colors",
        "disabled:cursor-not-allowed disabled:opacity-50",
        UKURAN[size],
        gaya,
        className,
      )}
      {...rest}
    >
      {loading ? <Spinner className={solid || kind === "primary" ? "text-current" : undefined} /> : Icon ? <Icon aria-hidden="true" size={16} /> : null}
      {children}
      {keycap ? <Key className={solid ? "bg-on-neg/20 text-on-neg" : kind === "primary" ? "bg-on-accent/20 text-on-accent" : undefined}>{keycap}</Key> : null}
    </button>
  );
});
