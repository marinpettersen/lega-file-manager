import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render } from "@testing-library/react";
import { Sidebar } from "../components/Sidebar";
import { Button } from "../components/Button";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { ToastHost } from "../components/Toast";
import { Notice } from "../components/Notice";
import { StatusNotice } from "../components/StatusNotice";
import { AppToolbar } from "../components/AppToolbar";
import { Checkbox } from "../components/Checkbox";
import { Radio } from "../components/Radio";
import { Switch } from "../components/Switch";
import { Key } from "../components/Key";
import { Shell, BottomBar } from "../components/Shell";
import { ColumnHeader, GridCell, VirtualList } from "../components/VirtualList";
import { notify, useApp } from "../lib/store";
import { auditKontras, rasio } from "../test/contrast";
import { DRIVE_MATI, DRIVE_MEMERIKSA, DRIVE_RECYCLE_GAGAL, DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";

beforeEach(() => {
  useApp.setState({
    drives: [DRIVE_SIAP, DRIVE_RECYCLE_GAGAL, DRIVE_TANPA_RECYCLE, DRIVE_MEMERIKSA, DRIVE_MATI],
    drivesError: { kode: "os", pesan: "Windows menolak." },
    selectedDrive: "C:\\",
    screen: "duplikat",
    historyCount: 4,
    status: { versi: "0.1.0", riwayat_tersedia: false, riwayat_pesan: "Folder tidak bisa ditulis." },
    statusError: null,
    toasts: [],
  });
});
afterEach(() => vi.useRealTimers());

function ringkas(p: ReturnType<typeof auditKontras>) {
  return p.map((x) => `${x.tema}: "${x.teks}" ${x.token} di ${x.permukaan} = ${x.rasio} (perlu ${x.perlu})`);
}

describe("kontras teks/permukaan yang benar-benar dirender (WCAG AA, dua tema)", () => {
  it("ru1_ac22_sisi_kiri_kartu_terpilih_menu_aktif_dan_semua_keadaan_drive", () => {
    render(<div className="bg-side"><Sidebar /></div>);
    // Kartu terpilih (bg-raised) dan item menu aktif (bg-raised) ada di dalam audit.
    expect(document.querySelector(".bg-raised")).not.toBeNull();
    expect(ringkas(auditKontras())).toEqual([]);
  });

  it("ru1_ac22_toolbar_pemberitahuan_dan_bilah_bawah", () => {
    render(
      <Shell toolbar={<AppToolbar />} sidebar={<Sidebar />} notice={<><StatusNotice /><Notice tone="galat" title="Galat">Pesan galat.</Notice><Notice tone="info" title="Info">Pesan.</Notice></>}>
        <BottomBar left={<>Proyek Aurora dipilih</>} right={<Button kind="dangerOutline" keycap="Del">Pindahkan ke Recycle Bin</Button>} />
        <h1 className="text-title font-semibold text-text">Judul</h1>
        <p className="text-small text-sec">Keterangan</p>
      </Shell>,
    );
    expect(ringkas(auditKontras())).toEqual([]);
  });

  it("ru1_ac22_semua_jenis_tombol_dan_kontrol_formulir", () => {
    render(
      <div className="bg-card">
        <Button kind="primary" keycap="Enter">Pindai</Button>
        <Button kind="secondary" keycap="Esc">Batal</Button>
        <Button kind="dangerOutline" keycap="Del">Pindahkan ke Recycle Bin</Button>
        <Button kind="ghost">Lewati grup</Button>
        <Button size="sm">Urungkan</Button>
        <Checkbox label="Pilih semua" checked onChange={() => {}} />
        <Radio name="x" value="a" label="Terlama" checked onChange={() => {}} />
        <Switch label="Cari mirip" checked onChange={() => {}} />
        <Key>Backspace</Key>
      </div>,
    );
    expect(ringkas(auditKontras())).toEqual([]);
  });

  it("ru1_ac22_dialog_hapus_permanen_dan_toast_semua_jenis", () => {
    render(
      <>
        <ConfirmDialog open onClose={() => {}} onConfirm={() => {}} title="Kosongkan Recycle Bin drive C:?" confirmLabel="Kosongkan Recycle Bin"
          permanent={{ scope: "Recycle Bin drive C:", size: 1024, count: 3 }} paths={["C:\\a", "C:\\b"]} note="Satu salinan tetap disimpan" />
        <ToastHost />
      </>,
    );
    act(() => {
      notify.dibebaskan({ freed: 4_509_715_660, detail: "Recycle Bin drive C: dikosongkan" });
      notify.dipindahkan({ bytes: 1024, items: 1, onUndo: () => {} });
      useApp.getState().pushToast({ tone: "error", message: "Gagal mengosongkan.", duration: 0 });
      useApp.getState().pushToast({ tone: "info", message: "Folder dipilih." });
    });
    expect(ringkas(auditKontras())).toEqual([]);
  });

  it("ru1_ac22_tabel_dan_daftar_virtual_dengan_baris_terpilih", () => {
    render(
      <div className="h-80 bg-card">
        <VirtualList label="Tabel" role="grid" multiselectable count={20} getKey={(i) => i} columns="1fr 80px" header={<><ColumnHeader sort="asc" onSort={() => {}}>Nama</ColumnHeader><ColumnHeader>Ukuran</ColumnHeader></>}
          selected={new Set([1])} renderRow={(i) => (<><GridCell>Berkas {i}</GridCell><GridCell>1 MB</GridCell></>)} />
      </div>,
    );
    expect(ringkas(auditKontras())).toEqual([]);
  });

  it("ru1_ac22_audit_menangkap_pelanggaran_nyata_muted_di_permukaan_naik", () => {
    // Penjaga harus gagal untuk pasangan yang memang gagal AA (muted di raised), supaya lolosnya audit bermakna.
    const { container } = render(<div className="bg-raised"><span className="text-muted">Sisa 27,2 GB</span></div>);
    const p = auditKontras(container);
    expect(p.map((x) => x.tema).sort()).toEqual(["gelap", "terang"]);
    expect(rasio("#6b7487", "#eceff4")).toBeLessThan(4.5);
  });
});
