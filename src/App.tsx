import { useEffect, type ReactNode } from "react";
import { AppToolbar } from "./components/AppToolbar";
import { Shell } from "./components/Shell";
import { Sidebar } from "./components/Sidebar";
import { StatusNotice } from "./components/StatusNotice";
import { ToastHost } from "./components/Toast";
import { startAppSync, useApp, type Screen } from "./lib/store";

const JUDUL: Record<Screen, string> = {
  peta: "Peta Disk",
  besar: "File Besar",
  duplikat: "Duplikat",
  rapikan: "Rapikan",
  riwayat: "Riwayat",
};

/** Tempat layar Tugas 16 sampai 19; sementara hanya judul. */
function Layar({ screen }: { screen: Screen }): ReactNode {
  return (
    <section aria-labelledby="judul-layar">
      <h1 id="judul-layar" className="text-title font-semibold text-text">{JUDUL[screen]}</h1>
      <p className="mt-1 text-body text-sec">Layar ini belum dibangun.</p>
    </section>
  );
}

export default function App({ galeri }: { galeri?: ReactNode }) {
  const screen = useApp((s) => s.screen);
  useEffect(() => startAppSync(), []);
  return (
    <>
      <Shell toolbar={<AppToolbar />} sidebar={<Sidebar />} notice={<StatusNotice />}>
        {galeri ?? <Layar screen={screen} />}
      </Shell>
      <ToastHost />
    </>
  );
}
