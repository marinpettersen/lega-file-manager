import { useCallback, useEffect, useMemo, useState } from "react";
import { File, HardDrive, Play } from "lucide-react";
import { Button } from "../components/Button";
import { Num } from "../components/Num";
import { PathText } from "../components/PathText";
import { Spinner } from "../components/Spinner";
import { ColumnHeader, GridCell, VirtualList } from "../components/VirtualList";
import { api, toAppError } from "../lib/api";
import { cx } from "../lib/cx";
import { formatBytes, formatCount, relTimeOrNA } from "../lib/format";
import { ROW_TWO_LINES } from "../lib/layout";
import { namaDanFolder } from "../lib/path";
import { usePindai } from "../lib/scan";
import { useApp, useSelectedDrive } from "../lib/store";
import type { BigFile, BigKind, TopFiles } from "../lib/types";
import { BilahPilihan, Gembok, useSekarang } from "./umum";

const MB = 1024 ** 2;
const UKURAN_MIN = [
  { nilai: 100 * MB, nama: "100 MB" },
  { nilai: 500 * MB, nama: "500 MB" },
  { nilai: 1024 * MB, nama: "1 GB" },
];
const JENIS: { nilai: BigKind | null; nama: string }[] = [
  { nilai: null, nama: "Semua" },
  { nilai: "video", nama: "Video" },
  { nilai: "arsip", nama: "Arsip" },
  { nilai: "imagedisk", nama: "Image disk" },
  { nilai: "installer", nama: "Installer" },
];
const NAMA_JENIS: Record<BigKind, string> = {
  video: "Video", arsip: "Arsip", imagedisk: "Image disk", installer: "Installer", gambar: "Gambar",
  dokumen: "Dokumen", teks: "Teks", audio: "Audio", lainnya: "Lainnya",
};
const KOLOM = "minmax(0,1fr) 96px 96px 112px";
const kunciFile = (f: BigFile) => `${f.root}|${f.id}|${f.path}`;

function Saringan<T>({ label, pilihan, nilai, onPilih }: { label: string; pilihan: { nilai: T; nama: string }[]; nilai: T; onPilih: (v: T) => void }) {
  return (
    <div role="group" aria-label={label} className="flex rounded-control border border-line bg-card p-1">
      {pilihan.map((p) => (
        <button
          key={p.nama}
          type="button"
          aria-pressed={p.nilai === nilai}
          onClick={() => onPilih(p.nilai)}
          className={cx("h-7 rounded-control px-3 text-meta whitespace-nowrap", p.nilai === nilai ? "bg-raised font-semibold text-text" : "text-sec hover:text-text")}
        >
          {p.nama}
        </button>
      ))}
    </div>
  );
}

