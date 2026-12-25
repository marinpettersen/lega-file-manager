/** Salinan satu grup duplikat: kartu pilihan yang disimpan dan "Bandingkan besar" (R-17, R-18). */
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useVirtualizer, defaultRangeExtractor } from "@tanstack/react-virtual";
import { Button } from "../components/Button";
import { Dialog } from "../components/Dialog";
import { Num } from "../components/Num";
import { Preview } from "../components/Preview";
import { Radio } from "../components/Radio";
import { potongBeda, type Beda } from "../lib/bedaPath";
import { cx } from "../lib/cx";
import { useDup } from "../lib/dupes";
import { formatCount, formatWaktu } from "../lib/format";
import type { DupFile, DupGroup, PreviewResult } from "../lib/types";
import { Gembok } from "./umum";

const FOTO = /\.(jpe?g|png|webp|gif|bmp|heic|heif)$/i;
export const isFoto = (g: DupGroup) => FOTO.test(g.files[0].path);

/** Tinggi tetap satu baris salinan: dua kartu foto tegak, satu kartu foto mendatar (panel sempit), dan baris biasa. */
const TINGGI_FOTO = 304;
const TINGGI_FOTO_SEMPIT = 200;
const TINGGI_BARIS = 160;
/** Di bawah lebar ini dua kartu foto terlalu sempit untuk path dan tombolnya. */
const LEBAR_DUA_KARTU = 420;

function PathBeda({ path, beda, max }: { path: string; beda: Beda; max: number }) {
  return (
    <span data-path title={path} className="min-w-0 break-all text-text">
      <span aria-hidden="true">{potongBeda(path, beda, max)}</span>
      <span className="sr-only">{path}</span>
    </span>
  );
}

const Waktu = ({ f }: { f: DupFile }) => (
  <p className="text-meta text-sec">
    Dibuat <Num>{formatWaktu(f.created)}</Num>
    <br />
    Diubah <Num>{formatWaktu(f.mtime)}</Num>
  </p>
);

/** Label tujuan satu salinan. Merah hanya untuk tombol hapus (penjaga gaya), jadi labelnya netral. */
const tujuan = (dipilih: boolean, tandai: boolean, saran: boolean) =>
  dipilih ? (tandai ? "Disimpan" : saran ? "Disarankan disimpan" : "Disimpan bila ditandai") : tandai ? "Ke Recycle Bin" : "Salinan lain";

/** Kartu salinan, divirtualisasi: 1.000 salinan tetap ringan dan hanya pratinjau yang terlihat yang dimuat (R-U7). */
export function DaftarSalinan({
  g, salinan, keep, tandai, beda, aksi, onHasil,
}: {
  g: DupGroup;
  salinan: DupFile[];
  keep: string;
  tandai: boolean;
  beda: Beda;
  aksi: (path: string) => ReactNode;
  onHasil: (r: PreviewResult) => void;
}) {
  const foto = isFoto(g);
  const induk = useRef<HTMLDivElement>(null);
  const [lebar, setLebar] = useState(0);
  useLayoutEffect(() => {
    const el = induk.current;
    if (!el) return;
    const ukur = () => setLebar(el.clientWidth);
    ukur();
    const amati = new ResizeObserver(ukur);
    amati.observe(el);
    return () => amati.disconnect();
  }, []);
  // Lebar 0 = belum diukur.
  const sempit = foto && lebar > 0 && lebar < LEBAR_DUA_KARTU;
  const kolom = foto && !sempit ? 2 : 1;
  const tinggi = !foto ? TINGGI_BARIS : sempit ? TINGGI_FOTO_SEMPIT : TINGGI_FOTO;
  const baris = Math.ceil(salinan.length / kolom);
  const [fokus, setFokus] = useState<number | null>(null);
  const mintaFokus = useRef(false);
  const idNama = useId();
  const v = useVirtualizer({
    count: baris,
    getScrollElement: () => induk.current,
    estimateSize: () => tinggi,
    overscan: 1,
    // Baris berisi radio yang sedang difokus tetap di DOM, supaya fokus tidak jatuh ke body saat digulir.
    rangeExtractor: (r) => {
      const dasar = defaultRangeExtractor(r);
      const b = fokus === null ? null : Math.floor(fokus / kolom);
      return b === null || b >= baris || dasar.includes(b) ? dasar : [...dasar, b].sort((x, y) => x - y);
    },
  });

  // Pustaka menyimpan ukuran lama sampai diminta menghitung ulang.
  useLayoutEffect(() => v.measure(), [v, tinggi]);

  useEffect(() => {
    if (!mintaFokus.current || fokus === null) return;
    mintaFokus.current = false;
    induk.current?.querySelector<HTMLInputElement>(`[data-salinan="${fokus}"] input[type="radio"]`)?.focus();
  });

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if ((e.target as HTMLElement).getAttribute("type") !== "radio") return;
    const arah: Record<string, number> = { ArrowRight: 1, ArrowDown: kolom, ArrowLeft: -1, ArrowUp: -kolom, Home: -salinan.length, End: salinan.length };
    if (!(e.key in arah)) return;
    e.preventDefault();
    const kini = Number((e.target as HTMLElement).closest("[data-salinan]")?.getAttribute("data-salinan"));
    const j = Math.min(Math.max(kini + arah[e.key], 0), salinan.length - 1);
    useDup.getState().pilihSalinan(g.id, salinan[j].path);
    mintaFokus.current = true;
    setFokus(j);
    const el = induk.current;
    if (el) {
      const atas = Math.floor(j / kolom) * tinggi;
      if (atas < el.scrollTop) el.scrollTop = atas;
      else if (atas + tinggi > el.scrollTop + el.clientHeight) el.scrollTop = atas + tinggi - el.clientHeight;
    }
  }

  const ditunjuk = (fokus !== null ? salinan[fokus]?.path : undefined) ?? keep;
  return (
    <div className="flex shrink-0 flex-col gap-1">
      <div ref={induk} className="overflow-auto" style={{ height: Math.min(baris, foto ? (sempit ? 2 : 1) : 3) * tinggi }}>
        <div role="radiogroup" aria-label="Salinan yang disimpan" className="relative" style={{ height: v.getTotalSize() }} onKeyDown={onKeyDown}>
          {v.getVirtualItems().map((x) => (
            <div key={x.key} className={cx("absolute top-0 left-0 grid w-full gap-2 pb-2", kolom === 2 && "grid-cols-2")} style={{ height: tinggi, transform: `translateY(${x.start}px)` }}>
              {salinan.slice(x.index * kolom, x.index * kolom + kolom).map((f, k) => {
                const i = x.index * kolom + k;
                const dipilih = f.path === keep;
                return (
                  <div
                    key={f.path}
                    data-salinan={i}
                    onFocus={() => setFokus(i)}
                    // Klik pada radio yang sudah terpilih tidak memicu `change`: tetap dianggap memilih (menandai grup).
                    onClick={(e) => {
                      if ((e.target as HTMLElement).getAttribute("type") === "radio") useDup.getState().pilihSalinan(g.id, f.path);
                    }}
                    className={cx("flex min-h-0 min-w-0 gap-1 overflow-hidden rounded-card border p-2", sempit ? "gap-2" : "flex-col", dipilih ? "border-accent" : "border-line")}
                  >
                    {foto ? <Preview path={f.path} mode="kartu" onHasil={i === 0 ? onHasil : undefined} className={cx("h-32 shrink-0 overflow-hidden rounded-control bg-raised", sempit && "h-28! w-24")} /> : null}
                    <div className="flex min-w-0 flex-1 flex-col gap-1">
                    <Radio
                      name={idNama}
                      value={f.path}
                      checked={dipilih}
                      onChange={(p) => useDup.getState().pilihSalinan(g.id, p)}
                      className="items-start!"
                      label={
                        <span className="min-w-0 text-small">
                          <span className={cx("block", dipilih ? "font-semibold" : "text-sec")}>{tujuan(dipilih, tandai, f.path === g.keep.terlama)}</span>
                          <span className="sr-only">Salinan {i + 1} dari {formatCount(g.files_total)}: </span>
                          <PathBeda path={f.path} beda={beda} max={foto ? 56 : 72} />
                        </span>
                      }
                    />
                    {g.files.includes(f) ? null : <p className="text-meta text-sec">Salinan ini di luar {formatCount(g.files.length)} yang tampil, jadi waktunya tidak diketahui.</p>}
                    <Waktu f={f} />
                    <div className="flex items-center gap-2">
                      {f.protected ? <Gembok /> : null}
                      {aksi(f.path)}
                    </div>
                    </div>
                  </div>
                );
              })}
            </div>
          ))}
        </div>
      </div>
      <p data-testid="path-lengkap" className="text-meta break-all text-sec">
        Path lengkap: {ditunjuk}
      </p>
    </div>
  );
}

