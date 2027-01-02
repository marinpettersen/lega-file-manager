/** Pengosongan permanen harus tetap benar sampai saat dikirim (R-31, R-31a), dan temuan tinjauan alur hapus. */
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "../App";
import { karantinakan, mintaHapus, mintaKosongkanBin, mintaUrungTerakhir, urungkan, useAksi, type PermintaanHapus } from "../lib/actions";
import { notify, useApp, type Screen } from "../lib/store";
import type { DriveDto, IsiOperasi } from "../lib/types";
import { DRIVE_SIAP, DRIVE_TANPA_RECYCLE } from "../test/fixtures";
import { entri, GB, item, jeda, klik, lapor, pasang, tb, toastAkhir } from "../test/hapus";

beforeEach(() => {
  pasang();
  fireEvent.keyUp(window, { key: "Enter" });
});
afterEach(() => {
  cleanup();
  clearMocks();
});

async function tampil(layar: Screen = "riwayat") {
  useApp.setState({ screen: layar });
  render(<App />);
  await jeda(40);
}
const konfirm = () => screen.getByRole("alertdialog");
const tombol = (nama: string | RegExp) => within(konfirm()).getByRole("button", { name: nama });
const setuju = async (nama: string) => {
  await jeda(300);
  await klik(tombol(nama), { detail: 1 });
  await jeda(60);
};

/** Drive C: yang dilaporkan backend; `ganti` mengubahnya lalu memancarkannya seperti `drives://changed`. */
function driveHidup() {
  let kini: DriveDto | null = DRIVE_SIAP;
  const daftar = () => (kini ? [kini, DRIVE_TANPA_RECYCLE] : [DRIVE_TANPA_RECYCLE]);
  tb.timpa.list_drives = daftar;
  tb.timpa.refresh_drives = daftar;
  return {
    diam(d: DriveDto | null) {
      kini = d;
    },
    async ganti(d: DriveDto | null) {
      kini = d;
      await act(async () => useApp.getState().applyDrives(daftar()));
    },
  };
}
const bin = (o: Partial<NonNullable<DriveDto["recycle"]>>): DriveDto => ({ ...DRIVE_SIAP, recycle: { ...DRIVE_SIAP.recycle!, ...o } });
const bukaBin = async () => {
  await act(async () => mintaKosongkanBin("C:\\"));
  await jeda(20);
};

describe("Kosongkan Recycle Bin hanya mengosongkan yang disebut dialog", () => {
  const kasus: [string, DriveDto | null, string][] = [
    ["media lain", { ...DRIVE_SIAP, volume: "vol-lain" }, "media lain"],
    ["ukuran", bin({ size: 5 * GB }), "berubah"],
    ["jumlah", bin({ items: 2 }), "berubah"],
    ["drive dicabut", null, "tidak terpasang"],
    ["tidak terbaca", { ...DRIVE_SIAP, status: "tidak_tersedia", recycle: null, volume: null }, "tidak bisa dibaca"],
  ];
  it.each(kasus)("r31a_perubahan_%s_membuat_dialog_usang_untuk_seterusnya", async (_n, baru, sebab) => {
    const d = driveHidup();
    await tampil();
    await bukaBin();
    await d.ganti(baru);
    expect(konfirm()).toHaveTextContent(sebab);
    expect(konfirm()).toHaveTextContent("41 item");
    expect(tombol("Kosongkan Recycle Bin")).toBeDisabled();
    // Angka yang kembali sama tidak menghidupkannya lagi.
    await d.ganti(DRIVE_SIAP);
    expect(tombol("Kosongkan Recycle Bin")).toBeDisabled();
    expect(tb.dipanggil("empty_recycle_bin")).toEqual([]);
  });

  it("r31a_buka_lagi_menyebut_angka_baru_dan_mengirim_angka_itu", async () => {
    const d = driveHidup();
    await tampil();
    await bukaBin();
    await d.ganti({ ...bin({ items: 7, size: GB }), volume: "vol-lain" });
    await klik(tombol("Buka lagi dengan angka terbaru"));
    await jeda(40);
    expect(konfirm()).toHaveTextContent("7 item");
    expect(konfirm()).toHaveTextContent("1 GB");
    await setuju("Kosongkan Recycle Bin");
    expect(tb.dipanggil("empty_recycle_bin")).toEqual([{ drive: "C:\\", volume: "vol-lain", bytes: GB, items: 7 }]);
  });

  it("r31a_dibaca_ulang_tepat_sebelum_dikirim", async () => {
    const d = driveHidup();
    await tampil();
    await bukaBin();
    d.diam(bin({ items: 40 }));
    await setuju("Kosongkan Recycle Bin");
    expect(tb.dipanggil("empty_recycle_bin")).toEqual([]);
    expect(konfirm()).toHaveTextContent("berubah");
  });

  it("r31a_penolakan_backend_membuat_dialog_usang_tanpa_toast_galat", async () => {
    tb.timpa.empty_recycle_bin = () => {
      throw { kode: "isi_berubah", pesan: "Drive itu sekarang berisi media lain. Tidak ada yang dikosongkan." };
    };
    await tampil();
    await bukaBin();
    await setuju("Kosongkan Recycle Bin");
    expect(konfirm()).toHaveTextContent("Tidak ada yang dikosongkan");
    expect(tombol("Kosongkan Recycle Bin")).toBeDisabled();
    expect(useApp.getState().toasts).toEqual([]);
  });

  it("r31a_ru5_ukuran_yang_tidak_terbaca_disebut_dan_tetap_terikat_ke_medianya", async () => {
    const d = driveHidup();
    d.diam(bin({ query_failed: true, size: 0, items: 0 }));
    await tampil();
    await bukaBin();
    expect(konfirm()).toHaveTextContent("ukuran Tidak tersedia, jumlah item Tidak tersedia");
    await setuju("Kosongkan Recycle Bin");
    expect(tb.dipanggil("empty_recycle_bin")).toEqual([{ drive: "C:\\", volume: "vol-C", bytes: null, items: null }]);
  });
});

