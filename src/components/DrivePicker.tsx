import { ChevronDown, HardDrive } from "lucide-react";
import { driveTitle } from "../lib/drive";
import { driveLetter } from "../lib/drive";
import { useApp, useSelectedDrive } from "../lib/store";

/** Pilihan drive untuk dipindai di toolbar. Drive yang belum siap tampil nonaktif dengan alasannya. */
export function DrivePicker() {
  const drives = useApp((s) => s.drives);
  const selectDrive = useApp((s) => s.selectDrive);
  const { root, drive } = useSelectedDrive();
  const nilai = root ?? "";
  const hilang = root !== null && drives !== null && drive === null;
  return (
    <label className="relative inline-flex h-9 items-center rounded-control border border-line bg-card text-small text-text">
      <HardDrive aria-hidden="true" size={16} className="pointer-events-none absolute left-3 text-sec" />
      <select
        aria-label="Drive yang dipindai"
        value={nilai}
        disabled={!drives || drives.length === 0}
        onChange={(e) => selectDrive(e.target.value)}
        className="h-full min-w-36 appearance-none rounded-control bg-transparent pr-9 pl-9 text-small text-text"
      >
        {!drives ? <option value="">Memeriksa…</option> : null}
        {root === null && drives ? <option value="">Pilih drive</option> : null}
        {hilang ? (
          <option value={root} disabled>
            {driveLetter({ root })} — tidak ditemukan
          </option>
        ) : null}
        {drives?.map((d) => (
          <option key={d.root} value={d.root} disabled={d.status !== "siap"}>
            {driveTitle(d)}
            {d.status === "memeriksa" ? " — Memeriksa" : d.status === "tidak_tersedia" ? " — Tidak tersedia" : ""}
          </option>
        ))}
      </select>
      <ChevronDown aria-hidden="true" size={16} className="pointer-events-none absolute right-3 text-sec" />
    </label>
  );
}
