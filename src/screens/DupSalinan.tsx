/** Salinan satu grup duplikat: kartu pilihan yang disimpan dan "Bandingkan besar" (R-17, R-18). */
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useVirtualizer, defaultRangeExtractor } from "@tanstack/react-virtual";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { Dialog } from "../components/Dialog";
import { Num } from "../components/Num";
import { Preview } from "../components/Preview";
import { Radio } from "../components/Radio";
import { TeksPath } from "../components/TeksPath";
import { pendekkan } from "../lib/bedaPath";
import { cx } from "../lib/cx";
import { useDup } from "../lib/dupes";
import { formatCount, formatWaktu } from "../lib/format";
import type { DupFile, DupGroup, PreviewResult } from "../lib/types";
import { Gembok } from "./umum";

const FOTO = /\.(jpe?g|png|webp|gif|bmp|heic|heif)$/i;
export const isFoto = (g: DupGroup) => FOTO.test(g.files[0].path);

/** Perkiraan tinggi satu baris kartu; tinggi sebenarnya diukur sesudah dirender. */
const TINGGI_FOTO = 144;
const TINGGI_BARIS = 120;
/** Di bawah lebar ini dua kartu terlalu sempit untuk tanggalnya. */
const LEBAR_DUA_KARTU = 370;
/** Lebar rata-rata satu huruf path, untuk menaksir sasaran panjang (tiga baris per kartu). */
const PX_PER_HURUF = 7;

function PathBeda({ path, tampil }: { path: string; tampil: string }) {
  return (
    <span data-path title={path} className="min-w-0 text-small text-text">
      <span aria-hidden="true">
        <TeksPath teks={tampil} />
      </span>
    </span>
  );
}

/** Tampilan pendek tiap path di grup: tidak ada dua yang sama (AC-21). */
function usePendek(salinan: DupFile[], max: number): Map<string, string> {
  return useMemo(() => {
    const paths = salinan.map((f) => f.path);
    const tampil = pendekkan(paths, max);
    return new Map(paths.map((p, i) => [p, tampil[i]]));
  }, [salinan, max]);
}

const Waktu = ({ f }: { f: DupFile }) => (
  <dl className="grid grid-cols-[auto_1fr] gap-x-1 text-meta text-sec">
    <dt>Dibuat </dt>
    <dd><Num>{formatWaktu(f.created)}</Num></dd>
    <dt>Diubah </dt>
    <dd><Num>{formatWaktu(f.mtime)}</Num></dd>
  </dl>
);

/** Label tujuan satu salinan. Merah hanya untuk tombol hapus (penjaga gaya), jadi labelnya netral. */
const tujuan = (dipilih: boolean, tandai: boolean, saran: boolean) =>
  dipilih ? (tandai ? "Disimpan" : saran ? "Disarankan disimpan" : "Disimpan bila ditandai") : tandai ? "Ke Recycle Bin" : "Salinan lain";

/** Kalimat keadaan grup, sama di panel dan di "Bandingkan besar". */
export const kalimatTanda = (tandai: boolean, jumlah: number) =>
  tandai
    ? `Grup ini ditandai: ${formatCount(jumlah - 1)} salinan selain yang disimpan akan ke Recycle Bin saat dihapus.`
    : "Grup ini belum ditandai, jadi tidak ada salinannya yang akan dihapus.";

/** Radio satu salinan. Klik pada radio yang sudah terpilih tidak memicu `change`, tetapi tetap dianggap memilih. */
function PilihSalinan({ g, f, nama, keep, tandai, nomor }: { g: DupGroup; f: DupFile; nama: string; keep: string; tandai: boolean; nomor: number }) {
  const dipilih = f.path === keep;
  const pilih = () => useDup.getState().pilihSalinan(g.id, f.path);
  return (
    <div
      className="min-w-0 flex-1"
      onClick={(e) => {
        if ((e.target as HTMLElement).getAttribute("type") === "radio") pilih();
      }}
    >
      <Radio
        name={nama}
        value={f.path}
        checked={dipilih}
        onChange={pilih}
        label={
          <span className={cx("min-w-0 text-small", dipilih ? "font-semibold" : "text-sec")}>
            {tujuan(dipilih, tandai, f.path === g.keep.terlama)}
            <span className="sr-only">. Salinan {nomor} dari {formatCount(g.files_total)}: {f.path}</span>
          </span>
        }
      />
    </div>
  );
}

