import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "../App";
import { pilihanHapus, useDup } from "../lib/dupes";
import { usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import { auditKontras } from "../test/contrast";
import { grup, jeda, kirim, kirimGrup, MB, pasang, pindaian, progres, selesai, tb, tunda } from "../test/dup";
import type { DupGroup } from "../lib/types";

beforeEach(pasang);
afterEach(() => {
  cleanup();
  clearMocks();
});

const tombol = (nama: string | RegExp) => screen.getByRole("button", { name: nama });
const klik = async (el: Element) => {
  await act(async () => {
    fireEvent.click(el);
  });
};
const bilah = () => screen.getByRole("contentinfo");
const daftar = () => screen.getByRole("grid", { name: "Grup duplikat" });
const barisGrup = () => within(daftar()).getAllByRole("row").slice(1);
const urutanNama = () => barisGrup().map((r) => r.querySelector("[data-nama]")?.textContent);
const barisNama = (nama: string) => barisGrup().find((r) => r.querySelector("[data-nama]")?.textContent === nama)!;
const bukaGrup = (nama: string) => klik(barisNama(nama));
const centang = (nama: string) => screen.getByRole("checkbox", { name: `Tandai grup ${nama}` });
const radio = (path: string) => screen.getByRole("radio", { name: (n) => n.includes(path) });
const panel = () => screen.getByRole("region", { name: /^Grup / });

async function tampil() {
  const r = render(<App />);
  await jeda(0);
  return r;
}
/** Mulai pencarian dan kirim grup; hasil akhirnya juga dipasang di "server". */
async function mulaiDengan(...g: DupGroup[]) {
  await klik(tombol("Cari duplikat"));
  await jeda(0);
  const id = tb.nomor;
  tb.server = g;
  tb.berjalan = true;
  await kirimGrup(id, ...g);
  return id;
}
async function selesaiDengan(...g: DupGroup[]) {
  const id = await mulaiDengan(...g);
  tb.berjalan = false;
  await selesai(id);
  return id;
}

const A = grup("alfa", 3, 100 * MB);
const B = grup("beta", 2, 50 * MB);
const C = grup("gama", 4, 5 * MB);

describe("keadaan pencarian", () => {
  it("r13_belum_dipindai_meminta_pindai_dan_tidak_bisa_mencari", async () => {
    tb.scans = [];
    usePindai.setState({ scans: [] });
    await tampil();
    expect(screen.getByText("Belum ada hasil pindaian")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cari duplikat" })).toBeNull();
    await klik(tombol("Pindai C:"));
    expect(useApp.getState().scanRequest?.path).toBe("C:\\");
  });

  it("r15_pencarian_dimulai_oleh_pengguna_dengan_ambang_bawaan", async () => {
    await tampil();
    expect(tb.dipanggil("start_dupes")).toEqual([]);
    await klik(tombol("Cari duplikat"));
    await jeda(0);
    expect(tb.dipanggil("start_dupes")).toEqual([{}]);
    expect(screen.getByRole("button", { name: "Batalkan" })).toBeInTheDocument();
    expect(screen.queryByRole("spinbutton")).toBeNull();
  });

  it("r15_ac10_progres_grup_mengalir_dan_jeda_lanjut", async () => {
    await tampil();
    const id = await mulaiDengan(A, B);
    await progres(id);
    expect(screen.getByText("1.604 / 3.880")).toBeInTheDocument();
    expect(screen.getByText("41%")).toBeInTheDocument();
    expect(screen.getByRole("progressbar", { name: /duplikat/i })).toHaveAttribute("aria-valuenow", "41");
    expect(screen.getByTestId("ringkasan-grup").textContent).toContain("2 grup");
    expect(screen.getByTestId("ringkasan-grup").textContent).toContain("250 MB");
    await klik(tombol("Jeda"));
    expect(tb.dipanggil("pause_dupes")).toEqual([{ paused: true }]);
    // Progres yang masih di jalan tidak boleh membatalkan jeda yang sudah dipilih.
    await progres(id, { files_done: 1605 });
    expect(screen.getByText("Dijeda")).toBeInTheDocument();
    await klik(tombol("Lanjutkan"));
    expect(tb.dipanggil("pause_dupes")).toEqual([{ paused: true }, { paused: false }]);
    expect(screen.queryByText("Dijeda")).toBeNull();
  });

  it("r15_ac10_batal_membuang_grup_dan_event_lama_diabaikan", async () => {
    await tampil();
    const id = await mulaiDengan(A, B);
    await klik(tombol("Batalkan"));
    await jeda(0);
    expect(tb.dipanggil("cancel_dupes")).toHaveLength(1);
    expect(screen.getByText("Pencarian dibatalkan")).toBeInTheDocument();
    expect(screen.queryByRole("grid", { name: "Grup duplikat" })).toBeNull();
    await kirimGrup(id, C);
    await selesai(id);
    expect(screen.queryByRole("grid", { name: "Grup duplikat" })).toBeNull();
    expect(pilihanHapus()).toBeNull();
    expect(useDup.getState().grup.size).toBe(0);
  });

  it("r15_batal_dengan_grup_ditandai_bertanya_dulu", async () => {
    await tampil();
    await mulaiDengan(A, B);
    await klik(centang("alfa.txt"));
    await klik(tombol("Batalkan"));
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain("1 tandaan");
    expect(tb.dipanggil("cancel_dupes")).toHaveLength(0);
    await klik(within(dialog).getByRole("button", { name: /Lanjut mencari/ }));
    expect(useDup.getState().fasa).toBe("berjalan");
    expect(pilihanHapus()?.berkas).toBe(2);
  });

  it("r15_dua_pencarian_beruntun_hanya_hasil_terbaru_dan_menunggu_yang_lama_berhenti", async () => {
    const pertama = tunda<{ id: number }>();
    let n = 0;
    tb.timpa.start_dupes = () => {
      n++;
      if (n === 1) return pertama.janji;
      // Seperti backend: thread lama belum selesai sebentar.
      if (n === 2) throw { kode: "duplikat_berjalan", pesan: "Pencarian duplikat sedang berjalan." };
      return { id: 2 };
    };
    await tampil();
    await klik(tombol("Cari duplikat"));
    await klik(tombol("Batalkan"));
    await klik(tombol("Cari lagi"));
    await jeda(0);
    expect(tb.dipanggil("cancel_dupes")).toHaveLength(0); // pekerjaan lama belum terdaftar
    expect(tb.dipanggil("start_dupes")).toHaveLength(1);
    await act(async () => pertama.selesai({ id: 1 }));
    await jeda(300);
    const urut = tb.panggilan.map(([c]) => c).filter((c) => c === "start_dupes" || c === "cancel_dupes");
    expect(urut).toEqual(["start_dupes", "cancel_dupes", "start_dupes", "start_dupes"]);
    tb.server = [B];
    await kirimGrup(1, A);
    await kirimGrup(2, B);
    expect(urutanNama()).toEqual(["beta.txt"]);
  });

  it("r15_grup_yang_datang_sebelum_id_diketahui_tidak_hilang", async () => {
    const t = tunda<{ id: number }>();
    tb.timpa.start_dupes = () => t.janji;
    await tampil();
    await klik(tombol("Cari duplikat"));
    await kirimGrup(5, A);
    await kirimGrup(4, B);
    await act(async () => t.selesai({ id: 5 }));
    await jeda();
    expect(urutanNama()).toEqual(["alfa.txt"]);
  });

  it("r15_selesai_tanpa_duplikat_dan_gagal_menyebut_langkah_berikutnya", async () => {
    await tampil();
    await selesaiDengan();
    expect(screen.getByText("Tidak ada duplikat")).toBeInTheDocument();
    await klik(tombol("Cari lagi"));
    await jeda(0);
    await selesai(tb.nomor, { ok: false, pesan: "Pencarian duplikat berhenti tak terduga" });
    expect(screen.getByRole("alert").textContent).toContain("berhenti tak terduga");
    expect(tombol("Cari lagi")).toBeEnabled();
  });

  it("r15_gagal_memulai_menampilkan_sebab", async () => {
    tb.timpa.start_dupes = () => {
      throw { kode: "gagal", pesan: "Pencarian duplikat tidak bisa dimulai. Coba lagi." };
    };
    await tampil();
    await klik(tombol("Cari duplikat"));
    await jeda(0);
    expect(screen.getByRole("alert").textContent).toContain("tidak bisa dimulai");
  });

  it("r15_file_dilewati_ditampilkan_dan_tidak_pernah_ditulis_nol_bila_tak_diketahui", async () => {
    await tampil();
    const id = await mulaiDengan(A);
    await progres(id, { skipped: 0, fraction: 0.4 });
    tb.berjalan = false;
    await selesai(id);
    // Progres terakhir tidak pernah datang (dibatasi 100 ms): jumlahnya tidak diketahui, bukan 0.
    expect(screen.getByTestId("dilewati").textContent).toBe("File yang tidak bisa dibaca: Tidak tersedia");
    await klik(tombol("Cari lagi"));
    await klik(screen.queryByRole("button", { name: "Buang dan cari lagi" }) ?? document.body);
    await jeda(0);
    await progres(tb.nomor, { skipped: 3, fraction: 0.5 });
    expect(screen.getByTestId("dilewati").textContent).toContain("Sedikitnya 3 file");
    await progres(tb.nomor, { skipped: 7, fraction: 1 });
    await selesai(tb.nomor);
    expect(screen.getByTestId("dilewati").textContent).toBe("7 file tidak bisa dibaca dan dilewati");
  });

  it("r13_pindaian_ulang_membuat_hasil_basi_dan_mengosongkan_tandaan", async () => {
    await tampil();
    await selesaiDengan(A, B);
    await klik(centang("alfa.txt"));
    expect(pilihanHapus()).not.toBeNull();
    tb.scans = [pindaian("C:\\", { versi: 2 })];
    tb.server = [];
    await act(() => usePindai.getState().muat());
    expect(screen.getByText("Hasil duplikat sudah usang")).toBeInTheDocument();
    expect(screen.queryByRole("grid", { name: "Grup duplikat" })).toBeNull();
    expect(pilihanHapus()).toBeNull();
    expect(tombol("Cari lagi")).toBeEnabled();
  });

  it("r13_done_basi_membuang_hasil", async () => {
    await tampil();
    const id = await mulaiDengan(A);
    await klik(centang("alfa.txt"));
    await selesai(id, { ok: false, basi: true, groups: 0, pesan: "Hasil pindaian berubah selama pencarian. Cari duplikat lagi." });
    expect(screen.getByText("Hasil duplikat sudah usang")).toBeInTheDocument();
    expect(pilihanHapus()).toBeNull();
  });

  it("r12_pindaian_perlu_diulang_menahan_nilai_hapus_dan_menawarkan_pindai_ulang", async () => {
    await tampil();
    await selesaiDengan(A, B);
    await klik(centang("alfa.txt"));
    tb.scans = [pindaian("C:\\", { perlu_pindai_ulang: true })];
    await act(() => usePindai.getState().muat());
    await jeda();
    expect(daftar()).toBeInTheDocument();
    expect(centang("alfa.txt")).toBeChecked();
    expect(pilihanHapus()).toBeNull();
    expect(screen.getByText(/Pindai ulang, lalu cari duplikat lagi/)).toBeInTheDocument();
    await klik(tombol("Pindai ulang"));
    expect(useApp.getState().scanRequest?.path).toBe("C:\\");
  });

  it("r15_hasil_tetap_ada_saat_pindah_layar_dan_event_tetap_diikuti", async () => {
    await tampil();
    const id = await mulaiDengan(A);
    await act(async () => useApp.getState().setScreen("besar"));
    tb.server = [A, B];
    await kirimGrup(id, B);
    await act(async () => useApp.getState().setScreen("duplikat"));
    expect(urutanNama()).toEqual(["alfa.txt", "beta.txt"]);
  });
});

describe("pilihan", () => {
  it("r16_ac9_grup_diurutkan_dari_penghematan_terbesar", async () => {
    await tampil();
    await selesaiDengan(C, B, A);
    expect(urutanNama()).toEqual(["alfa.txt", "beta.txt", "gama.txt"]);
    expect(barisNama("alfa.txt").textContent).toContain("3 × 100 MB");
    expect(barisNama("alfa.txt").textContent).toContain("200 MB");
  });

  it("r17_tidak_ada_yang_terbuka_atau_ditandai_sendiri", async () => {
    await tampil();
    await selesaiDengan(A, B);
    expect(within(daftar()).getAllByRole("checkbox").map((c) => (c as HTMLInputElement).checked)).toEqual([false, false]);
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(screen.getByText("Pilih grup untuk melihat salinannya")).toBeInTheDocument();
    expect(bilah().textContent).toContain("Belum ada grup yang ditandai");
    expect(pilihanHapus()).toBeNull();
    await bukaGrup("alfa.txt");
    expect(useDup.getState().tandai.size).toBe(0);
    expect(panel().textContent).toContain("belum ditandai");
    expect(panel().textContent).toContain("Disarankan disimpan");
    expect(panel().textContent).not.toContain("Ke Recycle Bin");
    expect(radio(A.files[0].path)).toBeChecked();
    expect(screen.queryByRole("button", { name: /Pindahkan ke Recycle Bin/ })).toBeNull();
  });

  it("r17_menandai_memilih_salinan_dan_chip", async () => {
    await tampil();
    await selesaiDengan(A, B);
    await bukaGrup("alfa.txt");
    await klik(centang("alfa.txt"));
    expect(panel().textContent).toContain("Ke Recycle Bin");
    expect(pilihanHapus()).toEqual({ pilihan: [{ group: "alfa", keep: A.files[0].path }], berkas: 2, bytes: 200 * MB, paths: [A.files[1].path, A.files[2].path] });
    await klik(centang("alfa.txt"));
    expect(pilihanHapus()).toBeNull();
    await klik(radio(A.files[2].path));
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "alfa", keep: A.files[2].path }]);
    await klik(tombol("Path terpendek"));
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "alfa", keep: A.files[1].path }]);
    expect(tombol("Path terpendek")).toHaveAttribute("aria-pressed", "true");
    expect(tombol("Terlama")).toHaveAttribute("aria-pressed", "false");
    await klik(tombol("Terbaru"));
    expect(radio(A.files[2].path)).toBeChecked();
    expect(within(screen.getByRole("radiogroup")).getAllByRole("radio").filter((r) => (r as HTMLInputElement).checked)).toHaveLength(1);
    expect(bilah().textContent).toContain("2 file ditandai");
    expect(bilah().textContent).toContain("200 MB");
  });

  it("r17_mengklik_salinan_yang_disarankan_juga_menandai", async () => {
    await tampil();
    await selesaiDengan(A);
    await bukaGrup("alfa.txt");
    await klik(radio(A.files[0].path));
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "alfa", keep: A.files[0].path }]);
  });

  it("r17_lewati_grup_melepas_tanda_membuka_grup_berikut_dan_memindahkan_fokus", async () => {
    await tampil();
    await selesaiDengan(A, B, C);
    await bukaGrup("alfa.txt");
    await klik(tombol("Terbaru"));
    await klik(tombol("Lewati grup"));
    expect(useDup.getState().tandai.size).toBe(0);
    expect(useDup.getState().buka).toBe("beta");
    expect(panel()).toHaveAccessibleName("Grup beta.txt");
    expect(document.activeElement).toBe(daftar());
    expect(barisNama("beta.txt")).toHaveAttribute("aria-selected", "true");
    await klik(tombol("Lewati grup"));
    await klik(tombol("Lewati grup"));
    expect(useDup.getState().buka).toBe("gama");
    expect(screen.getByText("Ini grup terakhir.")).toBeInTheDocument();
  });

  it("r17_grup_baru_dan_urutan_ulang_tidak_mengganti_yang_dibuka_ditandai_atau_disimpan", async () => {
    await tampil();
    const id = await mulaiDengan(B, C);
    await bukaGrup("beta.txt");
    await klik(radio(B.files[1].path));
    await klik(tombol("Jeda"));
    tb.server = [A, B, C];
    await kirimGrup(id, A);
    await selesai(id);
    expect(urutanNama()).toEqual(["alfa.txt", "beta.txt", "gama.txt"]);
    expect(useDup.getState().buka).toBe("beta");
    expect(barisNama("beta.txt")).toHaveAttribute("aria-selected", "true");
    expect(centang("beta.txt")).toBeChecked();
    expect(centang("alfa.txt")).not.toBeChecked();
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "beta", keep: B.files[1].path }]);
  });

  it("r15_r16_selagi_kursor_di_daftar_baris_tidak_berpindah_dan_grup_baru_di_bawah", async () => {
    await tampil();
    const id = await mulaiDengan(B, C);
    const wadah = screen.getByTestId("daftar-grup");
    fireEvent.pointerEnter(wadah);
    tb.server = [A, B, C];
    await kirimGrup(id, A);
    expect(urutanNama()).toEqual(["beta.txt", "gama.txt", "alfa.txt"]);
    expect(screen.getByText(/Urutan ditahan.*1 grup baru/)).toBeInTheDocument();
    fireEvent.pointerLeave(wadah);
    expect(urutanNama()).toEqual(["alfa.txt", "beta.txt", "gama.txt"]);
    expect(screen.queryByText(/Urutan ditahan/)).toBeNull();
    // Fokus keyboard di daftar juga menahan.
    await act(async () => daftar().focus());
    const D = grup("delta", 2, 900 * MB);
    await kirimGrup(id, D);
    expect(urutanNama().at(-1)).toBe("delta.txt");
    await act(async () => daftar().blur());
    expect(urutanNama()[0]).toBe("delta.txt");
  });

  it("r17_penyelarasan_yang_terlambat_tidak_mengganti_pilihan_pengguna", async () => {
    await tampil();
    await selesaiDengan(A, B);
    await bukaGrup("alfa.txt");
    await klik(centang("alfa.txt"));
    const t = tunda<unknown>();
    tb.timpa.dup_groups = () => t.janji;
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    expect(pilihanHapus()).toBeNull(); // selagi diselaraskan, tidak ada yang boleh dihapus
    await klik(radio(A.files[2].path));
    await bukaGrup("beta.txt");
    await act(async () => t.selesai({ total: 2, total_savings: 0, berjalan: false, groups: [A, B] }));
    await jeda(0);
    expect(useDup.getState().buka).toBe("beta");
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "alfa", keep: A.files[2].path }]);
  });

  it("r17_grup_yang_ditemukan_selagi_daftar_dibaca_ulang_tidak_dianggap_hilang", async () => {
    await tampil();
    const id = await mulaiDengan(A);
    const t = tunda<unknown>();
    tb.timpa.dup_groups = () => t.janji;
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await kirimGrup(id, B); // ditemukan sesudah potret dibuat backend
    await klik(centang("beta.txt"));
    await act(async () => t.selesai({ total: 1, total_savings: 0, berjalan: true, groups: [A] }));
    await jeda(0);
    expect(urutanNama()).toEqual(["alfa.txt", "beta.txt"]);
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "beta", keep: B.files[0].path }]);
  });

  it("r17_grup_atau_salinan_yang_hilang_keluar_dari_nilai_hapus", async () => {
    await tampil();
    await selesaiDengan(A, B, C);
    await bukaGrup("alfa.txt");
    await klik(centang("alfa.txt"));
    await klik(centang("beta.txt"));
    await klik(centang("gama.txt"));
    await bukaGrup("alfa.txt");
    // beta hilang; salinan alfa yang disimpan hilang; gama kehilangan salinan yang tidak disimpan.
    const A2 = { ...A, files: A.files.slice(1), files_total: 2, savings: 100 * MB, keep: { terlama: A.files[1].path, terbaru: A.files[2].path, path_terpendek: A.files[1].path } };
    const C2 = { ...C, files: C.files.slice(0, 3), files_total: 3, savings: 10 * MB };
    tb.server = [A2, C2];
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await jeda();
    expect(urutanNama()).toEqual(["alfa.txt", "gama.txt"]);
    expect(centang("alfa.txt")).not.toBeChecked();
    expect(pilihanHapus()).toEqual({ pilihan: [{ group: "gama", keep: C.files[0].path }], berkas: 2, bytes: 10 * MB, paths: [C.files[1].path, C.files[2].path] });
    expect(screen.getByText(/salinan yang dipilih untuk disimpan sudah tidak ada/i)).toBeInTheDocument();
  });

  it("r17_event_terlambat_tidak_menghidupkan_grup_yang_sudah_hilang", async () => {
    await tampil();
    const id = await mulaiDengan(A, B);
    tb.server = [A];
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await jeda();
    await kirimGrup(id, B); // event lama yang baru tiba
    expect(urutanNama()).toEqual(["alfa.txt"]);
  });

  it("r17_penyelarasan_gagal_menahan_nilai_hapus_dan_bisa_dicoba_lagi", async () => {
    await tampil();
    await selesaiDengan(A);
    await klik(centang("alfa.txt"));
    tb.timpa.dup_groups = () => {
      throw { kode: "gagal", pesan: "Daftar grup tidak terbaca." };
    };
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await jeda(0);
    expect(pilihanHapus()).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("tidak terbaca");
    delete tb.timpa.dup_groups;
    await klik(tombol("Coba lagi"));
    await jeda(0);
    expect(pilihanHapus()?.berkas).toBe(2);
  });

  it("r15_penyelarasan_mengambil_semua_halaman", async () => {
    const banyak = Array.from({ length: 450 }, (_, i) => grup(`g${i}`, 2, (500 - i) * MB));
    await tampil();
    await klik(tombol("Cari duplikat"));
    await jeda(0);
    tb.server = banyak;
    await selesai(tb.nomor); // tidak ada event grup yang sampai: ambil dari backend
    expect(tb.dipanggil("dup_groups").map((a) => a.offset)).toEqual([0, 200, 400]);
    expect(useDup.getState().urutan).toHaveLength(450);
  });

  it("r13_r17_grup_lebih_besar_dari_yang_dikirim_dinyatakan_dan_dihitung_benar", async () => {
    const besar = grup("banyak", 500, 2 * MB, "txt", { files_total: 1000, savings: 999 * 2 * MB });
    const tersembunyi = "D:\\Contoh\\Jauh\\banyak.txt";
    besar.keep = { ...besar.keep, terbaru: tersembunyi };
    await tampil();
    await selesaiDengan(besar);
    expect(barisNama("banyak.txt").textContent).toContain("1.000 × 2 MB");
    await bukaGrup("banyak.txt");
    expect(panel().textContent).toContain("Menampilkan 500 dari 1.000 salinan");
    // Daftarnya virtual: hanya yang terlihat dirender.
    expect(within(screen.getByRole("radiogroup")).getAllByRole("radio").length).toBeLessThan(20);
    await klik(centang("banyak.txt"));
    expect(pilihanHapus()?.berkas).toBe(999);
    expect(pilihanHapus()?.bytes).toBe(999 * 2 * MB);
    expect(pilihanHapus()?.paths).toHaveLength(499);
    await klik(tombol("Terbaru"));
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "banyak", keep: tersembunyi }]);
    expect(pilihanHapus()?.paths).toHaveLength(500);
    expect(radio(tersembunyi)).toBeChecked();
    expect(panel().textContent).toContain("di luar 500 yang tampil");
  });

  it("ru7_sepuluh_ribu_grup_hanya_merender_yang_terlihat", async () => {
    const banyak = Array.from({ length: 10_000 }, (_, i) => grup(`g${i}`, 2, (20_000 - i) * 1024));
    await tampil();
    await klik(tombol("Cari duplikat"));
    await jeda(0);
    tb.server = banyak;
    await selesai(tb.nomor);
    await waitFor(() => expect(useDup.getState().urutan).toHaveLength(10_000));
    expect(barisGrup().length).toBeLessThan(40);
    daftar().focus();
    fireEvent.keyDown(daftar(), { key: "End" });
    expect(useDup.getState().buka).toBe("g9999");
  }, 30_000);

  it("ru6_keyboard_spasi_menandai_dan_panah_salinan_memilih", async () => {
    await tampil();
    await selesaiDengan(A, B);
    daftar().focus();
    await act(async () => void fireEvent.keyDown(daftar(), { key: "ArrowDown" }));
    expect(useDup.getState().buka).toBe("alfa");
    expect(useDup.getState().tandai.size).toBe(0);
    await act(async () => void fireEvent.keyDown(daftar(), { key: " " }));
    expect(centang("alfa.txt")).toBeChecked();
    for (const c of within(daftar()).getAllByRole("checkbox")) expect(c).toHaveAttribute("tabindex", "-1");
    radio(A.files[0].path).focus();
    await act(async () => void fireEvent.keyDown(radio(A.files[0].path), { key: "ArrowDown" }));
    expect(radio(A.files[1].path)).toBeChecked();
    expect(document.activeElement).toBe(radio(A.files[1].path));
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "alfa", keep: A.files[1].path }]);
    expect(screen.getByTestId("path-lengkap").textContent).toContain(A.files[1].path);
  });
});

