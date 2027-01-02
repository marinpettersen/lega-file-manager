import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "../App";
import { cekNamaFolder } from "../lib/namaFolder";
import { cariSekarang, pilihanRapikan, setKataKunci, setOpsiRapikan, startRapikanSync, useRapikan } from "../lib/rapikan";
import { usePindai } from "../lib/scan";
import { useApp } from "../lib/store";
import { auditKontras } from "../test/contrast";
import { arsip, arsipSelesai, hit, jeda, kirim, laporan, MB, pasang, pindaian, rencana, tb } from "../test/rapikan";
import { tunda } from "../test/dup";
import { mockRapikan } from "../dev/rapikan";
import type { Hit, MovePlan, OpReport } from "../lib/types";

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
const daftar = () => screen.getByRole("grid", { name: "Hasil pencarian" });
const kotak = (path: string) => screen.getByRole("checkbox", { name: `Relevan: ${path}` });
const isian = () => screen.getByRole("searchbox", { name: "Kata kunci" });
const panel = () => screen.getByRole("region", { name: "Pratinjau" });
const dialog = () => screen.getByRole("dialog");
const pindahkan = () => within(bilah()).getByRole("button", { name: /^Pindahkan \d/ });
const terpilih = () => pilihanRapikan().paths;

const ketik = async (v: string, tunggu = 260) => {
  await act(async () => void fireEvent.change(isian(), { target: { value: v } }));
  if (tunggu) await jeda(tunggu);
};
async function tampil() {
  const r = render(<App />);
  await jeda(0);
  return r;
}
async function cari(hits: Hit[], v = "zeta") {
  tb.nama = () => hits;
  await tampil();
  await ketik(v);
}
/** Isi tujuan folder baru lewat dialog yang sudah terbuka. */
const pilihInduk = async () => {
  await klik(within(dialog()).getByRole("button", { name: "Pilih folder induk" }));
  await jeda();
};

const A = hit("C:\\Contoh\\zeta_notulen.txt", { size: 100 * MB });
const B = hit("C:\\Contoh\\Zeta.xlsx", { size: 50 * MB });
const M = hit("C:\\Contoh\\zetta.pdf", { group: "mirip", score: 0.93 });
const Z = arsip("C:\\Contoh\\cadangan.zip", { size: 200 * MB, archive_hits: 3 });

describe("keadaan", () => {
  it("r19_belum_dipindai_meminta_pindai", async () => {
    tb.scans = [];
    usePindai.setState({ scans: [] });
    await tampil();
    expect(screen.getByText("Belum ada hasil pindaian")).toBeInTheDocument();
    await klik(tombol("Pindai C:"));
    expect(useApp.getState().scanRequest?.path).toBe("C:\\");
  });

  it("r27_r34_pindaian_usang_disebut_dan_bisa_dipindai_ulang", async () => {
    await cari([A]);
    expect(screen.queryByText(/berubah sejak dipindai/)).toBeNull();
    // Sesudah urungkan: item yang kembali tidak ada di pindaian lama, jadi layarnya harus mengatakannya.
    tb.scans = [{ ...pindaian("C:\\"), perlu_pindai_ulang: true }];
    await act(async () => usePindai.setState({ scans: tb.scans }));
    expect(screen.getByText("Isi C:\\ berubah sejak dipindai, jadi sebagian file bisa tidak muncul di sini.")).toBeInTheDocument();
    await klik(tombol("Pindai ulang"));
    expect(useApp.getState().scanRequest?.path).toBe("C:\\");
  });

  it("r19_tanpa_kata_kunci_tidak_mencari", async () => {
    await tampil();
    expect(screen.getByText("Ketik kata kunci untuk mencari nama file dan folder")).toBeInTheDocument();
    await ketik("   ");
    expect(tb.dipanggil("search")).toHaveLength(0);
  });

  it("r19_debounce_200ms_hanya_kata_terakhir_dicari_dan_isian_tetap", async () => {
    await tampil();
    isian().focus();
    // Jam dipegang test: dengan jam sungguhan, mesin yang sibuk bisa melewati 200 ms sebelum pemeriksaan pertama.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    await ketik("z", 0);
    await ketik("ze", 0);
    await ketik("zet", 0);
    await act(async () => void vi.advanceTimersByTime(199));
    expect(tb.dipanggil("search")).toHaveLength(0);
    await act(async () => void vi.advanceTimersByTime(61));
    vi.useRealTimers();
    expect(tb.dipanggil("search").map((a) => a.kw)).toEqual(["zet"]);
    expect(isian()).toHaveValue("zet");
    expect(document.activeElement).toBe(isian());
  });

  it("r19_jawaban_kata_kunci_lama_yang_terlambat_dibuang", async () => {
    const lama = tunda<unknown>();
    tb.timpa.search = (a) => (a.kw === "lama" ? lama.janji : { id: 9, total: 1, per_kelompok: {}, offset: 0, hits: [A] });
    await tampil();
    await ketik("lama");
    await ketik("zeta");
    await act(async () => lama.selesai({ id: 1, total: 1, per_kelompok: {}, offset: 0, hits: [B] }));
    await jeda();
    expect(terpilih()).toEqual([A.path]);
    expect(screen.queryByRole("checkbox", { name: `Relevan: ${B.path}` })).toBeNull();
  });

  it("r19_gagal_dan_kosong_mengatakan_langkah_berikutnya", async () => {
    tb.timpa.search = () => {
      throw { kode: "gagal", pesan: "Pencarian tidak bisa dijalankan." };
    };
    await tampil();
    await ketik("zeta");
    expect(screen.getByText("Pencarian tidak bisa dijalankan.")).toBeInTheDocument();
    delete tb.timpa.search;
    await klik(tombol("Coba lagi"));
    await jeda();
    expect(screen.getByText(/Tidak ada yang cocok dengan “zeta”/)).toBeInTheDocument();
    expect(screen.getByText(/Nyalakan “Periksa isi arsip/)).toBeInTheDocument();
    await klik(screen.getByRole("switch", { name: /Termasuk nama mirip/ }));
    await jeda();
    expect(screen.getByText(/Nyalakan “Termasuk nama mirip”/)).toBeInTheDocument();
  });
});

