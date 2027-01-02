import type { ReactNode } from "react";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import { cx } from "../lib/cx";

export interface NoticeProps {
  /** `peringatan` dan `galat` berbeda lewat ikon dan kata-katanya, bukan warna: tanpa amber, tanpa merah (merah hanya untuk hapus). */
  tone?: "peringatan" | "galat" | "info";
  title: string;
  children?: ReactNode;
  className?: string;
}

const IKON = { peringatan: TriangleAlert, galat: CircleAlert, info: Info } as const;

/** Pemberitahuan tetap di dalam halaman (tidak hilang sendiri), mis. Riwayat tidak tersedia. Teks netral terkuat. */
export function Notice({ tone = "info", title, children, className }: NoticeProps) {
  const Ikon = IKON[tone];
  return (
    <div role="alert" className={cx("flex items-start gap-3 border-b border-line bg-raised px-6 py-3", className)}>
      <Ikon aria-hidden="true" size={20} className="mt-1 shrink-0 text-text" />
      <div className="min-w-0 text-small text-sec">
        <p className="font-semibold text-text">{title}</p>
        {children ? <p>{children}</p> : null}
      </div>
    </div>
  );
}
