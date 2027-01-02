/** Isi file teks: satu-satunya teks bebas yang memakai huruf mono (R-U2). */
import type { ReactNode } from "react";

/** `ranges` memakai posisi UTF-16, sama dengan indeks string JavaScript. Selalu teks, tidak pernah HTML. */
export function Sorot({ teks, ranges }: { teks: string; ranges: [number, number][] }) {
  const out: ReactNode[] = [];
  let akhir = 0;
  for (const [a, b] of ranges) {
    if (a < akhir || b <= a || b > teks.length) continue;
    out.push(teks.slice(akhir, a), <mark key={a} className="bg-accent/20 text-text">{teks.slice(a, b)}</mark>);
    akhir = b;
  }
  out.push(teks.slice(akhir));
  return <>{out}</>;
}

export function TextContent({ label, teks, ranges }: { label: string; teks: string; ranges: [number, number][] }) {
  return (
    <pre className="min-h-0 flex-1 overflow-auto p-3 font-mono text-meta break-words whitespace-pre-wrap text-text" tabIndex={0} aria-label={label}>
      <Sorot teks={teks} ranges={ranges} />
    </pre>
  );
}
