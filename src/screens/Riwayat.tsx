/** Layar Riwayat (R-33, R-34, R-31, R-31a): operasi Lega, urungkan, dan kosongkan Recycle Bin atau karantina. */
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { History, Trash2 } from "lucide-react";
import { Button } from "../components/Button";
import { Dialog } from "../components/Dialog";
import { Num } from "../components/Num";
import { Spinner } from "../components/Spinner";
import { TeksPath } from "../components/TeksPath";
import { VirtualList } from "../components/VirtualList";
import { mintaKosongkanBin, mintaKosongkanKarantina, mintaUrung, useAksi } from "../lib/actions";
import { api, toAppError } from "../lib/api";
import { cx } from "../lib/cx";
import { driveLetter, recycleText, recycleView } from "../lib/drive";
import { bytesOrNA, formatCount, formatWaktu } from "../lib/format";
import { ROW_TWO_LINES } from "../lib/layout";
import { NAMA_OPERASI, NAMA_STATUS, penjelasanStatus, ringkasItem, sebabSingkat } from "../lib/riwayat";
import { useApp } from "../lib/store";
import type { HistoryRow, OpItem } from "../lib/types";

const HALAMAN = 100;
const ukuran = (n: number | null) => bytesOrNA(n);

/** Entri dari backend, per halaman. Dimuat ulang tiap sebuah operasi selesai; jawaban lama dibuang. */
function useEntri(aktif: boolean) {
  const versi = useAksi((s) => s.versiRiwayat);
  const jumlah = useApp((s) => s.historyCount);
  const [data, setData] = useState<{ total: number; hal: Record<number, HistoryRow[]> } | null>(null);
  const [galat, setGalat] = useState<string | null>(null);
  const [ulang, setUlang] = useState(0);
  const generasi = useRef(0);
  const diminta = useRef(new Set<number>());

  const muat = useCallback((p: number) => {
    if (diminta.current.has(p)) return;
    diminta.current.add(p);
    const milik = generasi.current;
    api.history({ offset: p * HALAMAN, limit: HALAMAN }).then(
      (r) => {
        if (milik !== generasi.current) return;
        setGalat(null);
        setData((d) => ({ total: r.total, hal: { ...(d && d.total === r.total ? d.hal : {}), [p]: r.items } }));
      },
      (e) => {
        if (milik !== generasi.current) return;
        diminta.current.delete(p);
        // Daftar kosong berarti "tidak ada apa-apa"; yang benar adalah "tidak terbaca".
        setData(null);
        setGalat(toAppError(e).pesan);
      },
    );
  }, []);

  useEffect(() => {
    if (!aktif) return;
    generasi.current++;
    diminta.current.clear();
    setData((d) => (d ? { total: d.total, hal: {} } : d));
    muat(0);
    return () => {
      generasi.current++;
    };
  }, [aktif, versi, jumlah, ulang, muat]);

  return { data, galat, muat, cobaLagi: () => setUlang((n) => n + 1) };
}

