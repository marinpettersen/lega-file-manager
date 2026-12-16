import { midTruncate } from "../lib/format";
import { cx } from "../lib/cx";

/**
 * Path dipotong di tengah (40% awal, 60% akhir) dengan Plex Sans. Versi lengkap ada di tooltip (`title`) dan,
 * untuk pembaca layar dan salin-tempel, di teks tersembunyi visual.
 */
export function PathText({ path, max = 48, className }: { path: string; max?: number; className?: string }) {
  return (
    <span title={path} className={cx("whitespace-nowrap", className)}>
      <span aria-hidden="true">{midTruncate(path, max)}</span>
      <span className="sr-only">{path}</span>
    </span>
  );
}