const isiOperasi = (jumlah: number, o: Partial<IsiOperasi> = {}): IsiOperasi => ({ jumlah, berkas: jumlah, tak_terbaca: [], ditambah: 0, hilang: 0, ubah_di: null, ukuran_beda: false, bytes: jumlah * GB, sampel: Array.from({ length: Math.min(jumlah, 5) }, (_, i) => item(`C:\\Contoh\\isi-${i}.txt`)), sidik: `s${jumlah}`, ...o });
/** Entri karantina terputus: catatan barisnya "0 item berhasil" walau bisa ada isinya. */
const terputus = () => entri(5, { jenis: "karantina", status: "tidak_selesai", bisa_dikosongkan: true, item_total: 9, item_ok: 0, size: 9 * GB });
const bukaBaris = async (nama: RegExp) => {
  await klik(screen.getByRole("button", { name: nama }));
  await jeda(40);
};

describe("Kosongkan karantina menyebut persis yang akan hilang", () => {
  it("r31_angka_dan_sidik_datang_dari_backend_bukan_dari_baris_riwayat", async () => {
    tb.riwayat = [terputus()];
    tb.timpa.operation_contents = () => isiOperasi(3);
    await tampil();
    await bukaBaris(/^Kosongkan Karantina/);
    expect(konfirm()).toHaveTextContent("3 GB, 3 item");
    expect(konfirm()).toHaveTextContent("isi-2.txt");
    expect(konfirm().textContent).not.toContain("0 item");
    await setuju("Kosongkan karantina");
    expect(tb.dipanggil("empty_quarantine")).toEqual([{ op_id: 5, sidik: "s3" }]);
  });

  it("r31_selagi_dihitung_tidak_bisa_dikonfirmasi_dan_tidak_menyebut_angka", async () => {
    tb.riwayat = [terputus()];
    tb.timpa.operation_contents = () => new Promise(() => {});
    await tampil();
    await bukaBaris(/^Kosongkan Karantina/);
    expect(konfirm()).toHaveTextContent("Menghitung isi karantina");
    expect(tombol("Kosongkan karantina")).toBeDisabled();
  });

  it.each([
    ["isi_berubah", "Isi karantina sudah berubah. Tidak ada yang dikosongkan."],
    ["sebagian_gagal", "1 item gagal diproses"],
  ])("r30_r31_%s_membuat_dialog_usang_memuat_ulang_pindaian_dan_buka_lagi_menghitung_ulang", async (kode, pesan) => {
    tb.riwayat = [terputus()];
    let n = 3;
    tb.timpa.operation_contents = () => isiOperasi(n);
    tb.timpa.empty_quarantine = () => {
      n = 2;
      throw { kode, pesan };
    };
    await tampil();
    await bukaBaris(/^Kosongkan Karantina/);
    const pindaian = tb.dipanggil("list_scans").length;
    const riwayat = tb.dipanggil("history").length;
    await setuju("Kosongkan karantina");
    expect(konfirm()).toHaveTextContent(pesan);
    expect(tombol("Kosongkan karantina")).toBeDisabled();
    expect(tb.dipanggil("list_scans").length).toBeGreaterThan(pindaian);
    expect(tb.dipanggil("history").length).toBeGreaterThan(riwayat);
    await klik(tombol("Buka lagi dengan angka terbaru"));
    await jeda(40);
    expect(konfirm()).toHaveTextContent("2 GB, 2 item");
  });

  it.each([[/^Kosongkan Karantina/], [/^Urungkan Karantina/]])("r31_r34_isi_yang_gagal_dihitung_disebut_tanpa_masih_menghitung_%s", async (nama) => {
    tb.riwayat = [terputus()];
    tb.timpa.operation_contents = () => {
      throw { kode: "gagal", pesan: "Riwayat tidak terbaca" };
    };
    await tampil();
    await bukaBaris(nama);
    expect(konfirm()).toHaveTextContent("Riwayat tidak terbaca");
    expect(konfirm().textContent).not.toContain("Menghitung");
  });

  it("r34_konfirmasi_urungkan_memakai_sumber_yang_sama", async () => {
    tb.riwayat = [terputus()];
    tb.timpa.operation_contents = () => isiOperasi(2);
    await tampil();
    await bukaBaris(/^Urungkan Karantina/);
    expect(konfirm()).toHaveTextContent("2 item (2 GB)");
    expect(konfirm()).toHaveTextContent("isi-1.txt");
    expect(konfirm().textContent).not.toContain("9 item");
  });

  it("r34_urungkan_hapus_yang_terputus_menyebut_batas_atas", async () => {
    tb.riwayat = [entri(6, { status: "tidak_selesai", item_total: 4 })];
    await tampil();
    await bukaBaris(/^Urungkan Hapus/);
    expect(konfirm()).toHaveTextContent("Paling banyak 4 item");
  });
});