describe("kelompok dan relevansi", () => {
  it("r20_r22_ac11_tiga_kelompok_dengan_centang_awal_hanya_kelompok_nama", async () => {
    await cari([A, B, M]);
    await klik(screen.getByRole("switch", { name: /Periksa isi arsip/ }));
    await jeda();
    await arsipSelesai([Z]);
    const teks = daftar().textContent!;
    expect(teks.indexOf("Nama mengandung “zeta”")).toBeLessThan(teks.indexOf("Nama mirip"));
    expect(teks.indexOf("Nama mirip")).toBeLessThan(teks.indexOf("Ditemukan di dalam arsip"));
    expect(kotak(A.path)).toBeChecked();
    expect(kotak(B.path)).toBeChecked();
    expect(kotak(M.path)).not.toBeChecked();
    expect(kotak(Z.path)).not.toBeChecked();
    expect(daftar().textContent).toContain("mirip 93%");
    expect(daftar().textContent).toContain("3 file cocok");
    expect(bilah().textContent).toContain("2 item relevan");
    expect(bilah().textContent).toContain("150 MB");
    expect(screen.getByRole("region", { name: "Rapikan" }).textContent).toContain("4 hasil, 2 ditandai relevan");
    // R-20: kata kunci disorot di nama.
    expect(Array.from(daftar().querySelectorAll("mark")).map((m) => m.textContent)).toContain("Zeta");
  });

  it("r22_pilihan_pengguna_menang_atas_pencarian_ulang_arsip_dan_opsi_tetapi_kata_baru_mulai_lagi", async () => {
    await cari([A, B, M]);
    await klik(kotak(A.path));
    await klik(kotak(M.path));
    await klik(screen.getByRole("switch", { name: /Periksa isi arsip/ }));
    await jeda();
    await arsipSelesai([Z]);
    await klik(kotak(Z.path));
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await jeda();
    await arsipSelesai([Z]);
    expect(kotak(A.path)).not.toBeChecked();
    expect(kotak(M.path)).toBeChecked();
    expect(kotak(Z.path)).toBeChecked();
    expect([...terpilih()].sort()).toEqual([B.path, M.path, Z.path].sort());
    await ketik("zet");
    await arsipSelesai([Z]);
    await ketik("zeta");
    await arsipSelesai([Z]);
    expect(kotak(A.path)).toBeChecked();
    expect(kotak(M.path)).not.toBeChecked();
    expect(kotak(Z.path)).not.toBeChecked();
  });

  it("r22_nama_yang_tidak_dicentang_backend_tampil_terpisah_dan_tidak_ikut_dipindahkan", async () => {
    const N = hit("C:\\Contoh\\node_modules\\zeta.js", { relevant: false });
    await cari([A, B, N, M]);
    expect(terpilih()).toEqual([A.path, B.path]);
    expect(kotak(N.path)).not.toBeChecked();
    const teks = daftar().textContent!;
    const judul = "Tengah kata atau folder program";
    expect(teks.indexOf("Nama mengandung “zeta”")).toBeLessThan(teks.indexOf(judul));
    expect(teks.indexOf(judul)).toBeLessThan(teks.indexOf("Nama mirip"));
    expect(bilah().textContent).toContain("2 item relevan");
    // Mencentang kelompok utama tidak menyentuhnya; pengguna tetap bisa memilihnya sendiri.
    const semua = screen.getByRole("checkbox", { name: "Tandai semua: Nama mengandung “zeta”" });
    await klik(semua);
    await klik(semua);
    expect(terpilih()).toEqual([A.path, B.path]);
    await klik(kotak(N.path));
    expect(terpilih()).toEqual([A.path, B.path, N.path]);
  });

  it("r22_judul_kelompok_menandai_dan_mengosongkan_semuanya", async () => {
    await cari([A, B, M]);
    const semua = () => screen.getByRole("checkbox", { name: "Tandai semua: Nama mengandung “zeta”" });
    expect(semua()).toBeChecked();
    await klik(kotak(A.path));
    expect((semua() as HTMLInputElement).indeterminate).toBe(true);
    await klik(semua());
    expect(terpilih()).toEqual([A.path, B.path]);
    await klik(semua());
    expect(terpilih()).toEqual([]);
    expect(pindahkan()).toBeDisabled();
    expect(bilah().textContent).toContain("Belum ada item yang ditandai relevan");
  });

  it("r26_item_di_dalam_folder_relevan_dan_arsip_di_dua_kelompok_dihitung_sekali", async () => {
    const folder = hit("C:\\Contoh\\Zeta Proyek", { is_dir: true, size: 300 * MB });
    const dalam = hit("C:\\Contoh\\Zeta Proyek\\zeta.txt", { size: 10 * MB });
    const zip = hit("C:\\Contoh\\zeta.zip", { size: 20 * MB });
    await cari([folder, dalam, zip]);
    await klik(screen.getByRole("switch", { name: /Periksa isi arsip/ }));
    await jeda();
    await arsipSelesai([arsip(zip.path, { size: 20 * MB, archive_hits: 4 })]);
    expect(screen.getAllByRole("checkbox", { name: `Relevan: ${zip.path}` })).toHaveLength(1);
    expect(daftar().textContent).toContain("4 file cocok");
    expect(terpilih()).toEqual([folder.path, zip.path]);
    expect(bilah().textContent).toContain("2 item relevan");
    expect(bilah().textContent).toContain("320 MB");
    expect(kotak(dalam.path)).toBeChecked();
    expect(kotak(dalam.path)).toBeDisabled();
    expect(daftar().textContent).toContain("Ikut folder Zeta Proyek");
    await klik(kotak(folder.path));
    expect(kotak(dalam.path)).toBeEnabled();
    expect(terpilih()).toEqual([dalam.path, zip.path]);
  });

  it("r12_item_terlindungi_tidak_bisa_ditandai_dan_menjelaskan_sebabnya", async () => {
    const T = hit("C:\\Windows\\zeta.dll", { protected: true });
    await cari([T, A]);
    expect(kotak(T.path)).toBeDisabled();
    expect(kotak(T.path)).not.toBeChecked();
    expect(daftar().textContent).toContain("Area terlindungi");
    await klik(screen.getByRole("checkbox", { name: "Tandai semua: Nama mengandung “zeta”" }));
    await klik(screen.getByRole("checkbox", { name: "Tandai semua: Nama mengandung “zeta”" }));
    expect(terpilih()).toEqual([A.path]);
  });

  it("ru7_r26_semua_halaman_dimuat_dihitung_dan_dikirim", async () => {
    const banyak = Array.from({ length: 4500 }, (_, i) => hit(`C:\\Contoh\\zeta ${String(i).padStart(5, "0")}.txt`, { size: MB }));
    await cari(banyak);
    await jeda(50);
    expect(tb.dipanggil("search").map((a) => a.offset)).toEqual([0, 2000, 4000]);
    expect(terpilih()).toHaveLength(4500);
    expect(bilah().textContent).toContain("4.500 item relevan");
    expect(within(daftar()).getAllByRole("row").length).toBeLessThan(40);
    daftar().focus();
    fireEvent.keyDown(daftar(), { key: "End" });
    await jeda();
    expect(kotak(banyak[4499].path)).toBeChecked();
    await klik(pindahkan());
    await pilihInduk();
    expect((tb.dipanggil("plan_move").at(-1)!.paths as string[]).length).toBe(4500);
  }, 30_000);

  it("ru7_hasil_melebihi_batas_muat_dinyatakan_dan_sisanya_tidak_ikut", async () => {
    const banyak = Array.from({ length: 20_500 }, (_, i) => hit(`C:\\Contoh\\zeta ${i}.txt`));
    await cari(banyak);
    await jeda(100);
    expect(terpilih()).toHaveLength(20_000);
    expect(screen.getByRole("region", { name: "Rapikan" }).textContent).toContain("Menampilkan 20.000 dari 20.500 hasil");
  }, 60_000);
});

