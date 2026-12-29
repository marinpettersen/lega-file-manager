import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "../App";
import { mintaHapus, useAksi } from "../lib/actions";
import { usePindai } from "../lib/scan";
import { useApp, type Screen } from "../lib/store";
import { auditKontras } from "../test/contrast";
import { adaDialog, entri, GB, jeda, klik, lapor, pasang, perubahan, tb, tekan, toastAkhir, tombolHapus } from "../test/hapus";
import { tunda } from "../test/dup";
import type { OpReport } from "../lib/types";

beforeEach(() => {
  pasang();
  fireEvent.keyUp(window, { key: "Enter" });
});
afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

/** Hentikan jam: "tepat sesudah dialog muncul" tidak boleh bergantung pada beban mesin. */
const hentikanJam = () => {
  const kini = Date.now();
  return vi.spyOn(Date, "now").mockReturnValue(kini);
};

async function tampil(layar: Screen = "peta") {
  useApp.setState({ screen: layar });
  const r = render(<App />);
  await jeda(40);
  return r;
}
const baris = (nama: string) => within(screen.getByRole("grid")).getAllByRole("row").find((r) => r.textContent?.includes(nama))!;
/** Peta Disk dengan satu item dipilih pengguna. */
async function pilihDiPeta(nama = "rekaman.mp4") {
  await tampil();
  await klik(baris(nama));
}
const konfirm = () => screen.getByRole("alertdialog");
const tombolKonfirmasi = () => within(konfirm()).getByRole("button", { name: "Hapus ke Recycle Bin" });
/** Lewati jeda pelindung sesudah dialog muncul. */
const tunggu = () => jeda(420);
const bukaDialogHapus = async () => {
  await tekan("Delete", {}, document.body);
  await jeda();
};
const konfirmasi = async () => {
  await tunggu();
  await klik(tombolKonfirmasi(), { detail: 1 });
  await jeda(40);
};

