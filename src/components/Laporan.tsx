/** Potongan bersama untuk dialog hasil operasi: daftar item yang gagal, galat riwayat, dan tawaran pindai ulang. */
import { cx } from "../lib/cx";
import { midTruncate, formatCount } from "../lib/format";
import { useApp } from "../lib/store";
import type { OpReport } from "../lib/types";
import { Button } from "./Button";
import { Num } from "./Num";
import { TeksPath } from "./TeksPath";

/** Daftar di ringkasan dibatasi; sisanya disebut jumlahnya. */
const MAKS_DAFTAR = 100;

/** Galat riwayat dan tawaran pindai ulang sesudah sebuah operasi. `tutup` menutup dialog yang memuatnya. */
export function Sesudah({ r, tutup }: { r: OpReport; tutup: () => void }) {
  return (
    <>
      {r.journal_error ? <p role="alert" className="text-small font-semibold text-text">{r.journal_error}</p> : null}
      {r.perlu_pindai_ulang.length > 0 ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-small text-sec">Angka di hasil pindaian belum tentu benar. Pindai ulang supaya benar lagi.</p>
          {r.perlu_pindai_ulang.map((akar) => (
            <Button
              key={akar}
              size="sm"
              title={akar}
              onClick={() => {
                tutup();
                useApp.getState().requestScan(akar);
              }}
            >
              Pindai ulang {midTruncate(akar.replace(/\\$/, ""), 40)}
            </Button>
          ))}
        </div>
      ) : null}
    </>
  );
}

/** `ringkas`: tanpa gulir sendiri dan path dipotong di tengah, untuk dialog yang menggulir sebagai satu bidang. */
export function DaftarItem({ label, items, ringkas }: { label: string; items: { path: string; pesan?: string }[]; ringkas?: boolean }) {
  if (items.length === 0) return null;
  return (
    <ul
      aria-label={label}
      tabIndex={ringkas ? undefined : 0}
      className={cx("shrink-0 rounded-control border border-line p-2 text-small", !ringkas && "max-h-48 overflow-auto")}
    >
      {items.slice(0, MAKS_DAFTAR).map((g, i) => (
        <li key={i} className="py-1" title={ringkas ? g.path : undefined}>
          <span className="text-text"><TeksPath teks={ringkas ? midTruncate(g.path, 58) : g.path} /></span>
          {g.pesan ? <span className="block text-sec">{g.pesan}</span> : null}
        </li>
      ))}
      {items.length > MAKS_DAFTAR ? <li className="py-1 text-sec">dan <Num>{formatCount(items.length - MAKS_DAFTAR)}</Num> lainnya</li> : null}
    </ul>
  );
}