describe("arsip", () => {
  const nyalakan = async () => {
    await klik(screen.getByRole("switch", { name: /Periksa isi arsip/ }));
    await jeda();
  };

  it("r21_ac12_catatan_tampil_tanpa_nol_dan_tidak_bisa_dibuka_dikelompokkan", async () => {
    await cari([A]);
    await nyalakan();
    const kunci = (n: number) => arsip(`C:\\Contoh\\pakai${n}.zip`, { archive_hits: 0, archive_note: "Tidak bisa dibuka" });
    await arsipSelesai([Z, arsip("C:\\Contoh\\rahasia.zip", { archive_hits: 0, archive_note: "Terkunci" }), kunci(1), kunci(2)]);
    const teks = daftar().textContent!;
    expect(teks).toContain("Terkunci");
    expect(teks.indexOf("Terkunci")).toBeLessThan(teks.indexOf("Tidak bisa dibuka"));
    expect(teks.indexOf("3 file cocok")).toBeLessThan(teks.indexOf("Terkunci"));
    expect(teks.match(/Mungkin dipakai aplikasi lain/g)).toHaveLength(1);
    expect(teks).toContain("tutup lalu cari lagi");
    expect(teks.match(/Tidak bisa dibuka/g)).toHaveLength(1);
    expect(teks).not.toMatch(/(^|\D)0 file cocok/);
  });

  it("r21_memeriksa_menunda_pindah_menampilkan_progres_dan_bisa_dibatalkan", async () => {
    await cari([A]);
    await nyalakan();
    expect(pindahkan()).toBeDisabled();
    expect(bilah().textContent).toContain("Isi arsip masih diperiksa");
    await kirim("archive://progress", { id: tb.arsip, selesai: 3, total: 12 });
    expect(screen.getByRole("progressbar", { name: "Pemeriksaan arsip" })).toHaveAttribute("aria-valuenow", "25");
    await klik(tombol("Batalkan pemeriksaan"));
    expect(tb.dipanggil("cancel_archive_search")).toHaveLength(1);
    await arsipSelesai([Z], { ok: false, dibatalkan: true, tidak_lengkap: true });
    expect(screen.getByText(/Pemeriksaan arsip dibatalkan\. Hasil arsip belum lengkap/)).toBeInTheDocument();
    expect(kotak(Z.path)).not.toBeChecked();
    expect(pindahkan()).toBeEnabled();
    await klik(tombol("Periksa lagi"));
    await jeda();
    expect(tb.dipanggil("start_archive_search")).toHaveLength(2);
  });

  it("r21_hit_arsip_pekerjaan_lama_diabaikan", async () => {
    await cari([A]);
    await nyalakan();
    const lama = tb.arsip;
    await ketik("zet");
    await arsipSelesai([Z], {}, lama);
    expect(screen.queryByRole("checkbox", { name: `Relevan: ${Z.path}` })).toBeNull();
    expect(pindahkan()).toBeDisabled();
  });
});

describe("pindah mati dengan alasan", () => {
  it("r26_selagi_mencari_atau_kata_kunci_belum_dicari", async () => {
    await cari([A]);
    expect(pindahkan()).toBeEnabled();
    await ketik("zetaa", 0);
    expect(pindahkan()).toBeDisabled();
    expect(bilah().textContent).toContain("Daftar sedang diperbarui");
    await ketik("zeta", 260);
    expect(pindahkan()).toBeEnabled();
  });

  it("r26_selagi_pindaian_berjalan_dan_sampai_daftar_diperbarui", async () => {
    await cari([A]);
    await act(async () => usePindai.setState({ berjalan: { kunci: 1, path: "C:\\", id: 1, files: 0, bytes: 0, current: "", elapsedMs: 0, mulaiMs: 0, driveSaatMulai: "C:\\" } }));
    expect(pindahkan()).toBeDisabled();
    expect(bilah().textContent).toContain("Pemindaian sedang berjalan");
    const ulang = tunda<unknown>();
    tb.timpa.search = () => ulang.janji;
    await act(async () => usePindai.setState((s) => ({ berjalan: null, revisi: s.revisi + 1 })));
    await jeda();
    expect(pindahkan()).toBeDisabled();
    expect(kotak(A.path)).toBeInTheDocument();
    await act(async () => ulang.selesai({ id: 9, total: 0, per_kelompok: {}, offset: 0, hits: [] }));
    await jeda();
    expect(screen.queryByRole("checkbox", { name: `Relevan: ${A.path}` })).toBeNull();
    expect(pindahkan()).toBeDisabled();
  });
});