describe("dialog konfirmasi hapus", () => {
  it("r28_r29_ru6_del_membuka_dialog_dengan_jumlah_ukuran_path_dan_fokus_di_batal", async () => {
    await pilihDiPeta("Proyek Aurora");
    expect(tombolHapus()).toHaveTextContent("Del");
    await bukaDialogHapus();
    const d = konfirm();
    expect(d).toHaveTextContent("Hapus 1 item ke Recycle Bin?");
    expect(d).toHaveTextContent("12.000 file");
    expect(d).toHaveTextContent("6 GB");
    expect(d).toHaveTextContent("Proyek Aurora");
    expect(d).toHaveTextContent("Bisa diurungkan");
    expect(document.activeElement).toBe(within(d).getByRole("button", { name: /Batal/ }));
    expect(perubahan()).toEqual([]);
    expect(auditKontras()).toEqual([]);
  });

  it("r29_tombol_bilah_juga_hanya_membuka_dialog", async () => {
    await pilihDiPeta();
    await klik(tombolHapus(), { detail: 1 });
    expect(konfirm()).toBeInTheDocument();
    expect(perubahan()).toEqual([]);
  });

  it("r28_enter_ditahan_berulang_klik_ganda_dan_klik_terlalu_cepat_tidak_mengonfirmasi", async () => {
    await pilihDiPeta();
    fireEvent.keyDown(window, { key: "Enter" }); // ditahan sejak sebelum dialog
    const jam = hentikanJam();
    await bukaDialogHapus();
    await klik(tombolKonfirmasi(), { detail: 1 });
    jam.mockRestore();
    await tunggu();
    await klik(tombolKonfirmasi(), { detail: 2 });
    tombolKonfirmasi().focus();
    await tekan("Enter", { repeat: true });
    await tekan("Enter");
    expect(perubahan()).toEqual([]);
    expect(konfirm()).toBeInTheDocument();
  });

  it("r28_ac16_r30_konfirmasi_mengirim_persis_yang_tampil_sekali_lalu_toast_urungkan", async () => {
    const jalan = tunda<OpReport>();
    tb.timpa.delete_items = () => jalan.janji;
    await pilihDiPeta();
    await bukaDialogHapus();
    await tunggu();
    const t = tombolKonfirmasi();
    await klik(t, { detail: 1 });
    fireEvent.click(t, { detail: 1 });
    expect(tb.dipanggil("delete_items")).toEqual([{ paths: ["C:\\rekaman.mp4"] }]);
    expect(screen.getByRole("dialog")).toHaveTextContent("Jangan tutup Lega");
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    const dimuat = tb.dipanggil("list_scans").length;
    await act(async () => jalan.selesai(lapor(["C:\\rekaman.mp4"], { bytes: 3 * GB })));
    await jeda(60);
    expect(tb.dipanggil("list_scans").length).toBeGreaterThan(dimuat);
    expect(adaDialog()).toBeNull();
    expect(toastAkhir().message).toBe("3 GB dipindahkan ke Recycle Bin");
    expect(toastAkhir().message).not.toContain("dibebaskan");
    expect(toastAkhir().action?.label).toBe("Urungkan");
    await act(async () => toastAkhir().action!.onClick());
    await jeda(40);
    expect(tb.dipanggil("undo")).toEqual([{ op_id: 7 }]);
  });

  it("r12_item_terlindungi_tombol_mati_dengan_alasan_dan_del_diam", async () => {
    await pilihDiPeta("Sistem Contoh");
    expect(tombolHapus()).toBeDisabled();
    expect(tombolHapus()).toHaveAttribute("title", expect.stringContaining("dilindungi"));
    await bukaDialogHapus();
    expect(adaDialog()).toBeNull();
  });

  it("r28_tanpa_pilihan_tidak_ada_yang_bisa_dihapus_di_file_besar", async () => {
    await tampil("besar");
    expect(tombolHapus()).toBeDisabled();
    await bukaDialogHapus();
    expect(adaDialog()).toBeNull();
    await klik(baris("cakram.iso"));
    await bukaDialogHapus();
    expect(konfirm()).toHaveTextContent("cakram.iso");
    await konfirmasi();
    expect(tb.dipanggil("delete_items")).toEqual([{ paths: ["C:\\Contoh\\cakram.iso"] }]);
  });

  it("ru6_del_diabaikan_di_kolom_isian_dan_saat_tombol_ditahan", async () => {
    await pilihDiPeta();
    await tekan("Delete", { repeat: true }, document.body);
    const isian = document.body.appendChild(document.createElement("input"));
    await tekan("Delete", {}, isian);
    expect(adaDialog()).toBeNull();
    isian.remove();
  });

  it("r28_hasil_pindaian_berubah_selagi_dialog_terbuka_tidak_bisa_dikonfirmasi", async () => {
    await pilihDiPeta();
    await bukaDialogHapus();
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await jeda(40);
    expect(konfirm()).toHaveTextContent("Daftarnya berubah");
    expect(tombolKonfirmasi()).toBeDisabled();
    await konfirmasi();
    konfirm().focus();
    await tekan("Enter");
    expect(perubahan()).toEqual([]);
  });

  it("r28_yang_berubah_tanpa_terlihat_pun_tidak_dikirim_saat_dikonfirmasi", async () => {
    let sama = true;
    await tampil();
    await act(async () =>
      mintaHapus({
        perintah: { jenis: "item", paths: ["C:\\rekaman.mp4"] }, jumlah: 1, satuan: "item", berkas: 1, bytes: GB, tidakLengkap: false,
        paths: ["C:\\rekaman.mp4"], peringatan: [], masihSama: () => sama,
      }),
    );
    sama = false; // tidak ada store yang berubah, jadi dialog tidak tahu sampai saat mengirim
    await konfirmasi();
    expect(perubahan()).toEqual([]);
  });

  it("r28_lebih_dari_lima_path_disebut_dan_n_lainnya_dari_jumlah_sebenarnya", async () => {
    await tampil();
    await act(async () =>
      mintaHapus({
        perintah: { jenis: "duplikat", pilihan: [{ group: "g", keep: "C:\\k" }] }, jumlah: 700, satuan: "file", berkas: 700, bytes: 700, tidakLengkap: false,
        paths: Array.from({ length: 500 }, (_, i) => `C:\\Contoh\\salinan-${i}.bin`), peringatan: [], masihSama: () => true,
      }),
    );
    expect(konfirm()).toHaveTextContent("Hapus 700 file");
    expect(konfirm()).toHaveTextContent("dan 695 lainnya");
    expect(within(konfirm()).getAllByRole("listitem")).toHaveLength(5);
  });
});

