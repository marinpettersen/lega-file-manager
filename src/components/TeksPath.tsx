/** Path atau nama file yang hanya patah sesudah pemisah, dan tidak pernah di ekstensinya (R-U3). */
import { Fragment } from "react";

const SESUDAH_PEMISAH = /(?<=[\\_ -])/;

export function TeksPath({ teks }: { teks: string }) {
  const bagian = teks.split(SESUDAH_PEMISAH);
  const akhir = bagian.pop() ?? "";
  // Ekstensi dan beberapa huruf di depannya menjadi satu kesatuan.
  const m = /^(.*?)(.{0,8}\.[A-Za-z0-9]{1,8})$/.exec(akhir);
  return (
    <span className="whitespace-pre-wrap break-words">
      {bagian.map((b, i) => (
        <Fragment key={i}>
          {b}
          <wbr />
        </Fragment>
      ))}
      {m ? (
        <>
          {m[1]}
          <span className="whitespace-nowrap">{m[2]}</span>
        </>
      ) : (
        akhir
      )}
    </span>
  );
}
