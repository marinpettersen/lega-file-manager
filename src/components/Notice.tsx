import type { ReactNode } from "react";
import { CircleAlert, TriangleAlert, Info } from "lucide-react";
import { cx } from "../lib/cx";

export interface NoticeProps {
  tone?: "warn" | "error" | "info";
  title: string;
  children?: ReactNode;
  className?: string;
}

const IKON = { warn: TriangleAlert, error: CircleAlert, info: Info } as const;
const GARIS = { warn: "border-warn", error: "border-neg", info: "border-line" } as const;
const IKON_WARNA = { warn: "text-warn", error: "text-neg", info: "text-sec" } as const;

/** Pemberitahuan tetap di dalam halaman (tidak hilang sendiri), mis. Riwayat tidak tersedia. */
export function Notice({ tone = "info", title, children, className }: NoticeProps) {
  const Ikon = IKON[tone];
  return (
    <div role="alert" className={cx("flex items-start gap-3 border-b bg-card px-6 py-3", GARIS[tone], className)}>
      <Ikon aria-hidden="true" size={20} className={cx("mt-0.5 shrink-0", IKON_WARNA[tone])} />
      <div className="min-w-0 text-small text-sec">
        <p className="font-semibold text-text">{title}</p>
        {children ? <p>{children}</p> : null}
      </div>
    </div>
  );
}