describe("penolakan dan hasil", () => {
  const tolak = (paths: string[], o: Partial<OpReport> = {}) => lapor([], { op_id: 0, bytes: 0, skipped: paths.map((path) => ({ path, kode: "terlalu_besar", pesan: "Terlalu besar untuk Recycle Bin" })), ...o });

  it("r28a_r32_ac17a_ditolak_recycle_bin_menawarkan_karantina_sebagai_keputusan_tersendiri", async () => {
    tb.timpa.delete_items = (a) => tolak(a.paths as string[]);
    await pilihDiPeta();
    await bukaDialogHapus();
    await konfirmasi();
    const d = screen.getByRole("dialog");
    expect(d).toHaveTextContent("Tidak bisa ke Recycle Bin");
    // Jam berhenti di saat hasil muncul (dialog dipasang ulang dengan jam ini).
    cleanup();
    const jam = hentikanJam();
    render(<App />);
    await jeda(40);
    const d2 = screen.getByRole("dialog");
    expect(d2).toHaveTextContent("Tidak ada yang dihapus");
    expect(d2).toHaveTextContent("lebih besar");
    expect(d2).toHaveTextContent("klik kanan Recycle Bin");
    expect(d2).toHaveTextContent("ruang baru bertambah setelah karantina dikosongkan");
    expect(toastAkhir()).toBeUndefined();
    expect(document.activeElement).toBe(within(d2).getByRole("button", { name: /Tutup/ }));
    const karantina = within(d2).getByRole("button", { name: "Pindahkan 1 item ke karantina" });
    await klik(karantina, { detail: 1 }); // sisa klik ganda dari tombol merah
    await klik(karantina, { detail: 2 });
    expect(tb.dipanggil("quarantine_items")).toEqual([]);
    jam.mockRestore();
    await tunggu();
    await klik(karantina, { detail: 1 });
    await jeda(40);
    expect(tb.dipanggil("quarantine_items")).toEqual([{ paths: ["C:\\rekaman.mp4"] }]);
    expect(toastAkhir().message).toBe("1 item dipindahkan ke karantina");
    expect(toastAkhir().detail).toContain("Ruang belum bertambah");
    expect(toastAkhir().action?.label).toBe("Urungkan");
  });

  it("r32_ac17_drive_tanpa_recycle_bin_dijelaskan", async () => {
    tb.timpa.delete_items = () => tolak(["E:\\Contoh\\a.bin"]);
    await pilihDiPeta();
    await bukaDialogHapus();
    await konfirmasi();
    expect(screen.getByRole("dialog")).toHaveTextContent("Drive E: tidak punya Recycle Bin");
    expect(screen.getByRole("dialog").textContent).not.toContain("klik kanan");
  });

  it("r28_r30_hasil_campuran_dalam_satu_ringkasan", async () => {
    tb.timpa.delete_items = () =>
      lapor(["C:\\a"], {
        skipped: [{ path: "C:\\b", kode: "terlalu_besar", pesan: "Terlalu besar" }, { path: "C:\\c", kode: "dipakai", pesan: "Sedang dipakai aplikasi lain." }],
        journal_error: "Riwayat tidak bisa diperbarui", perlu_pindai_ulang: ["C:\\"],
      });
    await pilihDiPeta();
    await bukaDialogHapus();
    await konfirmasi();
    const d = screen.getByRole("dialog");
    expect(d).toHaveTextContent("Sebagian item tidak dihapus");
    // Toast ditunda sampai ringkasan ditutup, supaya tidak menutupi tombolnya.
    expect(toastAkhir()).toBeUndefined();
    expect(d).toHaveTextContent("1 item dipindahkan ke Recycle Bin");
    expect(d).toHaveTextContent("1 item tidak dihapus");
    expect(d).toHaveTextContent("1 item dilewati");
    expect(d).toHaveTextContent("Sedang dipakai aplikasi lain.");
    expect(d).toHaveTextContent("Riwayat tidak bisa diperbarui");
    expect(within(d).getByRole("button", { name: "Pindai ulang C:" })).toBeInTheDocument();
    expect(within(d).getByRole("button", { name: "Urungkan" })).toBeInTheDocument();
    expect(within(d).getByRole("button", { name: "Pindahkan 1 item ke karantina" })).toBeInTheDocument();
    await klik(within(d).getByRole("button", { name: /Tutup/ }));
    expect(toastAkhir().message).toBe("1 GB dipindahkan ke Recycle Bin");
    expect(toastAkhir().action?.label).toBe("Urungkan");
  });

  it("r28_penolakan_seluruh_permintaan_menulis_tidak_ada_yang_dihapus_dan_galat_lain_tidak_menjanjikan_itu", async () => {
    tb.timpa.delete_items = () => {
      throw { kode: "terlindungi", pesan: "Area terlindungi tidak bisa dihapus." };
    };
    await pilihDiPeta();
    await bukaDialogHapus();
    await konfirmasi();
    expect(screen.getByRole("dialog")).toHaveTextContent("Tidak ada yang dihapus");
    await klik(within(screen.getByRole("dialog")).getByRole("button", { name: "Tutup" }));
    tb.timpa.delete_items = () => {
      throw { kode: "gagal", pesan: "Perintah berhenti." };
    };
    await bukaDialogHapus();
    await konfirmasi();
    expect(screen.getByRole("dialog")).toHaveTextContent("Sebagian mungkin sudah dipindahkan. Periksa Riwayat");
    expect(screen.getByRole("dialog").textContent).not.toContain("Tidak ada yang dihapus");
  });
});