/**
 * Kartu salinan, divirtualisasi terhadap gulir panel (satu daerah gulir): 1.000 salinan tetap ringan dan hanya
 * pratinjau yang terlihat yang dimuat (R-U7).
 */
export function DaftarSalinan({
  g, salinan, keep, tandai, gulir, aksi, onHasil, onGalat,
}: {
  g: DupGroup;
  salinan: DupFile[];
  keep: string;
  tandai: boolean;
  /** Panel yang menggulir. */
  gulir: HTMLElement | null;
  aksi: (path: string) => ReactNode;
  onHasil: (r: PreviewResult) => void;
  onGalat: () => void;
}) {
  const foto = isFoto(g);
  const induk = useRef<HTMLDivElement>(null);
  const [lebar, setLebar] = useState(0);
  const [atas, setAtas] = useState(0);
  useLayoutEffect(() => {
    const el = induk.current;
    if (!el) return;
    const ukur = () => setLebar(el.clientWidth);
    ukur();
    const amati = new ResizeObserver(ukur);
    amati.observe(el);
    return () => amati.disconnect();
  }, []);
  // Jarak daftar dari puncak panel bisa berubah (keterangan bertambah), jadi diukur tiap render.
  useLayoutEffect(() => {
    const y = induk.current?.offsetTop ?? 0;
    if (y !== atas) setAtas(y);
  });
  // Lebar 0 = belum diukur.
  const kolom = lebar > 0 && lebar < LEBAR_DUA_KARTU ? 1 : 2;
  const lebarTeks = (lebar - (kolom - 1) * 8) / kolom - 16 - (foto ? 60 : 0);
  const max = lebar > 0 ? Math.min(Math.max(Math.floor(lebarTeks / PX_PER_HURUF) * 3, 32), 120) : 56;
  const pendek = usePendek(salinan, max);
  const tinggi = foto ? TINGGI_FOTO : TINGGI_BARIS;
  const baris = Math.ceil(salinan.length / kolom);
  /** Kartu yang difokus, beserta simpanan saat itu: sesudah pilihan berubah lewat jalan lain, fokus lama tidak berlaku. */
  const [fokus, setFokus] = useState<{ i: number; keep: string } | null>(null);
  const mintaFokus = useRef(false);
  const idNama = useId();
  const v = useVirtualizer({
    count: baris,
    getScrollElement: () => gulir,
    estimateSize: () => tinggi,
    measureElement: (el) => el.getBoundingClientRect().height || tinggi,
    scrollMargin: atas,
    overscan: 1,
    // Baris berisi radio yang sedang difokus tetap di DOM, supaya fokus tidak jatuh ke body saat digulir.
    rangeExtractor: (r) => {
      const dasar = defaultRangeExtractor(r);
      const b = fokus === null ? null : Math.floor(fokus.i / kolom);
      return b === null || b >= baris || dasar.includes(b) ? dasar : [...dasar, b].sort((x, y) => x - y);
    },
  });

  useEffect(() => {
    if (!mintaFokus.current || fokus === null) return;
    mintaFokus.current = false;
    const kartu = induk.current?.querySelector<HTMLElement>(`[data-salinan="${fokus.i}"]`);
    kartu?.querySelector<HTMLInputElement>('input[type="radio"]')?.focus({ preventScroll: true });
    kartu?.scrollIntoView?.({ block: "nearest" });
  });

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if ((e.target as HTMLElement).getAttribute("type") !== "radio") return;
    const arah: Record<string, number> = { ArrowRight: 1, ArrowDown: kolom, ArrowLeft: -1, ArrowUp: -kolom, Home: 0, End: 0 };
    if (!(e.key in arah)) return;
    // Selalu dicegah: panah bawaan radio akan mengganti pilihan sendiri.
    e.preventDefault();
    if (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    const kini = Number((e.target as HTMLElement).closest("[data-salinan]")?.getAttribute("data-salinan"));
    const j = e.key === "Home" ? 0 : e.key === "End" ? salinan.length - 1 : kini + arah[e.key];
    // Tombol yang tidak menuju ke mana pun tidak menandai grup dan tidak memindah simpanan.
    if (j === kini || j < 0 || j >= salinan.length) return;
    useDup.getState().pilihSalinan(g.id, salinan[j].path);
    mintaFokus.current = true;
    setFokus({ i: j, keep: salinan[j].path });
  }

  const ditunjuk = (fokus !== null && fokus.keep === keep ? salinan[fokus.i]?.path : undefined) ?? keep;
  return (
    <div className="flex shrink-0 flex-col gap-1">
      <div
        ref={induk}
        role="radiogroup"
        aria-label="Salinan yang disimpan"
        className="relative"
        style={{ height: v.getTotalSize() }}
        onKeyDown={onKeyDown}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setFokus(null);
        }}
      >
        {v.getVirtualItems().map((x) => (
          <div
            key={x.key}
            ref={v.measureElement}
            data-index={x.index}
            className={cx("absolute top-0 left-0 grid w-full gap-2 pb-2", kolom === 2 && "grid-cols-2")}
            style={{ transform: `translateY(${x.start - atas}px)` }}
          >
            {salinan.slice(x.index * kolom, x.index * kolom + kolom).map((f, k) => {
              const i = x.index * kolom + k;
              return (
                <div
                  key={f.path}
                  data-salinan={i}
                  onFocus={() => setFokus({ i, keep })}
                  className={cx("flex min-w-0 flex-col gap-1 rounded-card border p-2", f.path === keep ? "border-accent bg-raised" : "border-line")}
                >
                  <div className="flex items-center gap-1">
                    <PilihSalinan g={g} f={f} nama={idNama} keep={keep} tandai={tandai} nomor={i + 1} />
                    {f.protected ? <Gembok /> : null}
                    {aksi(f.path)}
                  </div>
                  <div className="flex items-start gap-2">
                    {foto ? <Preview path={f.path} mode="kartu" onHasil={onHasil} onGalat={onGalat} className="size-12 shrink-0 overflow-hidden rounded-control bg-raised lg:size-14" /> : null}
                    <PathBeda path={f.path} tampil={pendek.get(f.path) ?? f.path} />
                  </div>
                  {g.files.includes(f) ? null : <p className="text-meta text-sec">Salinan ini di luar {formatCount(g.files.length)} yang tampil, jadi waktunya tidak diketahui.</p>}
                  <Waktu f={f} />
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <p data-testid="path-lengkap" className="text-meta text-sec">
        Path lengkap: <TeksPath teks={ditunjuk} />
      </p>
    </div>
  );
}

/** Foto berdampingan dalam ukuran besar, dua salinan sekali tampil (R-18). */
export function Bandingkan({ g, salinan, keep, tandai, onClose }: { g: DupGroup; salinan: DupFile[]; keep: string; tandai: boolean; onClose: () => void }) {
  const [awal, setAwal] = useState(0);
  const id = useId();
  const mulai = Math.min(awal, Math.max(salinan.length - 2, 0));
  const tampil = salinan.slice(mulai, mulai + 2);
  const pendek = usePendek(salinan, 96);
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
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <Checkbox checked={tandai} onChange={(v) => useDup.getState().setTanda(g.id, v)} label="Tandai grup ini" />
        <p className="text-small text-sec">{kalimatTanda(tandai, g.files_total)}</p>
      </div>
      <div role="radiogroup" aria-label="Salinan yang disimpan" className="grid min-h-0 flex-1 grid-cols-2 grid-rows-[minmax(0,1fr)] gap-3">
        {tampil.map((f, k) => (
          <div key={f.path} className={cx("flex min-h-0 min-w-0 flex-col gap-2 rounded-card border p-2", f.path === keep ? "border-accent" : "border-line")}>
            <Preview path={f.path} mode="besar" className="flex-1 overflow-hidden rounded-control bg-raised" />
            <div className="flex">
              <PilihSalinan g={g} f={f} nama={id} keep={keep} tandai={tandai} nomor={mulai + k + 1} />
            </div>
            <PathBeda path={f.path} tampil={pendek.get(f.path) ?? f.path} />
            <Waktu f={f} />
          </div>
        ))}
      </div>
    </Dialog>
  );
}
