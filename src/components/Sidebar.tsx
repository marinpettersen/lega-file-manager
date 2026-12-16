import { useState, type ReactNode } from "react";
import { Copy, Eraser, File, FolderInput, HardDrive, History, LayoutGrid, TriangleAlert, Unplug, Usb, type LucideIcon } from "lucide-react";
import { api, toAppError } from "../lib/api";
import { driveFree, driveLetter, driveTitle, isLowSpace, recycleText, recycleView, usedFraction } from "../lib/drive";
import { bytesOrNA, NA } from "../lib/format";
import { cx } from "../lib/cx";
import { MENU_ROW } from "../lib/layout";
import { useApp, type Screen } from "../lib/store";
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

function Judul({ children }: { children: ReactNode }) {
  return <h2 className="px-3 pb-2 text-meta text-muted">{children}</h2>;
}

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
  return (
    <div role="group" aria-label={judul} className={cx("rounded-control", dipilih && "bg-raised")}>
      <button
        type="button"
        disabled={!siap}
        aria-pressed={siap ? dipilih : undefined}
        onClick={onPilih}
        className={cx("block w-full rounded-control px-3 pt-3 pb-1 text-left", siap ? "hover:bg-raised" : "cursor-default")}
      >
        <span className="flex items-center gap-3">
          <Ikon aria-hidden="true" size={16} className="shrink-0 text-sec" />
          <span className={cx("min-w-0 truncate text-body", siap ? (dipilih ? "font-medium text-text" : "text-text") : "text-sec")}>{judul}</span>
        </span>
        {siap ? (
          <>
            <Meter label={`Ruang terpakai ${judul}`} value={used} tone={isLowSpace(drive) ? "warn" : "ink"} className="mt-2" />
            <span className="mt-2 block text-meta text-muted">
              <Num>{bebas.free}</Num> kosong dari <Num>{bebas.total}</Num>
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
        <div className="flex min-h-7 flex-wrap items-center justify-between gap-x-2 px-3 pb-2">
          <span className="min-w-0 text-meta text-muted" title={recycle.jenis === "mati" ? "Windows diatur menghapus langsung, jadi Lega tidak menghapus ke drive ini." : undefined}>
            {recycleText(drive)}
          </span>
          {recycle.jenis === "ada" && !recycle.kosong ? (
            <Button kind="ghost" size="sm" onClick={onKosongkan} aria-label={`Kosongkan Recycle Bin drive ${driveLetter(drive)}`} className="-mr-2 shrink-0">
              Kosongkan
            </Button>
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

/** Sisi kiri: semua drive dengan keadaannya (R-1, R-31a) dan menu. Data dari `useApp`. */
export function Sidebar() {
  const drives = useApp((s) => s.drives);
  const drivesError = useApp((s) => s.drivesError);
  const screen = useApp((s) => s.screen);
  const setScreen = useApp((s) => s.setScreen);
  const selected = useApp((s) => s.selectedDrive);
  const selectDrive = useApp((s) => s.selectDrive);
  const historyCount = useApp((s) => s.historyCount);
  const riwayatMati = useApp((s) => s.status?.riwayat_tersedia === false);
  const [kosongkan, setKosongkan] = useState<DriveDto | null>(null);

  async function jalankanKosongkan(d: DriveDto) {
    try {
      const r = await api.emptyRecycleBin({ drive: d.root });
      const s = useApp.getState();
      if (r.freed == null) {
        s.pushToast({ message: `Recycle Bin drive ${driveLetter(d)} dikosongkan. Ruang yang dibebaskan ${NA.toLowerCase()}.`, detail: r.peringatan ?? undefined });
      } else {
        s.pushToast({ figure: bytesOrNA(r.freed), message: "dibebaskan", detail: r.peringatan ?? `Recycle Bin drive ${driveLetter(d)} dikosongkan`, duration: 10000 });
      }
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
      <div className="min-h-0 flex-1 overflow-y-auto">
      <Judul>Drive</Judul>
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
            <KartuDrive key={d.root} drive={d} dipilih={d.root === selected} onPilih={() => selectDrive(d.root)} onKosongkan={() => setKosongkan(d)} />
          ))
        )}
      </div>

      <div className="mt-6">
        <Judul>Analisis</Judul>
        <ul className="flex flex-col gap-1">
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
      </div>

      <ul className="shrink-0 border-t border-line pt-3">
        <ItemMenu
          icon={History}
          label="Riwayat"
          aktif={screen === "riwayat"}
          onClick={() => setScreen("riwayat")}
          lencana={
            riwayatMati ? (
              <span title="Riwayat tidak tersedia">
                <TriangleAlert aria-hidden="true" size={16} className="text-warn" />
                <span className="sr-only">Riwayat tidak tersedia</span>
              </span>
            ) : historyCount !== null ? (
              <Num className="text-meta text-muted">{historyCount}</Num>
            ) : null
          }
        />
      </ul>

      <ConfirmDialog
        open={kosongkan !== null && rb?.jenis === "ada"}
        onClose={() => setKosongkan(null)}
        onConfirm={() => (kosongkan ? jalankanKosongkan(kosongkan) : undefined)}
        title={kosongkan ? `Kosongkan Recycle Bin drive ${driveLetter(kosongkan)}?` : ""}
        summary={
          rb?.jenis === "ada" && kosongkan
            ? `Langkah ini permanen dan tidak bisa diurungkan. ${rb.ukuran} dalam ${rb.item} akan dihapus dari Recycle Bin drive ${driveLetter(kosongkan)}, termasuk item yang dihapus di luar Lega.`
            : undefined
        }
        note="Entri Riwayat terkait menjadi tidak bisa diurungkan."
        confirmLabel="Kosongkan Recycle Bin"
      />
    </div>
  );
}
