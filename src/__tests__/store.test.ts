import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { api } from "../lib/api";
import { startAppSync, useApp } from "../lib/store";
import { DRIVE_MATI, DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";

beforeEach(() => {
  useApp.setState({ drives: null, drivesError: null, selectedDrive: null, status: null, statusError: null, toasts: [], historyCount: null });
});
afterEach(() => clearMocks());

describe("store", () => {
  it("status_diperbarui_setelah_galat_riwayat_dan_saat_jendela_mendapat_fokus_dan_berhenti_setelah_dilepas", async () => {
    let tersedia = true;
    const perintah: string[] = [];
    mockIPC(
      (cmd) => {
        perintah.push(cmd);
        if (cmd === "app_status") return { versi: "0.1.0", riwayat_tersedia: tersedia, riwayat_pesan: tersedia ? null : "Folder tidak bisa ditulis." };
        if (cmd === "delete_items") throw { kode: "riwayat_tidak_tersedia", pesan: "Riwayat tidak tersedia." };
        if (cmd === "move_items") throw { kode: "terlindungi", pesan: "Area terlindungi." };
        if (cmd === "list_drives") return [DRIVE_SIAP];
        if (cmd === "history") return { total: 0, items: [] };
        return null;
      },
      { shouldMockEvents: true },
    );
    const lepas = startAppSync();
    await vi.waitFor(() => expect(useApp.getState().status?.riwayat_tersedia).toBe(true));
    const hitung = () => perintah.filter((c) => c === "app_status").length;

    // Riwayat menjadi tidak tersedia di tengah jalan: galat perintah memicu pembacaan ulang status, pemberitahuan muncul.
    tersedia = false;
    await api.deleteItems({ paths: ["C:\\x"] }).catch(() => {});
    await vi.waitFor(() => expect(useApp.getState().status?.riwayat_tersedia).toBe(false));
    expect(useApp.getState().status?.riwayat_pesan).toMatch(/tidak bisa ditulis/);

    // Galat lain tidak memicu pembacaan ulang.
    const sebelum = hitung();
    await api.moveItems({ paths: ["C:\\x"], dest: { jenis: "ada", path: "D:\\" } }).catch(() => {});
    await new Promise((r) => setTimeout(r, 30));
    expect(hitung()).toBe(sebelum);

    // Riwayat pulih lalu jendela mendapat fokus: pemberitahuan hilang.
    tersedia = true;
    window.dispatchEvent(new Event("focus"));
    await vi.waitFor(() => expect(useApp.getState().status?.riwayat_tersedia).toBe(true));

    lepas();
    const setelahLepas = hitung();
    window.dispatchEvent(new Event("focus"));
    await new Promise((r) => setTimeout(r, 30));
    expect(hitung()).toBe(setelahLepas);
    // Hook galat juga dicabut.
    tersedia = false;
    await api.deleteItems({ paths: ["C:\\x"] }).catch(() => {});
    await new Promise((r) => setTimeout(r, 30));
    expect(hitung()).toBe(setelahLepas);
  });

  it("galat_baca_drive_tidak_menghapus_daftar_lama_dan_hilang_saat_berhasil", async () => {
    let gagal = true;
    mockIPC((cmd) => {
      if (cmd === "refresh_drives") {
        if (gagal) throw { kode: "os", pesan: "Windows menolak." };
        return [DRIVE_SIAP, DRIVE_TANPA_RECYCLE];
      }
      return null;
    });
    useApp.getState().applyDrives([DRIVE_SIAP]);
    await useApp.getState().refreshDrives();
    expect(useApp.getState().drives).toHaveLength(1);
    expect(useApp.getState().drivesError).toEqual({ kode: "os", pesan: "Windows menolak." });
    gagal = false;
    await useApp.getState().refreshDrives();
    expect(useApp.getState().drives).toHaveLength(2);
    expect(useApp.getState().drivesError).toBeNull();
  });

  it("pilihan_drive_otomatis_sekali_ke_drive_siap_pertama_lalu_tidak_pernah_pindah_sendiri", () => {
    const s = useApp.getState();
    s.applyDrives([DRIVE_MATI]); // tidak ada drive siap: belum memilih
    expect(useApp.getState().selectedDrive).toBeNull();
    useApp.getState().applyDrives([DRIVE_MATI, DRIVE_TANPA_RECYCLE, DRIVE_SIAP]);
    expect(useApp.getState().selectedDrive).toBe("E:\\");
    useApp.getState().applyDrives([DRIVE_MATI, { ...DRIVE_TANPA_RECYCLE, status: "tidak_tersedia" }, DRIVE_SIAP]);
    expect(useApp.getState().selectedDrive).toBe("E:\\");
    useApp.getState().applyDrives([DRIVE_SIAP]);
    expect(useApp.getState().selectedDrive).toBe("E:\\");
  });
});