describe("panel", () => {
  it("r18_setiap_salinan_menampilkan_path_dan_waktu", async () => {
    await tampil();
    await selesaiDengan(grup("alfa", 2, 10 * MB, "txt", { files: [
      { path: "C:\\Contoh\\Satu\\alfa.txt", size: 10 * MB, mtime: null, created: null, protected: false },
      { path: "D:\\Contoh\\Dua\\alfa.txt", size: 10 * MB, mtime: 1_790_000_000, created: 1_780_000_000, protected: false },
    ] }));
    await bukaGrup("alfa.txt");
    const teks = screen.getByRole("radiogroup").textContent!;
    expect(teks).toContain("Dibuat Tidak tersedia");
    expect(teks).toContain("Diubah Tidak tersedia");
    expect(teks).toMatch(/Dibuat \d{1,2} \w{3} 2026, \d\d\.\d\d/);
    // Grup bukan foto: satu pratinjau untuk grup, bukan satu per salinan.
    await jeda();
    expect(tb.dipanggil("preview")).toEqual([{ path: "C:\\Contoh\\Satu\\alfa.txt" }]);
  });

  it("r18_foto_menampilkan_gambar_per_salinan_exif_dan_bandingkan_besar", async () => {
    const foto = grup("wisuda", 4, 8 * MB, "jpg");
    tb.timpa.preview = (a) => ({ preview: { kind: "Gambar", path: a.path, exif: { width: 4032, height: 3024, taken: "2026-03-14 19:12:00", camera: null } }, ukuran: 8 * MB, mtime: null, jenis: "gambar" });
    await tampil();
    await selesaiDengan(foto, A);
    await bukaGrup("wisuda.jpg");
    await jeda();
    expect(panel().textContent).toContain("4032 × 3024");
    expect(panel().textContent).toContain("14 Mar 2026, 19.12");
    expect(panel().textContent).toMatch(/Kamera\s*Tidak tersedia/);
    await klik(tombol("Bandingkan besar"));
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("Salinan 1 sampai 2 dari 4");
    expect(within(dialog).getAllByRole("radio")).toHaveLength(2);
    expect(dialog.textContent).toContain("Dibuat");
    await klik(within(dialog).getByRole("button", { name: "Berikutnya" }));
    await klik(within(dialog).getByRole("radio", { name: (n) => n.includes(foto.files[3].path) }));
    expect(pilihanHapus()?.pilihan).toEqual([{ group: "wisuda", keep: foto.files[3].path }]);
    await act(async () => void fireEvent.keyDown(dialog, { key: "Escape" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(tombol("Bandingkan besar"));
  });

  it("r18_bandingkan_besar_hanya_untuk_foto", async () => {
    await tampil();
    await selesaiDengan(A);
    await bukaGrup("alfa.txt");
    expect(screen.queryByRole("button", { name: "Bandingkan besar" })).toBeNull();
  });

  it("r38_buka_dan_buka_di_explorer_per_salinan", async () => {
    await tampil();
    await selesaiDengan(A);
    await bukaGrup("alfa.txt");
    await klik(screen.getAllByRole("button", { name: /^Buka di Explorer/ })[1]);
    await klik(screen.getAllByRole("button", { name: /^Buka(?! di)/ })[1]);
    expect(tb.dipanggil("reveal_path")).toEqual([{ path: A.files[1].path }]);
    expect(tb.dipanggil("open_path")).toEqual([{ path: A.files[1].path }]);
    expect(useDup.getState().tandai.size).toBe(0);
  });

  it("r38_file_yang_bisa_menjalankan_kode_dikonfirmasi_dengan_nama_dan_alasan", async () => {
    const skrip = grup("pasang", 2, 10 * MB, "bat");
    tb.timpa.open_path = (a) => {
      if (!a.konfirmasi) throw { kode: "perlu_konfirmasi", pesan: "File .bat bisa menjalankan program." };
      return null;
    };
    await tampil();
    await selesaiDengan(skrip);
    await bukaGrup("pasang.bat");
    await klik(screen.getAllByRole("button", { name: /^Buka(?! di)/ })[0]);
    let dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain("pasang.bat");
    expect(dialog.textContent).toContain("bisa menjalankan program");
    await klik(within(dialog).getByRole("button", { name: /Batal/ }));
    expect(tb.dipanggil("open_path")).toHaveLength(1);
    await klik(screen.getAllByRole("button", { name: /^Buka(?! di)/ })[0]);
    dialog = screen.getByRole("alertdialog");
    await klik(within(dialog).getByRole("button", { name: "Buka file" }));
    expect(tb.dipanggil("open_path").at(-1)).toEqual({ path: skrip.files[0].path, konfirmasi: true });
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("r38_gagal_membuka_menampilkan_sebab", async () => {
    tb.timpa.reveal_path = () => {
      throw { kode: "gagal_buka", pesan: "Explorer tidak bisa dibuka." };
    };
    await tampil();
    await selesaiDengan(A);
    await bukaGrup("alfa.txt");
    await klik(screen.getAllByRole("button", { name: /^Buka di Explorer/ })[0]);
    await jeda(0);
    expect(useApp.getState().toasts.map((t) => t.message)).toContain("Explorer tidak bisa dibuka.");
  });

  it("ac21_bagian_path_yang_berbeda_tetap_terlihat", async () => {
    const dalam = "Kumpulan Dokumen Sangat Panjang Sekali Untuk Test\\Bagian Kedua Yang Juga Panjang";
    const g = grup("sama", 2, 10 * MB, "txt", {});
    g.files[0].path = `C:\\Contoh\\${dalam}\\Cadangan Lama\\${dalam}\\sama.txt`;
    g.files[1].path = `C:\\Contoh\\${dalam}\\Salinan Kerja\\${dalam}\\sama.txt`;
    g.keep = { terlama: g.files[0].path, terbaru: g.files[1].path, path_terpendek: g.files[0].path };
    await tampil();
    await selesaiDengan(g);
    await bukaGrup("sama.txt");
    const terlihat = Array.from(screen.getByRole("radiogroup").querySelectorAll("[data-path] [aria-hidden]"), (e) => e.textContent!);
    expect(terlihat[0]).toContain("Cadangan Lama");
    expect(terlihat[1]).toContain("Salinan Kerja");
    expect(terlihat[0].length).toBeLessThan(g.files[0].path.length);
    expect(screen.getByRole("radiogroup").querySelector("[data-path]")).toHaveAttribute("title", g.files[0].path);
  });

  it("ru4_kontras_layar_duplikat", async () => {
    await tampil();
    await selesaiDengan(A, B);
    await bukaGrup("alfa.txt");
    await klik(centang("alfa.txt"));
    await jeda();
    expect(auditKontras()).toEqual([]);
  });

});

describe("nilai untuk Tugas 18, langkah acak", () => {
  /** Model sendiri: tidak memakai fungsi store mana pun untuk menghitung harapan. */
  it("r17_langkah_acak_selalu_tepat_satu_salinan_disimpan_per_grup_yang_ditandai", async () => {
    let benih = Number(import.meta.env.VITE_BENIH ?? 20261225);
    const acak = (n: number) => {
      benih = (benih * 48271) % 2147483647;
      return benih % n;
    };
    await tampil();
    await klik(tombol("Cari duplikat"));
    await jeda(0);
    const id = tb.nomor;
    const server = new Map<string, DupGroup>();
    const tanda = new Set<string>();
    const simpan = new Map<string, string>();
    let nomor = 0;
    const s = () => useDup.getState();

    for (let langkah = 0; langkah < Number(import.meta.env.VITE_LANGKAH ?? 300); langkah++) {
      const ids = [...server.keys()];
      const x = ids.length ? ids[acak(ids.length)] : null;
      const g = x ? server.get(x)! : null;
      const jenis = acak(8);
      if (jenis === 0 || !g) {
        const baru = grup(`r${++nomor}`, 2 + acak(4), (1 + acak(50)) * MB);
        server.set(baru.id, baru);
        tb.server = [...server.values()];
        await act(async () => {
          await kirim("dupes://group", { id, group: baru });
        });
        await jeda(100);
      } else if (jenis === 1) {
        const mau = !tanda.has(g.id);
        await act(async () => s().setTanda(g.id, mau));
        if (mau) {
          tanda.add(g.id);
          if (!simpan.has(g.id)) simpan.set(g.id, g.keep.terlama);
        } else tanda.delete(g.id);
      } else if (jenis === 2) {
        const p = g.files[acak(g.files.length)].path;
        await act(async () => s().pilihSalinan(g.id, p));
        tanda.add(g.id);
        simpan.set(g.id, p);
      } else if (jenis === 3) {
        const aturan = (["terlama", "terbaru", "path_terpendek"] as const)[acak(3)];
        await act(async () => s().pilihAturan(g.id, aturan));
        tanda.add(g.id);
        simpan.set(g.id, g.keep[aturan]);
      } else if (jenis === 4) {
        await act(async () => s().bukaGrup(g.id));
        await act(async () => s().lewati());
        tanda.delete(g.id);
      } else if (jenis === 5) {
        // Grup hilang, atau satu salinan hilang (bisa yang disimpan).
        const i = acak(g.files.length);
        const files = g.files.filter((_, k) => k !== i);
        const hilang = acak(3) === 0 || files.length < 2;
        if (hilang) server.delete(g.id);
        else server.set(g.id, { ...g, files, files_total: files.length, savings: g.size * (files.length - 1), keep: { terlama: files[0].path, terbaru: files.at(-1)!.path, path_terpendek: files[0].path } });
        if (hilang || (tanda.has(g.id) && !files.some((f) => f.path === simpan.get(g.id)))) {
          tanda.delete(g.id);
          simpan.delete(g.id);
        } else if (simpan.has(g.id) && !files.some((f) => f.path === simpan.get(g.id))) simpan.delete(g.id);
        tb.server = [...server.values()];
        await act(async () => usePindai.setState((p) => ({ revisi: p.revisi + 1 })));
        await jeda(0);
      } else {
        await act(async () => s().tahanUrutan(jenis === 6));
      }
      const harap = [...tanda].sort().map((gid) => ({ group: gid, keep: simpan.get(gid)! }));
      const nilai = pilihanHapus();
      expect([...(nilai?.pilihan ?? [])].sort((a, b) => a.group.localeCompare(b.group)), `langkah ${langkah}`).toEqual(harap.sort((a, b) => a.group.localeCompare(b.group)));
      const berkas = harap.reduce((n, p) => n + server.get(p.group)!.files.length - 1, 0);
      const bytes = harap.reduce((n, p) => n + (server.get(p.group)!.files.length - 1) * server.get(p.group)!.size, 0);
      expect(nilai?.berkas ?? 0, `langkah ${langkah}`).toBe(berkas);
      expect(nilai?.bytes ?? 0, `langkah ${langkah}`).toBe(bytes);
      expect(nilai?.paths.length ?? 0, `langkah ${langkah}`).toBe(berkas);
      for (const p of nilai?.pilihan ?? []) expect(nilai!.paths, `langkah ${langkah}`).not.toContain(p.keep);
    }
    expect(nomor).toBeGreaterThan(10);
  }, 60_000);
});