describe("Riwayat", () => {
  const baru = () => screen.getByRole("list", { name: "Operasi terbaru" });
  const t = (nama: string | RegExp) => within(baru()).getAllByRole("button", { name: nama });

  it("r33_ac18_menampilkan_status_dan_menjelaskan_yang_tidak_selesai", async () => {
    tb.riwayat = [entri(3, { status: "tidak_selesai" }), entri(2, { status: "tidak_bisa_diurungkan", alasan: "Recycle Bin sudah dikosongkan", bisa_diurungkan: false, size: 0 })];
    await tampil("riwayat");
    expect(baru()).toHaveTextContent("Tidak selesai");
    expect(baru()).toHaveTextContent("terputus di tengah jalan");
    expect(baru()).toHaveTextContent("Recycle Bin sudah dikosongkan");
    // 0 byte yang sungguh tercatat tetap "0 B"; "Tidak tersedia" hanya untuk yang tidak diketahui (R-U5).
    expect(baru()).toHaveTextContent("1 item · 0 B");
    expect(t(/^Urungkan/)).toHaveLength(1);
    expect(within(baru()).queryByRole("button", { name: /^Kosongkan/ })).toBeNull();
    await klik(t(/^Detail/)[0]);
    await jeda(40);
    expect(screen.getByRole("dialog")).toHaveTextContent("Sedang dipakai");
    expect(tb.dipanggil("history_items")).toEqual([{ op_id: 3, offset: 0, limit: 100 }]);
    expect(auditKontras()).toEqual([]);
  });

  it("r33_riwayat_yang_tidak_terbaca_tidak_tampil_sebagai_daftar_kosong", async () => {
    tb.timpa.history = () => {
      throw { kode: "riwayat_tidak_terbaca", pesan: "Riwayat tidak terbaca (kode 5)" };
    };
    await tampil("riwayat");
    expect(screen.getByText("Riwayat tidak bisa dibaca")).toBeInTheDocument();
    expect(screen.queryByText("Belum ada riwayat")).toBeNull();
    delete tb.timpa.history;
    await klik(screen.getByRole("button", { name: "Coba lagi" }));
    await jeda(40);
    expect(screen.getByText("Belum ada riwayat")).toBeInTheDocument();
  });

  it("r34_ac19_urungkan_dari_riwayat_minta_konfirmasi_lalu_memakai_op_id_itu_dan_menulis_nama_lain", async () => {
    tb.riwayat = [entri(9), entri(4, { jenis: "pindah", tujuan: "D:\\Arsip" })];
    tb.timpa.undo = () => lapor(["C:\\Contoh\\berkas-4.txt"], { renamed: [{ asal: "C:\\Contoh\\berkas-4.txt", pulih: "C:\\Contoh\\berkas-4 (2).txt" }] });
    await tampil("riwayat");
    await klik(t(/^Urungkan/)[1]);
    expect(konfirm()).toHaveTextContent("Urungkan pemindahan?");
    expect(perubahan()).toEqual([]);
    await klik(within(konfirm()).getByRole("button", { name: "Urungkan" }));
    await jeda(40);
    expect(tb.dipanggil("undo")).toEqual([{ op_id: 4 }]);
    expect(screen.getByRole("dialog")).toHaveTextContent("nama lain");
    expect(screen.getByRole("dialog")).toHaveTextContent("berkas-4 (2).txt");
  });

  it("r31_ac17_ac17b_kosongkan_karantina_konfirmasi_permanen_dan_ruang_tidak_diketahui_bukan_nol", async () => {
    tb.riwayat = [entri(5, { jenis: "karantina", bisa_dikosongkan: true, item_total: 2, item_ok: 2, size: 2 * GB })];
    await tampil("riwayat");
    await klik(t(/^Kosongkan/)[0]);
    const d = konfirm();
    expect(d).toHaveTextContent("permanen");
    expect(d).toHaveTextContent("2 GB");
    expect(d).toHaveTextContent("2 item");
    expect(document.activeElement).toBeDefined();
    await tunggu();
    expect(document.activeElement).toBe(within(d).getByRole("button", { name: /Batal/ }));
    await klik(within(d).getByRole("button", { name: "Kosongkan karantina" }), { detail: 1 });
    await jeda(40);
    expect(tb.dipanggil("empty_quarantine")).toEqual([{ op_id: 5, sidik: "5-2" }]);
    expect(toastAkhir().message).toContain("Karantina dikosongkan");
    expect(toastAkhir().message).toContain("Tidak tersedia");
    expect(toastAkhir().figure).toBeUndefined();
    expect(toastAkhir().action).toBeUndefined();
  });

  it("r31a_ac17b_kosongkan_recycle_bin_dari_kepala_riwayat", async () => {
    await tampil("riwayat");
    const kepala = screen.getByRole("list", { name: "Recycle Bin per drive" });
    expect(kepala).toHaveTextContent("2,3 GB");
    expect(kepala).toHaveTextContent("Tanpa Recycle Bin");
    await klik(within(kepala).getByRole("button", { name: "Kosongkan Recycle Bin drive C:" }));
    expect(konfirm()).toHaveTextContent("dihapus di luar Lega");
    await tunggu();
    await klik(within(konfirm()).getByRole("button", { name: "Kosongkan Recycle Bin" }), { detail: 1 });
    await jeda(40);
    expect(tb.dipanggil("empty_recycle_bin")).toEqual([{ drive: "C:\\", volume: "vol-C", bytes: 2469606195, items: 41 }]);
    expect(toastAkhir().figure).toBe("2,3 GB");
    expect(toastAkhir().message).toBe("dibebaskan");
  });

  it("ru7_ribuan_entri_hanya_memuat_halaman_yang_tampil", async () => {
    tb.riwayat = Array.from({ length: 5000 }, (_, i) => entri(5000 - i));
    await tampil("riwayat");
    expect(within(baru()).getAllByRole("listitem").length).toBeLessThan(40);
    expect(tb.dipanggil("history").every((a) => Number(a.limit) <= 100)).toBe(true);
  });
});