const permintaan = (o: Partial<PermintaanHapus> = {}): PermintaanHapus => ({
  perintah: { jenis: "item", paths: ["C:\\a"] }, jumlah: 1, satuan: "item", berkas: 1, bytes: GB, tidakLengkap: false, paths: ["C:\\a"], peringatan: [], masihSama: () => true, ...o,
});
async function hapus(p: PermintaanHapus) {
  await act(async () => mintaHapus(p));
  await setuju("Hapus ke Recycle Bin");
}
/** Jawaban hapus yang menampilkan ringkasan (ada yang ditolak). */
const campuran = (op_id: number) => lapor(["C:\\a"], { op_id, skipped: [{ path: "C:\\b", kode: "terlalu_besar", pesan: "Terlalu besar" }] });

/**
 * Tekan `key` seperti di peramban pada elemen yang sedang fokus: Enter pada tombol menjadi klik bila tidak dicegah,
 * Tab yang tidak dicegah memindah fokus ke tombol berikutnya.
 */
async function ketik(key: "Enter" | "Tab") {
  const el = document.activeElement as HTMLElement;
  let lanjut = true;
  await act(async () => {
    lanjut = fireEvent.keyDown(el, { key });
  });
  if (lanjut && key === "Enter" && el.tagName === "BUTTON") await klik(el);
  if (lanjut && key === "Tab") {
    const semua = within(konfirm()).getAllByRole("button");
    await act(async () => semua[semua.indexOf(el) + 1].focus());
  }
  await act(async () => void fireEvent.keyUp(document.activeElement ?? document.body, { key }));
  await jeda(40);
}

describe("Enter di dialog hapus dan pengosongan: fokus awal di Batal (R-U6)", () => {
  const dialog: [string, string, string, () => Promise<void>][] = [
    ["r28_ru6_hapus", "Hapus ke Recycle Bin", "delete_items", async () => {
      await tampil("peta");
      await act(async () => mintaHapus(permintaan()));
    }],
    ["r31a_ru6_kosongkan_recycle_bin", "Kosongkan Recycle Bin", "empty_recycle_bin", async () => {
      await tampil();
      await bukaBin();
    }],
    ["r31_ru6_kosongkan_karantina", "Kosongkan karantina", "empty_quarantine", async () => {
      tb.riwayat = [terputus()];
      await tampil();
      await bukaBaris(/^Kosongkan Karantina/);
    }],
  ];

  it.each(dialog)("%s_enter_tanpa_memindah_fokus_membatalkan_tanpa_mengirim_apa_pun", async (_id, _nama, perintah, buka) => {
    await buka();
    await jeda(300); // melewati penjaga Enter tertahan; sebelum itu Enter diabaikan sama sekali
    expect(document.activeElement).toBe(tombol(/Batal/));
    await ketik("Enter");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(tb.dipanggil(perintah)).toEqual([]);
  });

  it.each(dialog)("%s_tab_ke_tombol_merah_lalu_enter_mengonfirmasi", async (_id, nama, perintah, buka) => {
    await buka();
    await jeda(300);
    await ketik("Tab");
    expect(document.activeElement).toBe(tombol(nama));
    await ketik("Enter");
    expect(tb.dipanggil(perintah)).toHaveLength(1);
  });
});

