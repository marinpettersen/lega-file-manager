import { useEffect, useRef, useState, type ReactNode } from "react";
import { ChevronDown, Copy, Eraser, File, FolderInput, HardDrive, History, LayoutGrid, Trash2, TriangleAlert, Unplug, Usb, type LucideIcon } from "lucide-react";
import { api, toAppError } from "../lib/api";
import { driveFree, driveLetter, driveTitle, isLowSpace, recycleText, recycleView, usedFraction } from "../lib/drive";
import { formatCount, NA } from "../lib/format";
import { cx } from "../lib/cx";
import { MENU_ROW } from "../lib/layout";
import { notify, useApp, useSelectedDrive, type Screen } from "../lib/store";
import type { DriveDto } from "../lib/types";
import { Button } from "./Button";
import { ConfirmDialog } from "./ConfirmDialog";
import { Meter } from "./Meter";
import { Num } from "./Num";
import { Spinner } from "./Spinner";

const MENU: { screen: Screen; label: string; icon: LucideIcon }[] = [
  { screen: "peta", label: "Peta Disk", icon: LayoutGrid },
  { screen: "besar", label: "File Besar", icon: File },
  { screen: "duplikat", label: "Duplikat", icon: Copy },
  { screen: "rapikan", label: "Rapikan", icon: FolderInput },
];

function ikonDrive(d: DriveDto): LucideIcon {
  if (d.status === "tidak_tersedia") return Unplug;
  return d.kind === "Removable" ? Usb : HardDrive;
}