/** Layar File Besar (R-11): 500 file terbesar dari semua hasil pindaian. */
export function FileBesar() {
  const scans = usePindai((s) => s.scans);
  const galatDaftar = usePindai((s) => s.galatDaftar);
  const revisi = usePindai((s) => s.revisi);
  const { drive } = useSelectedDrive();
  const [min, setMin] = useState(UKURAN_MIN[0].nilai);
  const [jenis, setJenis] = useState<BigKind | null>(null);
  const [hasil, setHasil] = useState<TopFiles | null>(null);
  const [galat, setGalat] = useState<string | null>(null);
  const [memuat, setMemuat] = useState(true);
  const [pilih, setPilih] = useState<string | null>(null);
  const [ulang, setUlang] = useState(0);
  const now = useSekarang();
  const ada = (scans?.length ?? 0) > 0;

  useEffect(() => {
    if (!ada) return;
    let lepas = false; // jawaban saringan lama dibuang
    setMemuat(true);
    api.topFiles({ min_size: min, kind: jenis, limit: 500 }).then(
      (r) => {
        if (lepas) return;
        setHasil(r);
        setGalat(null);
        setMemuat(false);
      },
      (e) => {
        if (lepas) return;
        // Baris dan hitungan milik saringan sebelumnya tidak boleh tampil di bawah saringan ini.
        setHasil(null);
        setGalat(toAppError(e).pesan);
        setMemuat(false);
      },
    );
    return () => {
      lepas = true;
    };
  }, [ada, min, jenis, revisi, ulang]);

  const items = useMemo(() => (ada ? (hasil?.items ?? []) : []), [ada, hasil]);
  const kunciBaris = useCallback((i: number) => kunciFile(items[i]), [items]);
  const terpilih = items.find((f) => kunciFile(f) === pilih) ?? items[0] ?? null;
  const usang = scans?.filter((s) => s.perlu_pindai_ulang) ?? [];

  if (scans === null && galatDaftar) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
        <HardDrive aria-hidden="true" size={32} className="text-sec" />
        <h1 className="text-panel font-semibold text-text">Hasil pindaian tidak bisa dibaca</h1>
        <p role="alert" className="text-body text-sec">{galatDaftar.pesan}</p>
        <Button onClick={() => void usePindai.getState().muat()}>Coba lagi</Button>
      </div>
    );
  }

  if (scans !== null && !ada) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
        <HardDrive aria-hidden="true" size={32} className="text-sec" />
        <h1 className="text-panel font-semibold text-text">Belum ada hasil pindaian</h1>
        <p className="max-w-[360px] text-body text-sec">File besar dicari di hasil pindaian. Pindai drive atau folder dulu.</p>
        {drive?.status === "siap" ? (
          <Button kind="primary" icon={Play} className="mt-2" onClick={() => useApp.getState().requestScan(drive.root)}>Pindai {drive.root.slice(0, 2)}</Button>
        ) : null}
      </div>
    );
  }

  return (
    <section className="flex h-full flex-col gap-3" aria-busy={memuat || undefined}>
      <div className="flex shrink-0 flex-wrap items-center gap-3">
        <h1 className="mr-auto text-panel font-semibold text-text">File Besar</h1>
        <Saringan label="Ukuran minimal" pilihan={UKURAN_MIN} nilai={min} onPilih={setMin} />
        <Saringan label="Jenis file" pilihan={JENIS} nilai={jenis} onPilih={setJenis} />
      </div>
      {usang.map((s) => (
        <div key={s.root} className="flex shrink-0 items-center gap-3 rounded-card border border-line bg-raised px-4 py-2">
          <p className="min-w-0 flex-1 truncate text-small text-text">Hasil pindaian {s.root} mungkin usang.</p>
          <Button size="sm" onClick={() => useApp.getState().requestScan(s.root)}>Pindai ulang</Button>
        </div>
      ))}
      {galat ? (
        <p role="alert" className="shrink-0 text-small text-text">
          {galat} <Button size="sm" onClick={() => setUlang((n) => n + 1)}>Coba lagi</Button>
        </p>
      ) : null}
      {memuat && hasil ? (
        <p className="flex shrink-0 items-center gap-2 text-small text-sec" role="status">
          <Spinner className="size-3" />Memperbarui daftar…
        </p>
      ) : hasil ? (
        <p className="shrink-0 text-small text-sec" role="status">
          <Num>{formatCount(hasil.total)}</Num> file cocok dari semua hasil pindaian
          {hasil.total > items.length ? <>, menampilkan <Num>{formatCount(items.length)}</Num> terbesar</> : null}
        </p>
      ) : null}
      {hasil && items.length === 0 ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 rounded-card border border-line bg-card text-center">
          <File aria-hidden="true" size={32} className="text-sec" />
          <p className="text-body text-sec">Tidak ada file di atas {UKURAN_MIN.find((u) => u.nilai === min)!.nama} untuk jenis ini.</p>
        </div>
      ) : items.length > 0 ? (
        <div className="min-h-45 flex-1 rounded-card border border-line bg-card">
          <VirtualList
            role="grid"
            label="File terbesar"
            columns={KOLOM}
            rowHeight={ROW_TWO_LINES}
            count={items.length}
            getKey={kunciBaris}
            activeKey={terpilih ? kunciFile(terpilih) : undefined}
            onActiveKeyChange={(k) => setPilih(String(k))}
            header={
              <>
                <ColumnHeader>Nama</ColumnHeader>
                <ColumnHeader className="justify-end pr-3">Ukuran</ColumnHeader>
                <ColumnHeader>Jenis</ColumnHeader>
                <ColumnHeader>Diubah</ColumnHeader>
              </>
            }
            renderRow={(i) => {
              const f = items[i];
              const { nama, folder } = namaDanFolder(f.path);
              return (
                <>
                  <GridCell className="pr-3">
                    <span className="min-w-0">
                      <span className="flex min-w-0 items-center gap-2">
                        <span className="truncate" title={nama}>{nama}</span>
                        {f.protected ? <Gembok /> : null}
                      </span>
                      <span className="block truncate text-meta text-sec"><PathText path={folder} max={56} /></span>
                    </span>
                  </GridCell>
                  <GridCell className="justify-end pr-3"><Num className="whitespace-nowrap">{formatBytes(f.size)}</Num></GridCell>
                  <GridCell><span className="truncate text-small">{NAMA_JENIS[f.kind]}</span></GridCell>
                  <GridCell><span className="truncate text-small">{relTimeOrNA(f.mtime, now)}</span></GridCell>
                </>
              );
            }}
          />
        </div>
      ) : galat ? null : (
        <p className="text-body text-sec">Memuat…</p>
      )}
      {terpilih ? <BilahPilihan nama={namaDanFolder(terpilih.path).nama} ukuran={formatBytes(terpilih.size)} path={terpilih.path} terlindungi={terpilih.protected} /> : null}
    </section>
  );
}
