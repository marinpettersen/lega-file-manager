import { cx } from "../lib/cx";

export interface MeterProps {
  /** Pecahan 0..1. `null` = tidak menentu (mis. pindai folder, R-5). */
  value: number | null;
  label: string;
  /** `ink` = netral (bilah drive), `strong` = netral terkuat (ruang hampir habis; sertakan teks, jangan hanya warna), `accent` = progres. */
  tone?: "ink" | "strong" | "accent";
  className?: string;
}

const WARNA = { ink: "bg-sec", strong: "bg-text", accent: "bg-accent" } as const;

/** Bilah progres atau penggunaan. Satu-satunya tempat bilah digambar, dengan `role="progressbar"`. */
export function Meter({ value, label, tone = "accent", className }: MeterProps) {
  const pct = value === null ? null : Math.round(Math.min(1, Math.max(0, value)) * 100);
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct ?? undefined}
      className={cx("h-1 w-full overflow-hidden rounded-full bg-raised", className)}
    >
      {pct === null ? (
        <div className={cx("h-full w-2/5 animate-indeterminate rounded-full", WARNA[tone])} />
      ) : (
        <div className={cx("h-full rounded-full", WARNA[tone])} style={{ width: `${pct}%` }} />
      )}
    </div>
  );
}