/** Foto berdampingan dalam ukuran besar, dua salinan sekali tampil (R-18). */
export function Bandingkan({ g, salinan, keep, beda, onClose }: { g: DupGroup; salinan: DupFile[]; keep: string; beda: Beda; onClose: () => void }) {
  const [awal, setAwal] = useState(0);
  const id = useId();
  const mulai = Math.min(awal, Math.max(salinan.length - 2, 0));
  const tampil = salinan.slice(mulai, mulai + 2);
  return (
    <Dialog open labelledBy={id} onClose={onClose} className="flex h-full max-w-[1120px]! flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <h2 id={id} className="mr-auto text-panel font-semibold text-text">Bandingkan besar</h2>
        <p role="status" className="text-small text-sec">
          Salinan <Num>{formatCount(mulai + 1)}</Num> sampai <Num>{formatCount(mulai + tampil.length)}</Num> dari <Num>{formatCount(g.files_total)}</Num>
        </p>
        {salinan.length > 2 ? (
          <>
            <Button size="sm" disabled={mulai === 0} onClick={() => setAwal(Math.max(mulai - 2, 0))}>Sebelumnya</Button>
            <Button size="sm" disabled={mulai + 2 >= salinan.length} onClick={() => setAwal(mulai + 2)}>Berikutnya</Button>
          </>
        ) : null}
        <Button size="sm" keycap="Esc" onClick={onClose}>Tutup</Button>
      </div>
      <div role="radiogroup" aria-label="Salinan yang disimpan" className="grid min-h-0 flex-1 grid-cols-2 grid-rows-[minmax(0,1fr)] gap-3">
        {tampil.map((f) => (
          <div key={f.path} className={cx("flex min-h-0 min-w-0 flex-col gap-2 rounded-card border p-2", f.path === keep ? "border-accent" : "border-line")}>
            <Preview path={f.path} mode="besar" className="flex-1 overflow-hidden rounded-control bg-raised" />
            <Radio
              name={id}
              value={f.path}
              checked={f.path === keep}
              onChange={(p) => useDup.getState().pilihSalinan(g.id, p)}
              className="items-start!"
              label={
                <span className="min-w-0 text-small">
                  <span className="block">{f.path === keep ? "Disimpan" : "Simpan yang ini"}</span>
                  <PathBeda path={f.path} beda={beda} max={96} />
                </span>
              }
            />
            <Waktu f={f} />
          </div>
        ))}
      </div>
    </Dialog>
  );
}
