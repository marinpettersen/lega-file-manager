import { FolderOpen, Play } from "lucide-react";
import { api, toAppError } from "../lib/api";
import { usePindai } from "../lib/scan";
import { useApp, useSelectedDrive } from "../lib/store";
import { Button } from "./Button";
import { DrivePicker } from "./DrivePicker";
import { Toolbar } from "./Toolbar";

/**
 * Toolbar aplikasi: pilihan drive, Pilih folder, Pindai. Hanya meminta pindai lewat `requestScan`; layar Memindai
 * (Tugas 17) yang memulai `start_scan` dan menampilkan progresnya. "Mode Cepat" di Figma adalah v0.3 dan tidak dibuat.
 */
export function AppToolbar() {
  // Drive yang dipilih sama dengan yang disorot di sisi kiri; tidak pernah berpindah sendiri ke drive lain.
  const { root, drive } = useSelectedDrive();
  const memindai = usePindai((s) => s.berjalan !== null);
  const bisaPindai = !memindai && root !== null && drive?.status === "siap";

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
      <Button icon={FolderOpen} disabled={memindai} onClick={() => void pilihFolder()}>Pilih folder</Button>
      <Button kind="primary" icon={Play} disabled={!bisaPindai} onClick={() => bisaPindai && useApp.getState().requestScan(root)}>Pindai</Button>
    </Toolbar>
  );
}
