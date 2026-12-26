import { useEffect, type ReactNode } from "react";
import { AppToolbar } from "./components/AppToolbar";
import { DialogOperasi } from "./components/DialogOperasi";
import { Shell } from "./components/Shell";
import { Sidebar } from "./components/Sidebar";
import { StatusNotice } from "./components/StatusNotice";
import { ToastHost } from "./components/Toast";
import { startDupSync } from "./lib/dupes";
import { startRapikanSync } from "./lib/rapikan";
import { startScanSync, usePindai } from "./lib/scan";
import { startAppSync, useApp, type Screen } from "./lib/store";
import { Duplikat } from "./screens/Duplikat";
import { FileBesar } from "./screens/FileBesar";
import { PetaDisk } from "./screens/PetaDisk";
import { Rapikan } from "./screens/Rapikan";
import { Riwayat } from "./screens/Riwayat";
import { EscBatalPindai, Scanning, StripPindai } from "./screens/Scanning";

function Layar({ screen }: { screen: Screen }): ReactNode {
  const memindai = usePindai((s) => s.berjalan !== null);
  if (screen === "peta") return memindai ? <Scanning /> : <PetaDisk />;
  if (screen === "besar") return <FileBesar />;
  if (screen === "duplikat") return <Duplikat />;
  if (screen === "rapikan") return <Rapikan />;
  return <Riwayat />;
}

export default function App({ galeri }: { galeri?: ReactNode }) {
  const screen = useApp((s) => s.screen);
  // Pindaian dipasang lebih dulu supaya pilihan drive pertama ikut terbaca.
  useEffect(() => startScanSync(), []);
  useEffect(() => startDupSync(), []);
  useEffect(() => startRapikanSync(), []);
  useEffect(() => startAppSync(), []);
  return (
    <>
      <Shell toolbar={<AppToolbar />} sidebar={<Sidebar />} notice={<><StatusNotice /><StripPindai /></>}>
        {galeri ?? <Layar screen={screen} />}
      </Shell>
      <DialogOperasi />
      <ToastHost />
      <EscBatalPindai />
    </>
  );
}