function RecycleBin() {
  const drives = useApp((s) => s.drives);
  const sibuk = useAksi((s) => s.sibuk);
  if (!drives) return null;
  return (
    <ul aria-label="Recycle Bin per drive" className="flex shrink-0 flex-wrap gap-2">
      {drives.map((d) => {
        const huruf = driveLetter(d);
        const v = recycleView(d);
        const bisa = v?.jenis === "ada" && !v.kosong;
        return (
          <li key={d.root} className="flex min-h-11 items-center gap-3 rounded-control border border-line bg-card px-3 py-2 text-small">
            <span className="font-semibold text-text">{huruf}</span>
            <span className="text-sec">{v?.jenis === "ada" && !v.kosong ? <>Recycle Bin <Num>{v.ukuran}</Num> · <Num>{v.item}</Num></> : (recycleText(d) ?? "Recycle Bin: Tidak tersedia")}</span>
            {bisa ? (
              <Button size="sm" icon={Trash2} disabled={sibuk !== null} aria-label={`Kosongkan Recycle Bin drive ${huruf}`} onClick={() => mintaKosongkanBin(d.root)}>
                Kosongkan Recycle Bin
              </Button>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}

function Detail({ baris, onClose }: { baris: HistoryRow; onClose: () => void }) {
  const judul = useId();
  const [items, setItems] = useState<OpItem[]>([]);
  const [total, setTotal] = useState<number | null>(null);
  const [galat, setGalat] = useState<string | null>(null);
  const [memuat, setMemuat] = useState(true);
  const [dari, setDari] = useState(0);
  const penjelasan = penjelasanStatus(baris);

  useEffect(() => {
    let lepas = false;
    setMemuat(true);
    setGalat(null);
    api.historyItems({ op_id: baris.id, offset: dari, limit: HALAMAN }).then(
      (r) => {
        if (lepas) return;
        setItems((lama) => [...lama.slice(0, dari), ...r.items]);
        setTotal(r.total);
        setMemuat(false);
      },
      (e) => {
        if (lepas) return;
        setGalat(toAppError(e).pesan);
        setMemuat(false);
      },
    );
    return () => {
      lepas = true;
    };
  }, [baris.id, dari]);

  return (
    <Dialog open labelledBy={judul} onClose={onClose}>
      <h2 id={judul} className="text-panel font-semibold text-text">{NAMA_OPERASI[baris.jenis]}</h2>
      <p className="mt-1 text-small text-sec">
        {formatWaktu(baris.time)} · {NAMA_STATUS[baris.status]}
      </p>
      {penjelasan ? <p className="mt-2 text-small text-text">{penjelasan}</p> : null}
      {baris.tujuan ? <p className="mt-2 text-small text-sec">Ke <TeksPath teks={baris.tujuan} /></p> : null}
      {total !== null ? (
        <p className="mt-3 text-meta text-sec">
          <Num>{formatCount(items.length)}</Num> dari <Num>{formatCount(total)}</Num> item
        </p>
      ) : null}
      <ul aria-label="Item dalam operasi" tabIndex={0} className="mt-2 max-h-60 overflow-auto rounded-control border border-line p-2 text-small">
        {items.map((i, n) => (
          <li key={n} className="py-1">
            <span className="text-text"><TeksPath teks={i.from} /></span>
            <span className="block text-meta text-sec">
              <Num>{ukuran(i.size)}</Num>
              {i.error ? ` · ${i.error}` : i.ok ? null : " · Tidak dikerjakan"}
              {i.dipulihkan ? <> · Dikembalikan ke <TeksPath teks={i.dipulihkan} /></> : null}
            </span>
          </li>
        ))}
      </ul>
      {memuat ? <p role="status" className="mt-2 flex items-center gap-2 text-small text-sec"><Spinner />Memuat…</p> : null}
      {galat ? <p role="alert" className="mt-2 text-small text-text">{galat}</p> : null}
      <div className="mt-4 flex justify-end gap-2">
        {total !== null && items.length < total && !memuat ? <Button onClick={() => setDari(items.length)}>Muat lagi</Button> : null}
        <Button keycap="Esc" onClick={onClose}>Tutup</Button>
      </div>
    </Dialog>
  );
}

/** Ruang di bawah daftar menurut jumlah toast (88 px per toast). */
const RUANG_TOAST = ["", "pb-22", "pb-44", "pb-66"];

export function Riwayat() {
  const status = useApp((s) => s.status);
  const mati = status?.riwayat_tersedia === false;
  const sibuk = useAksi((s) => s.sibuk);
  // Toast menempati sudut bawah: daftar memberinya tempat supaya tombol baris terakhir tidak tertutup.
  const toast = useApp((s) => s.toasts.length);
  const { data, galat, muat, cobaLagi } = useEntri(!mati);
  const [detail, setDetail] = useState<HistoryRow | null>(null);
  const hal = data?.hal;
  const entri = useCallback((i: number): HistoryRow | undefined => hal?.[Math.floor(i / HALAMAN)]?.[i % HALAMAN], [hal]);
  const kunci = useCallback((i: number) => entri(i)?.id ?? null, [entri]);
  const tampil = useCallback(
    (indeks: number[]) => {
      for (const p of new Set(indeks.map((i) => Math.floor(i / HALAMAN)))) if (!hal?.[p]) muat(p);
    },
    [hal, muat],
  );

  return (
    <section aria-labelledby="judul-riwayat" className={cx("flex h-full flex-col gap-3", RUANG_TOAST[Math.min(toast, RUANG_TOAST.length - 1)])}>
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
        <h1 id="judul-riwayat" className="text-panel font-semibold text-text">Riwayat</h1>
        <p className="text-meta text-sec">Ctrl+Z mengurungkan operasi terakhir</p>
      </div>
      <RecycleBin />
      {mati || galat ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 rounded-card border border-line bg-card px-4 text-center">
          <h2 className="text-panel font-semibold text-text">Riwayat tidak bisa dibaca</h2>
          <p role="alert" className="text-body text-sec">{mati ? status?.riwayat_pesan : galat}</p>
          <Button onClick={() => (mati ? void useApp.getState().loadStatus() : cobaLagi())}>Coba lagi</Button>
        </div>
      ) : !data ? (
        <p role="status" className="flex items-center gap-2 text-body text-sec"><Spinner />Memuat riwayat…</p>
      ) : data.total === 0 ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 rounded-card border border-line bg-card px-4 text-center">
          <History aria-hidden="true" size={32} className="text-sec" />
          <h2 className="text-panel font-semibold text-text">Belum ada riwayat</h2>
          <p className="max-w-[360px] text-body text-sec">Setiap hapus, karantina, dan pindah dicatat di sini supaya bisa diurungkan.</p>
        </div>
      ) : (
        <div className="min-h-45 flex-1 rounded-card border border-line bg-card">
          <VirtualList
            role="list"
            label="Operasi terbaru"
            rowHeight={ROW_TWO_LINES}
            count={data.total}
            getKey={kunci}
            onTampil={tampil}
            renderRow={(i) => {
              const b = entri(i);
              if (!b) return <p className="px-4 text-small text-sec">Memuat…</p>;
              const penjelasan = penjelasanStatus(b);
              const sebut = `${NAMA_OPERASI[b.jenis]} ${ringkasItem(b)}, ${formatWaktu(b.time)}`;
              return (
                <div className="flex h-full min-w-0 flex-1 items-center gap-3 px-4">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-small text-text">
                      <span className="font-semibold">{NAMA_OPERASI[b.jenis]}</span> · {ringkasItem(b)}
                    </p>
                    {/* Status dan sebabnya di depan: ujung baris yang sempit dipotong. */}
                    <p className="truncate text-meta text-sec" title={penjelasan ?? undefined}>
                      <span className="text-text">{NAMA_STATUS[b.status]}</span>
                      {sebabSingkat(b) ? `: ${sebabSingkat(b)}` : ""} · {formatWaktu(b.time)} · <Num>{formatCount(b.item_total)}</Num> item ·{" "}
                      <Num>{ukuran(b.size)}</Num>
                    </p>
                  </div>
                  <Button size="sm" kind="ghost" aria-label={`Detail ${sebut}`} onClick={() => setDetail(b)}>Detail</Button>
                  {b.bisa_diurungkan ? <Button size="sm" disabled={sibuk !== null} aria-label={`Urungkan ${sebut}`} onClick={() => mintaUrung(b)}>Urungkan</Button> : null}
                  {b.bisa_dikosongkan ? (
                    <Button size="sm" icon={Trash2} disabled={sibuk !== null} aria-label={`Kosongkan ${sebut}`} onClick={() => mintaKosongkanKarantina(b)}>Kosongkan</Button>
                  ) : null}
                </div>
              );
            }}
          />
        </div>
      )}
      {detail ? <Detail baris={detail} onClose={() => setDetail(null)} /> : null}
    </section>
  );
}
