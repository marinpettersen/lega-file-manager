import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { Meter } from "../components/Meter";
import { Num } from "../components/Num";
import { PathText } from "../components/PathText";
import { formatBytes, formatClock, formatCount, formatPct } from "../lib/format";
import { driveRoot } from "../lib/path";
import { usePindai } from "../lib/scan";
import { useShortcut } from "../lib/shortcuts";
import { useApp } from "../lib/store";
import { useDriveHilang } from "./umum";

/** Esc membatalkan pindaian dari layar mana pun (R-5). Dipasang di App selama ada pindaian. */
export function EscBatalPindai() {
  const aktif = usePindai((s) => s.berjalan !== null);
  const batal = usePindai((s) => s.batal);
  useShortcut("Escape", batal, { enabled: aktif, allowTyping: true });
  return null;
}

/** Layar Memindai (R-5). */
export function Scanning() {
  const b = usePindai((s) => s.berjalan);
  const batal = usePindai((s) => s.batal);
  const drives = useApp((s) => s.drives);
  const hilang = useDriveHilang(b?.path ?? null);
  const [kini, setKini] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setKini(Date.now()), 500);
    return () => clearInterval(id);
  }, []);
  if (!b) return null;

  // Progres hanya bisa dihitung untuk satu drive penuh: byte terhitung terhadap ruang terpakai.
  const satuDrive = b.path.toUpperCase() === driveRoot(b.path);
  const drive = satuDrive ? drives?.find((d) => d.root === driveRoot(b.path)) : undefined;
  const terpakai = drive && drive.total != null && drive.free != null ? drive.total - drive.free : null;
  const nilai = terpakai && terpakai > 0 ? Math.min(1, b.bytes / terpakai) : null;

  return (
    <div className="flex h-full items-center justify-center">
      <section aria-labelledby="judul-pindai" className="w-full max-w-[560px] rounded-card border border-line bg-card p-6">
        <h1 id="judul-pindai" className="truncate text-panel font-semibold text-text" title={b.path}>
          Memindai {b.path}
        </h1>
        <Meter label="Progres pemindaian" value={nilai} className="mt-4" />
        <p className="mt-2 text-meta text-sec">
          {nilai === null ? (
            satuDrive ? "Lamanya tidak bisa diperkirakan." : "Lamanya tidak bisa diperkirakan untuk folder."
          ) : (
            <>
              <Num>{formatPct(nilai)}</Num> dari <Num>{formatBytes(terpakai!)}</Num> yang terpakai
            </>
          )}
        </p>
        <dl className="mt-4 grid grid-cols-3 gap-4">
          {[
            ["File ditemukan", formatCount(b.files)],
            ["Ukuran terhitung", formatBytes(b.bytes)],
            ["Waktu berjalan", formatClock(Math.max(b.elapsedMs, kini - b.mulaiMs))],
          ].map(([judul, isi]) => (
            <div key={judul}>
              <dt className="text-meta text-sec">{judul}</dt>
              <dd className="m-0 text-panel text-text"><Num>{isi}</Num></dd>
            </div>
          ))}
        </dl>
        <p className="mt-4 h-5 truncate text-small text-sec">
          {b.current ? <PathText path={b.current} max={64} /> : "Menyiapkan…"}
        </p>
        {hilang ? <p role="status" className="mt-2 text-small text-text">Drive {hilang} tidak terhubung. Hasilnya mungkin tidak lengkap.</p> : null}
        <div className="mt-4 flex justify-end">
          <Button keycap="Esc" onClick={batal}>Batalkan</Button>
        </div>
      </section>
    </div>
  );
}

/** Pengingat di layar lain selama pindaian berjalan. */
export function StripPindai() {
  const b = usePindai((s) => s.berjalan);
  const batal = usePindai((s) => s.batal);
  const screen = useApp((s) => s.screen);
  const setScreen = useApp((s) => s.setScreen);
  if (!b || screen === "peta") return null;
  return (
    <div className="flex items-center gap-3 border-b border-line bg-card px-6 py-2 text-small text-sec">
      <p className="min-w-0 flex-1 truncate">
        Memindai {b.path} · <Num>{formatCount(b.files)}</Num> file
      </p>
      <Button size="sm" onClick={() => setScreen("peta")}>Lihat progres</Button>
      <Button size="sm" onClick={batal}>Batalkan</Button>
    </div>
  );
}