describe("dialog berbahaya: hanya tombol merah yang difokus yang bisa mengonfirmasi (R-U6)", () => {
  const dialog: [string, string, string, () => Promise<void>][] = [
    ["r28_ru6_hapus", "Hapus ke Recycle Bin", "delete_items", async () => {
      await tampil("peta");
      await act(async () => mintaHapus(permintaan()));
    }],
    ["r31a_ru6_kosongkan_recycle_bin", "Kosongkan Recycle Bin", "empty_recycle_bin", async () => {
      await tampil();
      await bukaBin();
    }],
    ["r31_ru6_kosongkan_karantina", "Kosongkan karantina", "empty_quarantine", async () => {
      tb.riwayat = [terputus()];
      await tampil();
      await bukaBaris(/^Kosongkan Karantina/);
    }],
  ];
  /** Klik pada teks: peramban memfokus leluhur terdekat yang bisa difokus, yaitu panel dialog. */
  const klikTeks = async () => {
    const teks = konfirm().querySelector("h2")!;
    await act(async () => (teks.closest<HTMLElement>("button,[tabindex]")!).focus());
    await klik(teks);
    expect(document.activeElement).toBe(konfirm());
  };

  it.each(dialog)("%s_enter_dan_spasi_sesudah_klik_teks_tidak_mengirim", async (_id, _nama, perintah, buka) => {
    await buka();
    await jeda(300);
    await klikTeks();
    await ketik("Enter");
    await act(async () => void fireEvent.keyDown(konfirm(), { key: " " }));
    await act(async () => void fireEvent.keyUp(konfirm(), { key: " " }));
    expect(tb.dipanggil(perintah)).toEqual([]);
    expect(konfirm()).toBeInTheDocument();
  });

  it.each(dialog)("%s_sesudah_galat_fokus_kembali_ke_batal", async (_id, nama, perintah, buka) => {
    tb.timpa[perintah] = () => {
      throw { kode: "os", pesan: "Windows menolak." };
    };
    await buka();
    await jeda(300);
    await act(async () => tombol(nama).focus());
    await ketik("Enter");
    expect(tb.dipanggil(perintah)).toHaveLength(1);
    // Penghapusan menutup dialognya dan menampilkan galat tersendiri; dua pengosongan tetap terbuka.
    if (perintah === "delete_items") return;
    expect(konfirm()).toHaveTextContent("Windows menolak");
    expect(document.activeElement).toBe(tombol(/Batal/));
    await ketik("Enter");
    expect(tb.dipanggil(perintah)).toHaveLength(1);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("r31a_ru6_dialog_yang_menjadi_usang_memindah_fokus_dari_tombol_merah_ke_batal", async () => {
    const d = driveHidup();
    await tampil();
    await bukaBin();
    await jeda(300);
    await act(async () => tombol("Kosongkan Recycle Bin").focus());
    await d.ganti(bin({ items: 3 }));
    expect(document.activeElement).toBe(tombol(/Batal/));
    await klikTeks();
    await ketik("Enter");
    expect(tb.dipanggil("empty_recycle_bin")).toEqual([]);
  });
});

describe("Isi karantina dibaca dari disk (R-31)", () => {
  const buka = async (o: Partial<IsiOperasi>) => {
    tb.riwayat = [terputus()];
    tb.timpa.operation_contents = () => isiOperasi(2, o);
    await tampil();
    await bukaBaris(/^Kosongkan Karantina/);
  };

  it("r31_tambahan_dari_luar_disebut_dan_bisa_dilihat_di_explorer", async () => {
    tb.timpa.reveal_path = () => null;
    await buka({ berkas: 7, ditambah: 3, ubah_di: "C:\\.lega-karantina\\w\\Contoh" });
    expect(konfirm()).toHaveTextContent("Isi karantina berubah sejak dipindahkan: 3 file ditambahkan atau diganti.");
    expect(konfirm()).toHaveTextContent("7 file di dalamnya");
    await klik(tombol("Buka di Explorer"));
    expect(tb.dipanggil("reveal_path")).toEqual([{ path: "C:\\.lega-karantina\\w\\Contoh" }]);
    expect(tb.dipanggil("empty_quarantine")).toEqual([]);
  });

  it("r31_file_yang_hilang_dan_ukuran_yang_berbeda_disebut", async () => {
    await buka({ hilang: 2 });
    expect(konfirm()).toHaveTextContent("Isi karantina berubah sejak dipindahkan: 2 file sudah tidak ada.");
    cleanup();
    pasang();
    await buka({ ukuran_beda: true });
    expect(konfirm()).toHaveTextContent("Ukuran isi karantina berbeda dari catatan saat dipindahkan.");
  });

  it("r31_ru5_bagian_tak_terbaca_disebut_dan_ukurannya_bukan_nol", async () => {
    await buka({ bytes: 0, berkas: 0, tak_terbaca: ["C:\\Contoh\\terkunci"] });
    expect(konfirm()).toHaveTextContent("ukuran Tidak tersedia");
    expect(konfirm()).toHaveTextContent("Tidak bisa dibaca");
    expect(konfirm()).toHaveTextContent("terkunci");
    cleanup();
    pasang();
    await buka({ tak_terbaca: ["C:\\Contoh\\terkunci"] });
    expect(konfirm()).toHaveTextContent("ukuran minimal 2 GB");
  });

  it("r31_menutup_dialog_selagi_menghitung_membatalkan_penghitungan", async () => {
    tb.riwayat = [terputus()];
    tb.timpa.operation_contents = () => new Promise(() => {});
    tb.timpa.cancel_operation_contents = () => null;
    await tampil();
    await bukaBaris(/^Kosongkan Karantina/);
    expect(tombol("Kosongkan karantina")).toBeDisabled();
    const token = tb.dipanggil("operation_contents")[0].token;
    await klik(tombol(/Batal/));
    expect(tb.dipanggil("cancel_operation_contents")).toEqual([{ token }]);
  });
});

describe("temuan tinjauan", () => {
  it("r34_ringkasan_yang_tersisih_bertahan_melewati_urungkan_kedua", async () => {
    tb.timpa.delete_items = () => campuran(8);
    // Hasil yang perlu dibaca, supaya dialognya masih terbuka saat urungkan kedua.
    tb.timpa.undo = (a) => lapor(["C:\\a"], { op_id: Number(a.op_id), renamed: [{ asal: "C:\\a", pulih: "C:\\a (2)" }] });
    await tampil("peta");
    await hapus(permintaan());
    await act(async () => void urungkan(7));
    await jeda(60);
    await act(async () => void urungkan(6));
    await jeda(60);
    await klik(screen.getByRole("button", { name: /Selesai/ }));
    expect(screen.getByRole("dialog")).toHaveTextContent("Sebagian item tidak dihapus");
  });

  it("r31a_baca_ulang_sebelum_dikirim_meminta_drive_yang_bersangkutan", async () => {
    await tampil();
    await bukaBin();
    const sebelum = tb.dipanggil("refresh_drives").length;
    await setuju("Kosongkan Recycle Bin");
    expect(tb.dipanggil("refresh_drives")[sebelum]).toEqual({ drive: "C:\\" });
  });

  it("r35_lencana_riwayat_memakai_format_angka", async () => {
    tb.riwayat = Array.from({ length: 3000 }, (_, i) => entri(i + 1));
    await tampil();
    expect(within(screen.getByRole("navigation")).getByText("3.000")).toBeInTheDocument();
  });

  it("r31a_ru5_dialog_mengatakan_bila_perubahan_isi_tidak_bisa_diperiksa", async () => {
    const d = driveHidup();
    d.diam(bin({ query_failed: true, size: 0, items: 0 }));
    await tampil();
    await bukaBin();
    expect(konfirm()).toHaveTextContent("Lega tidak bisa memeriksa apakah isinya berubah selagi dialog ini terbuka");
  });

  it("r34_urungkan_dari_toast_lama_tidak_membuang_ringkasan_operasi_yang_lebih_baru", async () => {
    tb.timpa.delete_items = () => campuran(8);
    await tampil("peta");
    await hapus(permintaan());
    expect(screen.getByRole("dialog")).toHaveTextContent("Sebagian item tidak dihapus");
    await act(async () => void urungkan(7));
    await jeda(60);
    expect(screen.getByRole("dialog")).toHaveTextContent("Sebagian item tidak dihapus");
    expect(screen.getByRole("button", { name: "Pindahkan 1 item ke karantina" })).toBeInTheDocument();
    // Toast operasi 8 yang tertunda juga tetap diumumkan.
    await klik(screen.getByRole("button", { name: /Tutup/ }));
    expect(useApp.getState().toasts.map((t) => t.message)).toContain("1 GB dipindahkan ke Recycle Bin");
  });

  it("r34_urungkan_yang_gagal_memuat_ulang_dan_mengakui_sebagian_mungkin_sudah_kembali", async () => {
    tb.timpa.undo = () => {
      throw { kode: "os", pesan: "Windows menolak." };
    };
    await tampil("peta");
    const pindaian = tb.dipanggil("list_scans").length;
    await act(async () => void urungkan(7));
    await jeda(60);
    expect(toastAkhir().message).toBe("Windows menolak. Sebagian item mungkin sudah kembali. Periksa Riwayat.");
    expect(tb.dipanggil("list_scans").length).toBeGreaterThan(pindaian);
  });

  it("ru6_enter_yang_ditahan_tidak_menutup_dialog_hasil", async () => {
    tb.timpa.delete_items = () => campuran(8);
    await tampil("peta");
    await hapus(permintaan());
    const tutup = screen.getByRole("button", { name: /Tutup/ });
    tutup.focus();
    // `false` = bawaan browser (klik tombol) dicegah.
    expect(fireEvent.keyDown(tutup, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(tutup, { key: "Enter" })).toBe(true);
  });

  it("r32_karantina_yang_gagal_tidak_disebut_penghapusan", async () => {
    tb.timpa.delete_items = () => campuran(8);
    tb.timpa.quarantine_items = () => {
      throw { kode: "gagal", pesan: "Perintah berhenti." };
    };
    await tampil("peta");
    await hapus(permintaan());
    await act(async () => karantinakan(["C:\\b"]));
    await jeda(60);
    expect(screen.getByRole("dialog")).toHaveTextContent("Karantina berhenti");
    expect(screen.getByRole("dialog").textContent).not.toContain("Penghapusan");
  });

  it("r35_ctrl_z_menemukan_operasi_di_luar_100_entri_pertama", async () => {
    tb.riwayat = Array.from({ length: 230 }, (_, i) => entri(230 - i, { status: "diurungkan", bisa_diurungkan: i === 215 }));
    await tampil("peta");
    await act(async () => void mintaUrungTerakhir());
    await jeda(60);
    expect(useAksi.getState().tampil).toMatchObject({ jenis: "konfirmasi_urung", baris: { id: 15 } });
  });

  it("r30_ru5_toast_memformat_jumlah_dan_menandai_ukuran_minimal", () => {
    notify.dipindahkan({ bytes: GB, items: 1234, tidakLengkap: true, onUndo: () => {} });
    expect(toastAkhir()).toMatchObject({ message: "Minimal 1 GB dipindahkan ke Recycle Bin", detail: "1.234 item" });
    notify.dipindahkan({ bytes: null, items: 1234, onUndo: () => {} });
    expect(toastAkhir().message).toBe("1.234 item dipindahkan ke Recycle Bin");
  });

  it("r17_r28_dialog_tidak_pernah_menjanjikan_satu_salinan_sambil_memperingatkan_tidak_ada_yang_tersisa", async () => {
    await tampil("peta");
    await act(async () => mintaHapus(permintaan({ catatan: "Satu salinan di setiap grup tetap disimpan.", peringatan: ["Semua salinan ikut terhapus, jadi tidak ada salinan yang tersisa."] })));
    expect(konfirm()).toHaveTextContent("tidak ada salinan yang tersisa");
    expect(konfirm().textContent).not.toContain("tetap disimpan");
  });

  it("r30_toast_di_riwayat_diberi_ruang_supaya_tidak_menutupi_baris_terakhir", async () => {
    tb.riwayat = [entri(1)];
    await tampil();
    const layar = screen.getByRole("heading", { name: "Riwayat" }).closest("section")!;
    expect(layar.className).not.toContain("pb-22");
    await act(async () => void useApp.getState().pushToast({ message: "Contoh" }));
    expect(layar.className).toContain("pb-22");
    expect(document.querySelector("[data-toast-host]")!.className).toContain("bottom-4");
  });
});
