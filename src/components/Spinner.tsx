import { LoaderCircle } from "lucide-react";
import { cx } from "../lib/cx";

/** Penanda sibuk kecil. Sudah dihias `aria-hidden`; teks "Memeriksa" dan sejenisnya ditulis di sebelahnya. */
export function Spinner({ className }: { className?: string }) {
  return <LoaderCircle aria-hidden="true" size={16} className={cx("animate-spin text-sec", className)} />;
}