function KartuDrive({ drive, dipilih, onPilih, onKosongkan }: { drive: DriveDto; dipilih: boolean; onPilih: () => void; onKosongkan: () => void }) {
  const judul = driveTitle(drive);
  const siap = drive.status === "siap";
  const Ikon = ikonDrive(drive);
  const bebas = driveFree(drive);
  const used = usedFraction(drive);
  const recycle = recycleView(drive);
  const hampirPenuh = isLowSpace(drive);
  const jenis = [drive.kind, drive.fs].filter(Boolean).join(" · ");
  return (
    <div role="group" aria-label={judul} title={jenis || undefined} aria-current={dipilih ? "true" : undefined} className={cx("rounded-control", dipilih && "bg-raised")}>
      <button
        type="button"
        disabled={!siap}
        aria-pressed={siap ? dipilih : undefined}
        onClick={onPilih}
        className={cx("block w-full rounded-control px-3 py-2 text-left pendek:py-1", siap ? "hover:bg-raised" : "cursor-default")}
      >
        <span className="flex items-center gap-3">
          <Ikon aria-hidden="true" size={16} className="shrink-0 text-sec" />
          <span className={cx("min-w-0 flex-1 truncate text-body", siap ? (dipilih ? "font-medium text-text" : "text-text") : "text-sec")}>{judul}</span>
          {hampirPenuh ? <span className="shrink-0 text-meta font-medium text-text">Hampir penuh</span> : null}
        </span>
        {siap ? (
          <>
            <Meter label={`Ruang terpakai ${judul}`} value={used} tone={hampirPenuh ? "strong" : "ink"} className="mt-2 pendek:hidden" />
            <span className="mt-1 flex items-baseline gap-1 text-meta text-sec pendek:mt-0 pendek:pl-7">
              <Num>{bebas.free}</Num>
              <span>kosong dari</span>
              <Num>{bebas.total}</Num>
            </span>
          </>
        ) : (
          <span className="mt-1 flex items-center gap-2 text-meta text-sec">
            {drive.status === "memeriksa" ? <Spinner className="size-3" /> : null}
            {drive.status === "memeriksa" ? "Memeriksa" : NA}
          </span>
        )}
      </button>
      {recycle ? (
        <div className="px-3 pb-2 text-meta text-sec pendek:flex pendek:items-center pendek:justify-between pendek:gap-2 pendek:pb-0 pendek:pl-10">
          {recycle.jenis === "ada" && !recycle.kosong ? (
            <p className="pendek:truncate">
              <span className="pendek:sr-only">Recycle </span>Bin <Num>{recycle.ukuran}</Num><span className="pendek:hidden"> · <Num>{formatCount(recycle.items)}</Num> item</span>
            </p>
          ) : (
            <p className="pendek:truncate" title={recycle.jenis === "mati" ? "Windows diatur menghapus langsung, jadi Lega tidak menghapus ke drive ini." : undefined}>{recycleText(drive)}</p>
          )}
          {recycle.jenis === "ada" && !recycle.kosong ? (
            // Aksi hapus: teks netral (merah gagal AA di kartu terpilih) dengan ikon sampah merah; tidak pernah merah penuh.
            <button
              type="button"
              onClick={onKosongkan}
              aria-label={`Kosongkan Recycle Bin drive ${driveLetter(drive)}`}
              className="inline-flex h-7 items-center gap-1 rounded-control text-meta font-medium text-text hover:underline"
            >
              <Trash2 aria-hidden="true" size={14} className="text-neg" />
              Kosongkan
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function ItemMenu({ icon: Ikon, label, aktif, onClick, lencana }: { icon: LucideIcon; label: string; aktif: boolean; onClick: () => void; lencana?: ReactNode }) {
  return (
    <li>
      <button
        type="button"
        aria-current={aktif ? "page" : undefined}
        onClick={onClick}
        style={{ height: MENU_ROW }}
        className={cx("flex w-full items-center gap-3 rounded-control px-3 text-body", aktif ? "bg-raised font-medium text-text" : "text-sec hover:bg-raised hover:text-text")}
      >
        <Ikon aria-hidden="true" size={16} className="shrink-0" />
        <span className="flex-1 text-left">{label}</span>
        {lencana}
      </button>
    </li>
  );
}

/** Sisi kiri: semua drive dengan keadaannya (R-1, R-31a) dan menu. Hanya daftar drive yang menggulir; menu selalu terlihat. */
export function Sidebar() {
  const drives = useApp((s) => s.drives);
  const drivesError = useApp((s) => s.drivesError);
  const screen = useApp((s) => s.screen);
  const setScreen = useApp((s) => s.setScreen);
  const selectDrive = useApp((s) => s.selectDrive);
  const { root: terpilih } = useSelectedDrive();
  const historyCount = useApp((s) => s.historyCount);
  const riwayatMati = useApp((s) => s.status?.riwayat_tersedia === false);
  const [kosongkan, setKosongkan] = useState<DriveDto | null>(null);

  const daftarDrive = useRef<HTMLDivElement>(null);
  const [adaSisa, setAdaSisa] = useState(false);
  const periksaSisa = () => {
    const el = daftarDrive.current;
    if (el) setAdaSisa(el.scrollHeight - el.clientHeight - el.scrollTop > 4);
  };
  useEffect(() => {
    periksaSisa();
    const el = daftarDrive.current;
    if (!el) return;
    const amati = new ResizeObserver(periksaSisa);
    amati.observe(el);
    return () => amati.disconnect();
  }, [drives]);

  async function jalankanKosongkan(d: DriveDto) {
    try {
      const r = await api.emptyRecycleBin({ drive: d.root });
      const s = useApp.getState();
      notify.dibebaskan({ freed: r.freed, detail: r.peringatan ?? `Recycle Bin drive ${driveLetter(d)} dikosongkan` });
      void s.refreshDrives();
      void s.loadHistoryCount();
    } catch (e) {
      useApp.getState().pushToast({ tone: "error", message: `Recycle Bin drive ${driveLetter(d)} gagal dikosongkan. ${toAppError(e).pesan}` });
      throw e; // dialog menampilkannya juga dan membiarkan pengguna mencoba lagi
    }
  }

  const rb = kosongkan ? recycleView(kosongkan) : null;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <h2 className="px-3 pb-2 text-meta text-muted">Drive</h2>
      <div ref={daftarDrive} onScroll={periksaSisa} className="min-h-0 flex-1 overflow-y-auto">
        {drivesError && drives ? (
          <div role="alert" className="mb-2 px-3 text-small text-sec">
            <p>Tidak bisa memperbarui daftar drive. {drivesError.pesan}</p>
            <Button size="sm" className="mt-2" onClick={() => void useApp.getState().refreshDrives()}>Coba lagi</Button>
          </div>
        ) : null}
        <div className="flex flex-col gap-1">
          {drives === null ? (
            drivesError ? (
              <div role="alert" className="px-3 text-small text-sec">
                <p>{drivesError.pesan}</p>
                <Button size="sm" className="mt-2" onClick={() => void useApp.getState().loadDrives()}>Coba lagi</Button>
              </div>
            ) : (
              <p className="flex items-center gap-2 px-3 text-small text-sec"><Spinner />Memeriksa drive…</p>
            )
          ) : (
            drives.map((d) => (
              <KartuDrive key={d.root} drive={d} dipilih={d.root === terpilih} onPilih={() => selectDrive(d.root)} onKosongkan={() => setKosongkan(d)} />
            ))
          )}
        </div>
      </div>
      {adaSisa ? (
        <p className="flex shrink-0 items-center gap-2 border-t border-line px-3 pt-1 text-meta text-sec">
          <ChevronDown aria-hidden="true" size={14} />
          Gulir untuk drive lain
        </p>
      ) : null}

      <div className="mt-4 shrink-0 pendek:mt-2">
        <h2 className="px-3 pb-2 text-meta text-muted pendek:sr-only">Analisis</h2>
        <ul className="flex flex-col gap-1 pendek:gap-0">
          {MENU.map((m) => (
            <ItemMenu key={m.screen} icon={m.icon} label={m.label} aktif={screen === m.screen} onClick={() => setScreen(m.screen)} />
          ))}
          {/* Cache & Sampah adalah v0.2: tampil redup, bukan tautan, tidak bisa difokus. */}
          <li aria-disabled="true" style={{ height: MENU_ROW }} className="flex cursor-default items-center gap-3 rounded-control px-3 text-body text-muted">
            <Eraser aria-hidden="true" size={16} className="shrink-0" />
            <span className="flex-1">Cache &amp; Sampah</span>
            <span className="text-meta">Segera</span>
          </li>
        </ul>
      </div>

      <ul className="mt-2 shrink-0 border-t border-line pt-2">
        <ItemMenu
          icon={History}
          label="Riwayat"
          aktif={screen === "riwayat"}
          onClick={() => setScreen("riwayat")}
          lencana={
            riwayatMati ? (
              <span title="Riwayat tidak tersedia">
                <TriangleAlert aria-hidden="true" size={16} className="text-text" />
                <span className="sr-only">Riwayat tidak tersedia</span>
              </span>
            ) : historyCount !== null ? (
              <Num className="text-meta text-sec">{historyCount}</Num>
            ) : null
          }
        />
      </ul>

      <ConfirmDialog
        open={kosongkan !== null && rb?.jenis === "ada"}
        onClose={() => setKosongkan(null)}
        onConfirm={() => (kosongkan ? jalankanKosongkan(kosongkan) : undefined)}
        title={kosongkan ? `Kosongkan Recycle Bin drive ${driveLetter(kosongkan)}?` : ""}
        permanent={
          rb?.jenis === "ada" && kosongkan
            ? { scope: `Recycle Bin drive ${driveLetter(kosongkan)}`, size: rb.bytes, count: rb.items, extra: "Item yang dihapus di luar Lega ikut terhapus." }
            : undefined
        }
        confirmLabel="Kosongkan Recycle Bin"
      />
    </div>
  );
}