describe("dialog pindah", () => {
  const buka = async (hits: Hit[] = [A, B]) => {
    await cari(hits);
    await klik(pindahkan());
    await jeda();
  };
  const utama = () => within(dialog()).getByRole("button", { name: /^Pindahkan/ });

  it("r23_ac13_folder_baru_lewat_pemilih_induk_dan_nama_bawaan_kata_kunci", async () => {
    await buka();
    expect(utama()).toBeDisabled();
    expect(dialog().textContent).toContain("Pilih folder induk dulu");
    await pilihInduk();
    expect(within(dialog()).getByRole("textbox", { name: "Nama folder baru" })).toHaveValue("zeta");
    expect(tb.dipanggil("plan_move").at(-1)).toEqual({ paths: [A.path, B.path], dest: { jenis: "baru", induk: "D:\\Induk", nama: "zeta" } });
    expect(utama()).toBeEnabled();
    expect(utama()).toHaveTextContent("Pindahkan 2 item");
    expect(utama().className).toContain("bg-accent");
  });

  it("r23_nama_folder_diperiksa_saat_mengetik_sama_dengan_backend", async () => {
    expect(cekNamaFolder("  ")).toBe("Nama folder baru belum diisi");
    expect(cekNamaFolder("a:b")).toBe('Nama folder tidak boleh memuat ":"');
    expect(cekNamaFolder("a\tb")).toBe('Nama folder tidak boleh memuat "\t"');
    expect(cekNamaFolder("a.")).toBe("Nama folder tidak boleh diakhiri titik atau spasi");
    expect(cekNamaFolder("a ")).toBe("Nama folder tidak boleh diakhiri titik atau spasi");
    expect(cekNamaFolder("Com1.txt")).toBe('"Com1.txt" adalah nama yang dicadangkan Windows');
    expect(cekNamaFolder("x".repeat(256))).toBe("Nama folder baru terlalu panjang");
    expect(cekNamaFolder("com10")).toBeNull();
    await buka();
    await pilihInduk();
    const n = tb.dipanggil("plan_move").length;
    await act(async () => void fireEvent.change(within(dialog()).getByRole("textbox", { name: "Nama folder baru" }), { target: { value: "nul" } }));
    await jeda(260);
    expect(dialog().textContent).toContain('"nul" adalah nama yang dicadangkan Windows');
    expect(utama()).toBeDisabled();
    expect(tb.dipanggil("plan_move")).toHaveLength(n);
  });

  it("r23_terakhir_dipakai_dari_backend_dan_folder_lain_lewat_dialog_windows", async () => {
    tb.timpa.recent_destinations = () => ["E:\\Arsip\\Lama"];
    await buka();
    await klik(within(dialog()).getByRole("button", { name: /E:\\Arsip\\Lama/ }));
    await jeda();
    expect(tb.dipanggil("plan_move").at(-1)!.dest).toEqual({ jenis: "ada", path: "E:\\Arsip\\Lama" });
    await klik(within(dialog()).getByRole("button", { name: "Pilih folder tujuan" }));
    await jeda();
    expect(tb.dipanggil("plan_move").at(-1)!.dest).toEqual({ jenis: "ada", path: "D:\\Induk" });
  });

  it("r26_ac14_rencana_menampilkan_instan_salin_waktu_ruang_dan_nama_sama", async () => {
    tb.timpa.plan_move = () => rencana({ instant: 1, copy: 1, copy_bytes: 1024 ** 3, est_secs: 90, space_ok: true });
    await buka();
    await pilihInduk();
    const t = dialog().textContent!;
    expect(t).toMatch(/Instan\s*1 item/);
    expect(t).toMatch(/Disalin\s*1 item \(1 GB\)/);
    expect(t).toContain("perkiraan");
    expect(t).toMatch(/Ruang di tujuan\s*Cukup/);
    expect(t).toContain("(2)");
    expect(t).toContain("Bisa diurungkan");
  });

  it.each([
    [{ space_ok: false, copy: 2 }, "Tidak cukup", "Ruang di drive tujuan tidak cukup"],
    [{ space_ok: null, copy: 2 }, "Tidak diketahui", "Ruang kosong tujuan tidak bisa diukur"],
    [{ space_ok: null, instant: 0, copy: 0, blocked: "Folder tujuan tidak ditemukan" }, "Tidak tersedia", "Folder tujuan tidak ditemukan"],
  ] as [Partial<MovePlan>, string, string][])("r26_ruang_%o_mematikan_tombol_dengan_alasan", async (p, ruang, alasan) => {
    tb.timpa.plan_move = () => rencana(p);
    await buka();
    await pilihInduk();
    expect(dialog().textContent).toMatch(new RegExp(`Ruang di tujuan\\s*${ruang}`));
    expect(dialog().textContent).toContain(alasan);
    expect(utama()).toBeDisabled();
  });

  it("r26_rencana_yang_terlambat_tidak_menyalakan_tombol_untuk_tujuan_lain", async () => {
    const lambat = tunda<MovePlan>();
    tb.timpa.plan_move = (a) => ((a.dest as { nama: string }).nama === "zeta" ? rencana({ instant: 2 }) : lambat.janji);
    await buka();
    await pilihInduk();
    expect(utama()).toBeEnabled();
    const nama = within(dialog()).getByRole("textbox", { name: "Nama folder baru" });
    await act(async () => void fireEvent.change(nama, { target: { value: "lain" } }));
    expect(utama()).toBeDisabled();
    await jeda(260);
    const kedua = tunda<MovePlan>();
    tb.timpa.plan_move = () => kedua.janji;
    await act(async () => void fireEvent.change(nama, { target: { value: "lagi" } }));
    await jeda(260);
    await act(async () => lambat.selesai(rencana({ instant: 2 })));
    await jeda();
    expect(utama()).toBeDisabled();
    await act(async () => kedua.selesai(rencana({ instant: 2 })));
    await jeda();
    expect(utama()).toBeEnabled();
  });

  it("r26_daftar_berubah_selagi_dialog_terbuka_mematikan_tombol", async () => {
    await buka();
    await pilihInduk();
    tb.nama = () => [A, B, hit("C:\\Contoh\\zeta baru.txt")];
    await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
    await jeda(60);
    expect(utama()).toBeDisabled();
    expect(dialog().textContent).toContain("Daftar berubah");
  });

  it("r27_ac15_progres_batal_tanpa_operasi_kedua_lalu_ringkasan_dan_urungkan", async () => {
    const jalan = tunda<OpReport>();
    tb.timpa.move_items = () => jalan.janji;
    await buka();
    await pilihInduk();
    await klik(utama());
    await klik(screen.getByRole("dialog"));
    expect(tb.dipanggil("move_items")).toEqual([{ paths: [A.path, B.path], dest: { jenis: "baru", induk: "D:\\Induk", nama: "zeta" } }]);
    expect(within(dialog()).queryByRole("button", { name: /^Pindahkan/ })).toBeNull();
    await kirim("move://progress", { selesai: 1, total: 2, item_selesai: 1, item_total: 2 });
    expect(within(dialog()).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
    expect(dialog().textContent).toContain("1 dari 2 item");
    fireEvent.keyDown(dialog(), { key: "Escape" });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await klik(within(dialog()).getByRole("button", { name: "Batalkan" }));
    expect(tb.dipanggil("cancel_move")).toHaveLength(1);
    const dimuat = tb.dipanggil("list_scans").length;
    tb.nama = () => [B];
    await act(async () =>
      jalan.selesai(laporan([A.path], { dibatalkan: true, skipped: [{ path: B.path, kode: "gagal", pesan: "Dibatalkan" }], bytes: 100 * MB })),
    );
    await jeda(60);
    expect(tb.dipanggil("list_scans").length).toBeGreaterThan(dimuat);
    const t = dialog().textContent!;
    expect(t).toContain("1 item dipindahkan");
    expect(t).toContain("1 item belum sempat dipindahkan");
    const toast = useApp.getState().toasts.at(-1)!;
    expect(toast.action?.label).toBe("Urungkan");
    await klik(within(dialog()).getByRole("button", { name: "Urungkan" }));
    await jeda(60);
    expect(tb.dipanggil("undo")).toEqual([{ op_id: 7 }]);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("r27_item_dilewati_ditulis_beserta_sebabnya", async () => {
    tb.timpa.move_items = () => laporan([A.path], { skipped: [{ path: B.path, kode: "dipakai", pesan: "Sedang dipakai aplikasi lain." }] });
    await buka();
    await pilihInduk();
    await klik(utama());
    await jeda(60);
    expect(dialog().textContent).toContain("1 item tidak dipindahkan");
    expect(dialog().textContent).toContain("Sedang dipakai aplikasi lain.");
    expect(dialog().textContent).toContain(B.path);
  });

  it("r27_galat_pindah_tampil_di_dialog_dan_bisa_ditutup", async () => {
    tb.timpa.move_items = () => {
      throw { kode: "operasi_berjalan", pesan: "Operasi lain sedang berjalan." };
    };
    await buka();
    await pilihInduk();
    await klik(utama());
    await jeda(60);
    expect(dialog().textContent).toContain("Operasi lain sedang berjalan.");
    await klik(within(dialog()).getByRole("button", { name: "Batal" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("pratinjau", () => {
  it("r36_folder_tidak_dipratinjau_dan_relevansi_sama_dengan_kotak", async () => {
    const folder = hit("C:\\Contoh\\Zeta Proyek", { is_dir: true, size: 300 * MB });
    await cari([folder, A]);
    await klik(within(daftar()).getByText("300 MB"));
    await jeda();
    expect(tb.dipanggil("preview")).toHaveLength(0);
    expect(panel().textContent).toContain("Folder");
    expect(panel().textContent).toContain("300 MB");
    const bukan = within(panel()).getByRole("radio", { name: "Bukan" });
    await klik(bukan);
    expect(kotak(folder.path)).not.toBeChecked();
    await klik(kotak(folder.path));
    expect(within(panel()).getByRole("radio", { name: "Relevan" })).toBeChecked();
  });

  it("r36_r37_ac20_teks_disorot_dan_entri_arsip_yang_cocok_di_atas", async () => {
    tb.timpa.preview = (a) =>
      a.entry
        ? { preview: { kind: "Teks", content: "isi zeta", ranges: [[4, 8]], hits: 1, truncated: false }, ukuran: 1, mtime: 1_790_000_000, jenis: "teks" }
        : {
            preview: { kind: "Arsip", truncated: false, listing: { status: "Ok", total: 3, entries: [{ path: "aaa.txt", size: 1, is_dir: false }, { path: "bbb/", size: 0, is_dir: true }, { path: "bbb/Zéta.txt", size: 1, is_dir: false }] } },
            ukuran: 1, mtime: 1_790_000_000, jenis: "arsip",
          };
    await cari([hit("C:\\Contoh\\zeta.zip")]);
    await klik(within(daftar()).getByText("10 MB"));
    await jeda(60);
    expect(tb.dipanggil("preview")[0]).toEqual({ path: "C:\\Contoh\\zeta.zip", kw: "zeta" });
    const entri = within(panel()).getAllByRole("listitem");
    expect(entri[0].textContent).toContain("Zéta.txt");
    expect(entri[0].querySelector("mark")?.textContent).toBe("Zéta");
    await klik(within(entri[0]).getByRole("button"));
    await jeda(60);
    expect(tb.dipanggil("preview").at(-1)).toEqual({ path: "C:\\Contoh\\zeta.zip", kw: "zeta", entry: "bbb/Zéta.txt" });
    expect(panel().querySelector("mark")?.textContent).toBe("zeta");
    await klik(within(panel()).getByRole("button", { name: "Kembali ke isi arsip" }));
    await jeda(60);
    expect(within(panel()).getAllByRole("listitem")).toHaveLength(3);
  });

  it("r38_buka_dan_buka_di_explorer", async () => {
    await cari([A]);
    await klik(within(daftar()).getByText("100 MB"));
    await klik(within(panel()).getByRole("button", { name: "Buka di Explorer" }));
    await klik(within(panel()).getByRole("button", { name: "Buka" }));
    expect(tb.dipanggil("reveal_path")).toEqual([{ path: A.path }]);
    expect(tb.dipanggil("open_path")).toEqual([{ path: A.path }]);
  });
});

describe("keyboard dan kontras", () => {
  it("ru6_spasi_menandai_baris_dan_judul_kelompok", async () => {
    await cari([A, B]);
    daftar().focus();
    const tekan = (key: string) => act(async () => void fireEvent.keyDown(daftar(), { key }));
    await tekan("Home");
    await tekan(" ");
    expect(terpilih()).toEqual([]);
    await tekan(" ");
    await tekan("ArrowDown");
    await tekan(" ");
    expect(terpilih()).toEqual([B.path]);
    for (const c of within(daftar()).getAllByRole("checkbox")) expect(c).toHaveAttribute("tabindex", "-1");
  });

  it("ru4_kontras_layar_dan_dialog", async () => {
    await cari([A, M]);
    await klik(within(daftar()).getByText("100 MB"));
    expect(auditKontras(document.body)).toEqual([]);
    await klik(pindahkan());
    await pilihInduk();
    expect(auditKontras(document.body)).toEqual([]);
  });
});

describe("putaran perbaikan 1", () => {
  const teksLayar = () => screen.getByRole("region", { name: "Rapikan" }).textContent!;
  const siapDialog = async (hits: Hit[] = [A, B]) => {
    await cari(hits);
    await klik(pindahkan());
    await pilihInduk();
  };
  const utama = () => within(dialog()).getByRole("button", { name: /^Pindahkan \d/ });

  it("r27_r33_urungkan_dari_toast_lama_selagi_memindahkan_tidak_menutup_dialog_progres", async () => {
    await siapDialog();
    await klik(utama());
    await jeda(60);
    const lama = useApp.getState().toasts.at(-1)!;
    await klik(within(dialog()).getByRole("button", { name: "Selesai" }));
    await jeda(60);
    const jalan = tunda<OpReport>();
    tb.timpa.move_items = () => jalan.janji;
    await klik(pindahkan());
    await klik(utama());
    await act(async () => lama.action!.onClick());
    await jeda(60);
    expect(tb.dipanggil("undo")).toHaveLength(0);
    expect(within(dialog()).getByRole("button", { name: "Batalkan" })).toBeInTheDocument();
    expect(useApp.getState().toasts.at(-1)!.message).toContain("Operasi lain masih berjalan");
    await act(async () => jalan.selesai(laporan([A.path])));
    await jeda(60);
    expect(dialog().textContent).toContain("Pemindahan selesai");
  });

  it("r35_masalah_urungkan_tampil_di_layar_lain", async () => {
    tb.timpa.undo = () => laporan([A.path], { skipped: [{ path: B.path, kode: "hilang", pesan: "Item sudah tidak ada." }] });
    await siapDialog();
    await klik(utama());
    await jeda(60);
    const toast = useApp.getState().toasts.at(-1)!;
    await klik(within(dialog()).getByRole("button", { name: "Selesai" }));
    await act(async () => useApp.getState().setScreen("peta"));
    await act(async () => toast.action!.onClick());
    await jeda(60);
    expect(dialog().textContent).toContain("1 item tidak bisa dikembalikan");
    expect(dialog().textContent).toContain("Item sudah tidak ada.");
  });

  it("r27_ru5_ringkasan_pindah_tidak_menulis_0_b_untuk_ukuran_yang_tidak_diketahui", async () => {
    tb.timpa.move_items = () => laporan([A.path], { bytes: 0 });
    await siapDialog([hit(A.path, { size: 0, unreadable: true })]);
    await klik(utama());
    await jeda(60);
    expect(dialog().textContent).toContain("1 item dipindahkan (Tidak tersedia)");
    expect(dialog().textContent).not.toContain("0 B");
  });

  it("r27_sesudah_batal_hitungan_item_tidak_berkedip_penuh", async () => {
    tb.timpa.move_items = () => tunda<OpReport>().janji;
    await siapDialog();
    await klik(utama());
    await klik(within(dialog()).getByRole("button", { name: "Batalkan" }));
    await kirim("move://progress", { selesai: 2, total: 2, item_selesai: 2, item_total: 2 });
    expect(dialog().textContent).not.toContain("2 dari 2 item");
    expect(dialog().textContent).toContain("Membatalkan");
  });

  it("r26_baris_item_bukan_yang_ikut_berada_tepat_di_bawah_judul", async () => {
    const folder = hit("C:\\Contoh\\Zeta Proyek", { is_dir: true });
    const anak = hit("C:\\Contoh\\Zeta Proyek\\zeta satu.txt");
    await cari([folder, anak]);
    await klik(pindahkan());
    const judul = within(dialog()).getByRole("heading", { level: 2 });
    expect(judul.nextElementSibling!.textContent).toContain("1 hasil ikut di dalam folder");
  });

  it("r27_progres_pindah_ditulis_dalam_ukuran_persen_dan_jumlah_item", async () => {
    tb.timpa.move_items = () => tunda<OpReport>().janji;
    await siapDialog();
    await klik(utama());
    await kirim("move://progress", { selesai: 420 * MB, total: 840 * MB, item_selesai: 1, item_total: 2 });
    const t = dialog().textContent!;
    expect(t).toContain("420 MB dari 840 MB");
    expect(t).toContain("50%");
    expect(t).toContain("1 dari 2 item");
    expect(t).not.toContain(`${420 * MB}`);
    expect(within(dialog()).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
  });

  it("r26_batas_20000_menyebut_bahwa_isi_folder_tercentang_ikut_pindah", async () => {
    await cari(Array.from({ length: 20_500 }, (_, i) => hit(`C:\\Contoh\\zeta ${i}.txt`)));
    await jeda(100);
    const kalimat = /Yang dipindahkan hanya yang tercentang di daftar, beserta isi folder yang tercentang/;
    expect(teksLayar()).toContain("Menampilkan 20.000 dari 20.500 hasil");
    expect(teksLayar()).toMatch(kalimat);
    await klik(pindahkan());
    await jeda();
    expect(dialog().textContent).toContain("20.000 dari 20.500 hasil");
    expect(dialog().textContent).toMatch(kalimat);
  }, 60_000);

  it("ru7_halaman_dari_pencarian_berbeda_diulang_dan_tidak_pernah_tampil_sebagian", async () => {
    const banyak = Array.from({ length: 2500 }, (_, i) => hit(`C:\\Contoh\\zeta ${i}.txt`));
    let nomor = 0;
    // Jumlahnya sama, tetapi tiap halaman berasal dari pencarian lain.
    tb.timpa.search = (a) => ({ id: ++nomor, hasil: nomor, total: banyak.length, per_kelompok: {}, offset: a.offset, hits: banyak.slice(Number(a.offset), Number(a.offset) + 2000) });
    await tampil();
    await ketik("zeta");
    await jeda(60);
    expect(tb.dipanggil("search")).toHaveLength(6);
    expect(terpilih()).toEqual([]);
    expect(screen.getByText(/Hasil pindaian terus berubah/)).toBeInTheDocument();
    expect(screen.queryByRole("contentinfo")?.textContent ?? "").not.toContain("item relevan");
  });

  it("r21_pemeriksaan_arsip_kedua_tidak_menyisakan_hasil_cakupan_lama", async () => {
    await cari([A]);
    await klik(screen.getByRole("switch", { name: /Periksa isi arsip/ }));
    await jeda();
    await arsipSelesai([Z]);
    await klik(kotak(Z.path));
    expect(terpilih()).toContain(Z.path);
    await act(async () => setOpsiRapikan({ fuzzy: false }));
    await jeda();
    expect(screen.queryByRole("checkbox", { name: `Relevan: ${Z.path}` })).toBeNull();
    expect(terpilih()).toEqual([A.path]);
  });

  it("ru5_r4_folder_tak_terbaca_tidak_ditulis_0_b_atau_ukuran_utuh", async () => {
    const buta = hit("C:\\Contoh\\zeta tertutup", { is_dir: true, size: 0, unreadable: true, tidak_lengkap: true });
    const sebagian = hit("C:\\Contoh\\zeta sebagian", { is_dir: true, size: 5 * MB, tidak_lengkap: true });
    await cari([buta, sebagian]);
    expect(daftar().textContent).toContain("Tidak tersedia");
    expect(daftar().textContent).toContain("≥ 5 MB");
    expect(daftar().textContent).not.toContain("0 B");
    expect(bilah().textContent).toContain("≥ 5 MB");
    await klik(within(daftar()).getByText("Tidak tersedia"));
    expect(panel().textContent).toContain("Tidak tersedia");
    expect(panel().textContent).not.toContain("0 B");
    await klik(pindahkan());
    expect(dialog().textContent).toMatch(/Ukuran\s*≥ 5 MB/);
  });

  it("r23_folder_baru_yang_sudah_ada_dinyatakan", async () => {
    tb.timpa.plan_move = () => rencana({ instant: 2, dest_exists: true });
    await siapDialog();
    expect(dialog().textContent).toContain("Folder “zeta” sudah ada. Item akan ditambahkan ke folder itu");
    expect(utama()).toBeEnabled();
  });

  it("r26_dialog_menyebut_hasil_yang_ikut_di_dalam_folder_termasuk_yang_bukan", async () => {
    const folder = hit("C:\\Contoh\\Zeta Proyek", { is_dir: true });
    const [c1, c2] = ["satu", "dua"].map((n) => hit(`C:\\Contoh\\Zeta Proyek\\zeta ${n}.txt`));
    tb.nama = () => [folder, c1, c2];
    await tampil();
    await ketik("zeta");
    await act(async () => useRapikan.getState().tandai([c1.path], false));
    await klik(pindahkan());
    expect(dialog().textContent).toContain("2 hasil ikut di dalam folder yang dipindahkan, termasuk 1 yang tidak dicentang");
  });

  it.each([
    [{ space_ok: false, copy: 2 }, "kosongkan ruang di sana, pilih tujuan di drive lain, atau tandai lebih sedikit item"],
    [{ space_ok: null, copy: 2 }, "Periksa drive tujuan masih tersambung, atau pilih tujuan lain"],
  ] as [Partial<MovePlan>, string][])("r26_alasan_ruang_%o_menyebut_langkah_berikutnya", async (p, langkah) => {
    tb.timpa.plan_move = () => rencana(p);
    await siapDialog();
    expect(dialog().textContent).toContain(langkah);
  });

  it("ru6_enter_di_nama_folder_menjalankan_tombol_utama_bila_aktif", async () => {
    tb.timpa.move_items = () => tunda<OpReport>().janji;
    await siapDialog();
    const nama = () => within(dialog()).getByRole("textbox", { name: "Nama folder baru" });
    await act(async () => void fireEvent.change(nama(), { target: { value: "nul" } }));
    await act(async () => void fireEvent.keyDown(nama(), { key: "Enter" }));
    expect(tb.dipanggil("move_items")).toHaveLength(0);
    await act(async () => void fireEvent.change(nama(), { target: { value: "lain" } }));
    await jeda(260);
    await act(async () => void fireEvent.keyDown(nama(), { key: "Enter", repeat: true }));
    expect(tb.dipanggil("move_items")).toHaveLength(0);
    await act(async () => void fireEvent.keyDown(nama(), { key: "Enter" }));
    expect(tb.dipanggil("move_items")).toHaveLength(1);
  });

  it("ru2_path_tujuan_di_bilah_bawah_dipendekkan_di_tengah", async () => {
    await cari([A]);
    const panjang = "D:\\Arsip kerja sintetis\\Tahun berjalan\\Kegiatan lapangan\\Hasil akhir";
    await act(async () => useRapikan.getState().setTujuan({ jenis: "ada", path: panjang }));
    const b = within(bilah()).getByRole("button", { name: /^Pindahkan ke:/ });
    expect(b.textContent).toContain("…");
    expect(b.textContent).toContain("Hasil akhir");
    expect(b).toHaveAttribute("title", panjang);
  });

  it("ru4_fokus_sesudah_selesai_tidak_jatuh_ke_body", async () => {
    await siapDialog();
    tb.nama = () => [];
    pindahkan().focus();
    await klik(utama());
    await jeda(60);
    await klik(within(dialog()).getByRole("button", { name: "Selesai" }));
    await jeda(60);
    expect(document.activeElement).toBe(isian());
  });

  it("ru4_jumlah_hasil_dan_tidak_ada_hasil_diumumkan_di_wilayah_yang_sudah_terpasang", async () => {
    tb.nama = (kw) => (kw === "zeta" ? [A, B] : []);
    await tampil();
    const sebelum = screen.getAllByRole("status");
    const memuat = (t: string) => sebelum.some((n) => n.isConnected && n.textContent!.includes(t));
    await ketik("zeta");
    expect(memuat("2 hasil, 2 ditandai relevan")).toBe(true);
    await ketik("kosong");
    expect(memuat("Tidak ada yang cocok dengan “kosong”")).toBe(true);
  });

  it("r35_urungkan_tampak_sibuk_lalu_menulis_galat_riwayat_dan_menawarkan_pindai_ulang", async () => {
    const jalan = tunda<OpReport>();
    tb.timpa.undo = () => jalan.janji;
    await siapDialog();
    await klik(utama());
    await jeda(60);
    await klik(within(dialog()).getByRole("button", { name: "Urungkan" }));
    expect(dialog().textContent).toContain("Mengurungkan");
    expect(within(dialog()).getByRole("progressbar")).toBeInTheDocument();
    await act(async () => jalan.selesai(laporan([A.path], { journal_error: "Riwayat tidak bisa ditulis", perlu_pindai_ulang: ["C:\\"] })));
    await jeda(60);
    expect(dialog().textContent).toContain("1 item dikembalikan");
    expect(dialog().textContent).toContain("Riwayat tidak bisa ditulis");
    await klik(within(dialog()).getByRole("button", { name: "Pindai ulang C:" }));
    expect(useApp.getState().scanRequest?.path).toBe("C:\\");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("r33_pindah_yang_gagal_seluruhnya_memuat_ulang_daftar_dan_menunjuk_riwayat", async () => {
    tb.timpa.move_items = () => {
      throw { kode: "gagal", pesan: "Perintah berhenti tak terduga." };
    };
    await siapDialog();
    const [muat, cariSebelum] = [tb.dipanggil("list_scans").length, tb.dipanggil("search").length];
    await klik(utama());
    await jeda(80);
    expect(tb.dipanggil("list_scans").length).toBeGreaterThan(muat);
    expect(tb.dipanggil("search").length).toBeGreaterThan(cariSebelum);
    expect(dialog().textContent).toContain("Sebagian file mungkin sudah dipindahkan. Periksa Riwayat");
  });

  it("r12_penolakan_sebelum_apa_pun_diubah_tidak_menyebut_sebagian_dipindahkan", async () => {
    tb.timpa.move_items = () => {
      throw { kode: "terlindungi", pesan: "Area terlindungi tidak bisa dihapus atau dipindahkan. Tidak ada yang diubah." };
    };
    await siapDialog();
    await klik(utama());
    await jeda(80);
    expect(dialog().textContent).not.toContain("Sebagian file mungkin");
  });

  it("r36_r37_tombol_buka_di_luar_daerah_gulir_dan_teks_folder_apa_adanya", async () => {
    await cari([hit("C:\\Contoh\\Zeta Proyek", { is_dir: true, size: 300 * MB })]);
    await klik(within(daftar()).getByText("300 MB"));
    for (let n: HTMLElement | null = within(panel()).getByRole("button", { name: "Buka" }); n && n !== panel().parentElement; n = n.parentElement) {
      expect(n.className).not.toContain("overflow-auto");
    }
    expect(panel().textContent).toContain("Antar drive, tautan dan file yang hanya tersimpan online tetap di tempat asal");
    expect(panel().textContent).not.toContain("Seluruh isinya");
  });

  it("r27_mock_ikut_membuang_isi_folder_yang_dipindahkan", async () => {
    const m = mockRapikan(null);
    const cariMock = async () => ((await m.tangani("search", { kw: "zeta", opts: { fuzzy: true, kind: "semua", drives: null } })) as { hits: Hit[] }).hits.map((h) => h.path);
    const folder = (await cariMock()).find((p) => p.endsWith("Proyek Zeta"))!;
    expect((await cariMock()).some((p) => p.startsWith(`${folder}\\`))).toBe(true);
    await m.tangani("move_items", { paths: [folder], dest: { jenis: "ada", path: "D:\\Contoh" } });
    expect((await cariMock()).filter((p) => p === folder || p.startsWith(`${folder}\\`))).toEqual([]);
  });
});

/**
 * Model acak dengan benih tetap: urutan bebas tandai, tandai kelompok, pencarian ulang dengan isi server berubah,
 * halaman yang terlambat, hit arsip, ganti opsi, dan ganti kata kunci. Yang dipindahkan harus selalu sama dengan
 * perhitungan model sendiri.
 */
describe("model relevansi", () => {
  it("r22_r26_ru7_urutan_acak_tidak_pernah_menyimpang_dari_model", async () => {
    let benih = 20261225;
    const acak = (n: number) => {
      benih = (benih * 48271) % 2147483647;
      return benih % n;
    };
    const folder = ["C:\\D", "C:\\D\\zeta", "C:\\D\\zeta\\sub", "C:\\E"];
    const kumpulan: Hit[] = [
      hit("C:\\D\\zeta", { is_dir: true, size: 1000 }),
      hit("C:\\D\\zeta\\sub", { is_dir: true, group: "mirip", size: 500 }),
      hit("C:\\Windows\\zeta", { protected: true, size: 3 }),
      ...Array.from({ length: 2600 }, (_, i) => hit(`${folder[acak(4)]}\\f${i}.zip`, { group: i % 3 === 0 ? "mirip" : "nama", size: 1 + acak(50) })),
    ];
    const isiArsip: Hit[] = [
      arsip(kumpulan[5].path, { size: kumpulan[5].size }),
      arsip("C:\\E\\luar.zip", { size: 77 }),
      arsip("C:\\D\\zeta\\sub\\dalam.zip", { size: 9 }),
    ];
    let ada = new Set<number>(kumpulan.map((_, i) => i));
    let ulang = false;
    const namaKini = () => {
      const l = kumpulan.filter((_, i) => ada.has(i));
      return [...l.filter((h) => h.group === "nama"), ...l.filter((h) => h.group === "mirip")];
    };
    const tertahan: (() => void)[] = [];
    let tahan = false;
    tb.timpa.search = (a) => {
      const semua = namaKini();
      const offset = Number(a.offset ?? 0);
      const jawab = { id: ++tb.nomor, total: semua.length, per_kelompok: {}, offset, hits: semua.slice(offset, offset + Number(a.limit)) };
      if (!tahan) return jawab;
      const t = tunda<unknown>();
      tertahan.push(() => t.selesai(jawab));
      return t.janji;
    };
    const lepas = startRapikanSync();
    usePindai.setState({ scans: tb.scans });

    const model = new Map<string, boolean>();
    let kw = "zeta";
    let arsipOn = false;
    const tenang = async () => {
      tahan = false;
      while (tertahan.length) await act(async () => tertahan.shift()!());
      await jeda(10);
      if (useRapikan.getState().arsip.status === "jalan") await arsipSelesai(isiArsip);
    };
    setKataKunci(kw);
    await act(async () => void cariSekarang());
    await tenang();

    for (let langkah = 0; langkah < 70; langkah++) {
      const aksi = acak(7);
      const baris = () => [...namaKini(), ...(arsipOn ? isiArsip.filter((z) => !namaKini().some((h) => h.path === z.path)) : [])];
      if (aksi <= 1) {
        const l = baris().filter((h) => !h.protected);
        const h = l[acak(l.length)];
        const nilai = acak(2) === 0;
        await act(async () => useRapikan.getState().tandai([h.path], nilai));
        model.set(h.path, nilai);
      } else if (aksi === 2) {
        const g = (["nama", "mirip"] as const)[acak(2)];
        const nilai = acak(2) === 0;
        const l = baris().filter((h) => h.group === g && !h.protected).map((h) => h.path);
        await act(async () => useRapikan.getState().tandai(l, nilai));
        for (const p of l) model.set(p, nilai);
      } else if (aksi === 3) {
        // Isi server berubah, lalu jawaban halaman ditahan sementara pengguna mengubah pilihan.
        ada = new Set(kumpulan.map((_, i) => i).filter(() => acak(20) !== 0));
        tahan = acak(2) === 0;
        ulang = true;
        await act(async () => usePindai.setState((s) => ({ revisi: s.revisi + 1 })));
        if (tahan) {
          const h = useRapikan.getState().nama.find((x) => !x.protected)!;
          await act(async () => useRapikan.getState().tandai([h.path], false));
          model.set(h.path, false);
        }
        await tenang();
      } else if (aksi === 4) {
        arsipOn = !arsipOn;
        await act(async () => setOpsiRapikan({ arsipOn }));
        await tenang();
      } else if (aksi === 5 && acak(4) === 0) {
        kw = kw === "zeta" ? "zet" : "zeta";
        model.clear();
        tahan = true;
        setKataKunci(kw);
        await act(async () => void cariSekarang());
        await tenang();
      } else {
        // Halaman kata kunci lama yang terlambat tidak boleh mengubah apa pun.
        tahan = true;
        const lain = kw === "zeta" ? "zet" : "zeta";
        setKataKunci(lain);
        await act(async () => void cariSekarang());
        const telat = tertahan.splice(0);
        model.clear();
        setKataKunci(kw);
        await act(async () => void cariSekarang());
        await tenang();
        for (const t of telat) await act(async () => t());
        await jeda(5);
      }
      const list = baris();
      const relevan = list.filter((h) => !h.protected && (model.get(h.path) ?? h.group === "nama"));
      const dirs = relevan.filter((h) => h.is_dir).map((h) => `${h.path}\\`);
      const harap = relevan.filter((h) => !dirs.some((d) => h.path.startsWith(d)));
      const nyata = pilihanRapikan();
      expect([...nyata.paths].sort(), `langkah ${langkah} aksi ${aksi}`).toEqual(harap.map((h) => h.path).sort());
      expect(nyata.bytes, `langkah ${langkah}`).toBe(harap.reduce((n, h) => n + h.size, 0));
      const terlihat = new Set(nyata.baris.map((b) => b.kunci));
      expect(nyata.paths.filter((p) => !terlihat.has(p))).toEqual([]);
    }
    expect(ulang).toBe(true);
    lepas();
  }, 120_000);
});

describe("hapus dari Rapikan", () => {
  it("r28_r22_del_menghapus_persis_yang_tercentang_dan_menyebut_yang_dicentang_otomatis", async () => {
    tb.timpa.delete_items = (a) => laporan(a.paths as string[]);
    await cari([A, B, M]);
    await act(async () => (document.activeElement as HTMLElement | null)?.blur());
    await klik(kotak(B.path));
    const disetujui = [...terpilih()];
    expect(disetujui).toEqual([A.path]);
    await act(async () => void fireEvent.keyDown(document.body, { key: "Delete" }));
    const d = screen.getByRole("alertdialog");
    expect(d.textContent).toContain("Hapus 1 item ke Recycle Bin?");
    expect(d.textContent).toContain("dicentang otomatis");
    expect(d.textContent).not.toContain("Zeta.xlsx");
    await jeda(420);
    await act(async () => void fireEvent.click(within(d).getByRole("button", { name: "Hapus ke Recycle Bin" }), { detail: 1 }));
    await jeda(40);
    expect(tb.dipanggil("delete_items")).toEqual([{ paths: disetujui }]);
  });

  it("r28_ru6_sesudah_dialog_hapus_tertutup_fokus_kembali_ke_daftar_bukan_ke_kolom_cari", async () => {
    tb.timpa.delete_items = (a) => laporan(a.paths as string[]);
    await cari([A, B]);
    await act(async () => (document.activeElement as HTMLElement | null)?.blur());
    await act(async () => void fireEvent.keyDown(document.body, { key: "Delete" }));
    await jeda(420);
    await act(async () => void fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Hapus ke Recycle Bin" }), { detail: 1 }));
    await jeda(60);
    expect(document.activeElement?.getAttribute("role")).toMatch(/^(grid|list)$/);
  });

  it("r28_daftar_yang_berubah_selagi_dialog_terbuka_mematikan_konfirmasi", async () => {
    await cari([A, B]);
    await act(async () => (document.activeElement as HTMLElement | null)?.blur());
    await act(async () => void fireEvent.keyDown(document.body, { key: "Delete" }));
    await act(async () => useRapikan.setState({ usang: true }));
    expect(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Hapus ke Recycle Bin" })).toBeDisabled();
    expect(tb.dipanggil("delete_items")).toEqual([]);
  });
});
