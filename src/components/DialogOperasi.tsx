/** Dialog operasi global: tampil di layar mana pun, jadi masalah sebuah operasi tidak bisa terlewat. */
import { useEffect, useId, useRef } from "react";
import { tutupOperasi, useAksi } from "../lib/actions";
import { formatCount } from "../lib/format";
import type { OpReport } from "../lib/types";
import { Button } from "./Button";
import { Dialog } from "./Dialog";
import { DaftarItem, Sesudah } from "./Laporan";
import { Meter } from "./Meter";
import { Num } from "./Num";

function Mengurungkan({ judul }: { judul: string }) {
  return (
    <div className="flex flex-col gap-3">
      <h2 id={judul} className="text-panel font-semibold text-text">Mengurungkan…</h2>
      <p role="status" className="text-body text-text">Mengembalikan item ke tempat asalnya. Tunggu sampai selesai.</p>
      <Meter value={null} label="Urungkan" />
    </div>
  );
}

function HasilUrung({ r, judul }: { r: OpReport; judul: string }) {
  const kembali = r.done.filter((d) => d.ok).length;
  const gagal = [...r.done.filter((d) => !d.ok).map((d) => ({ path: d.from, pesan: d.error ?? "Gagal dikembalikan" })), ...r.skipped];
  return (
    <div className="flex flex-col gap-3">
      <h2 id={judul} className="text-panel font-semibold text-text">Urungkan selesai</h2>
      <div role="status" className="text-body text-text">
        <p><Num>{formatCount(kembali)}</Num> item dikembalikan</p>
        {gagal.length > 0 ? <p><Num>{formatCount(gagal.length)}</Num> item tidak bisa dikembalikan. Lihat Riwayat.</p> : null}
        {r.renamed.length > 0 ? <p><Num>{formatCount(r.renamed.length)}</Num> item kembali dengan nama lain karena nama lamanya sudah terisi</p> : null}
      </div>
      <DaftarItem label="Tidak dikembalikan" items={gagal} />
      <DaftarItem label="Kembali dengan nama lain" items={r.renamed.map((n) => ({ path: n.pulih, pesan: `Semula ${n.asal}` }))} />
      <Sesudah r={r} tutup={tutupOperasi} />
      <div className="flex justify-end">
        <Button kind="primary" onClick={tutupOperasi}>Selesai</Button>
      </div>
    </div>
  );
}

export function DialogOperasi() {
  const tampil = useAksi((s) => s.tampil);
  const judul = useId();
  const pernah = useRef(false);
  const buka = tampil !== null;
  // Pembukanya (toast atau tombol ringkasan) sering sudah hilang: fokus jangan jatuh ke body.
  useEffect(() => {
    if (buka) {
      pernah.current = true;
      return;
    }
    if (!pernah.current) return;
    const t = setTimeout(() => {
      if (document.activeElement !== document.body) return;
      const sasaran = document.querySelector<HTMLElement>('input[type="search"]') ?? document.querySelector<HTMLElement>("main");
      sasaran?.focus();
    }, 0);
    return () => clearTimeout(t);
  }, [buka]);
  return (
    <Dialog open={buka} labelledBy={judul} dismissible={tampil?.jenis !== "mengurungkan"} onClose={tutupOperasi}>
      {tampil?.jenis === "mengurungkan" ? <Mengurungkan judul={judul} /> : tampil?.jenis === "hasil_urung" ? <HasilUrung r={tampil.laporan} judul={judul} /> : null}
    </Dialog>
  );
}
