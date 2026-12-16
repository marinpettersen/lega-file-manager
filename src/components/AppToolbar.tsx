import { FolderOpen, Play } from "lucide-react";
import { api, toAppError } from "../lib/api";
import { effectiveDrive, useApp } from "../lib/store";
import { Button } from "./Button";
import { DrivePicker } from "./DrivePicker";
import { Toolbar } from "./Toolbar";

/**
 * Toolbar aplikasi: pilihan drive, Pilih folder, Pindai. Hanya meminta pindai lewat `requestScan`; layar Memindai
 * (Tugas 17) yang memulai `start_scan` dan menampilkan progresnya. "Mode Cepat" di Figma adalah v0.3 dan tidak dibuat.
 */
export function AppToolbar() {
  const drives = useApp((s) => s.drives);
  const selected = useApp((s) => s.selectedDrive);
  const drive = effectiveDrive(drives, selected);

  async function pilihFolder() {
    try {
      const path = await api.pickFolder({ judul: "Pilih folder yang akan dipindai" });
      if (path) useApp.getState().requestScan(path);
    } catch (e) {
      useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });
    }
  }

  return (
    <Toolbar>
      <DrivePicker />
      <Button icon={FolderOpen} onClick={() => void pilihFolder()}>Pilih folder</Button>
      <Button kind="primary" icon={Play} disabled={!drive} onClick={() => drive && useApp.getState().requestScan(drive.root)}>Pindai</Button>
    </Toolbar>
  );
}