describe("Ctrl+Z", () => {
  const ctrlZ = async (o: KeyboardEventInit = {}, target: Element = document.body) => {
    await tekan("z", { ctrlKey: true, ...o }, target);
    await jeda(40);
  };

  it("r35_ru6_ctrl_z_menyebut_operasi_lalu_mengurungkan_op_id_itu_walau_ada_yang_lebih_baru", async () => {
    tb.riwayat = [entri(8, { bisa_diurungkan: false, status: "diurungkan" }), entri(6)];
    await tampil();
    await ctrlZ();
    expect(konfirm()).toHaveTextContent("Urungkan penghapusan?");
    expect(konfirm()).toHaveTextContent("berkas-6.txt");
    expect(perubahan()).toEqual([]);
    tb.riwayat = [entri(10), ...tb.riwayat];
    await jeda(300);
    konfirm().focus();
    await tekan("Enter");
    await jeda(40);
    expect(tb.dipanggil("undo")).toEqual([{ op_id: 6 }]);
  });

  it("r35_ctrl_z_diabaikan_di_kolom_isian_saat_ditahan_dan_saat_dialog_terbuka", async () => {
    tb.riwayat = [entri(6)];
    await tampil();
    const isian = document.body.appendChild(document.createElement("input"));
    await ctrlZ({}, isian);
    await ctrlZ({ repeat: true });
    expect(adaDialog()).toBeNull();
    isian.remove();
    await ctrlZ();
    await ctrlZ({}, konfirm());
    expect(screen.getAllByRole("alertdialog")).toHaveLength(1);
  });

  it("r35_tanpa_yang_bisa_diurungkan_diberi_tahu", async () => {
    await tampil();
    await ctrlZ();
    expect(adaDialog()).toBeNull();
    expect(toastAkhir().message).toContain("Tidak ada operasi");
  });

  it("r35_urungkan_ditolak_selagi_ada_operasi_dan_dialog_yang_berjalan_tetap", async () => {
    tb.timpa.delete_items = () => tunda<OpReport>().janji;
    await pilihDiPeta();
    await bukaDialogHapus();
    await konfirmasi();
    const { urungkan } = await import("../lib/actions");
    await act(async () => void urungkan(3));
    expect(tb.dipanggil("undo")).toEqual([]);
    expect(screen.getByRole("dialog")).toHaveTextContent("Menghapus");
    expect(useAksi.getState().sibuk).toBe("hapus");
  });
});

