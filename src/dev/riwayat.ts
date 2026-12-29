/**
 * Backend tiruan untuk hapus, karantina, Riwayat, urungkan, dan kosongkan: meniru aturan backend (satu operasi pada
 * satu waktu, area terlindungi menolak seluruh permintaan, riwayat ditulis lebih dulu) di memori. Tidak ada berkas
 * yang disentuh.
 *
 *   ?riwayat=kosong|gagal|banyak     (?riwayat=mati diurus app_status)
 *   ?hapus=tolak|tanparecycle|campuran|lama|gagal   jawaban hapus
 *   ?urung=sebagian|lama             jawaban urungkan
 *   ?kosongkan=takterukur|gagal      jawaban pengosongan
 */
import type { HistoryRow, OpItem, OpReport } from "../lib/types";
import { historySample, longPath, opSample } from "./data";

const galat = (kode: string, pesan: string) => ({ kode, pesan });
const tidur = (ms: number) => new Promise((r) => setTimeout(r, ms));
const MB = 1024 ** 2;

export function mockRiwayat(params: URLSearchParams) {
  const cara = params.get("riwayat");
  const hapus = params.get("hapus");
  let entri: HistoryRow[] =
    cara === "kosong"
      ? []
      : cara === "banyak"
        ? Array.from({ length: 3000 }, (_, i) => ({ ...historySample()[i % 4], id: 3000 - i, time: 1_797_390_000 - i * 900 }))
        : [
            { id: 5, time: 1_797_390_000, jenis: "karantina", tujuan: "E:\\.lega-karantina", status: "tidak_selesai", alasan: null, size: 300 * MB, item_total: 4, item_ok: 2, bisa_diurungkan: true, bisa_dikosongkan: true, sampel: [opSample(8), opSample(9)] },
            ...historySample(),
          ];
  let berjalan = false;

  async function operasi<T>(f: () => Promise<T>): Promise<T> {
    if (berjalan) throw galat("operasi_berjalan", "Operasi lain sedang berjalan.");
    berjalan = true;
    try {
      return await f();
    } finally {
      berjalan = false;
    }
  }

  const kosong = (o: Partial<OpReport> = {}): OpReport => ({ op_id: 0, done: [], skipped: [], bytes: 0, renamed: [], journal_error: null, dibatalkan: false, perlu_pindai_ulang: [], pohon_dibuang: [], ...o });

  function catat(paths: string[], jenis: "recycle" | "karantina"): OpReport {
    if (paths.length === 0) return kosong();
    const id = entri.reduce((m, e) => Math.max(m, e.id), 0) + 1;
    const done: OpItem[] = paths.map((from, i) => ({ from, to: jenis === "recycle" ? `$R${id}${i}` : `C:\\.lega-karantina\\contoh\\${i}`, size: (i + 1) * 340 * MB, ok: true, error: null, dipulihkan: null }));
    const bytes = done.reduce((n, d) => n + d.size, 0);
    entri = [{ id, time: Math.floor(Date.now() / 1000), jenis, tujuan: jenis === "karantina" ? "C:\\.lega-karantina" : null, status: "selesai", alasan: null, size: bytes, item_total: done.length, item_ok: done.length, bisa_diurungkan: true, bisa_dikosongkan: jenis === "karantina", sampel: done.slice(0, 5) }, ...entri];
    return kosong({ op_id: id, done, bytes });
  }

  async function hapusItem(paths: string[], karantina: boolean): Promise<OpReport> {
    if (paths.some((p) => /\\windows(\\|$)|sistem contoh/i.test(p))) throw galat("terlindungi", "Area terlindungi: item ini tidak bisa dihapus atau dipindahkan.");
    return operasi(async () => {
      await tidur(hapus === "lama" ? 600_000 : 500);
      if (hapus === "gagal") throw galat("gagal", "Perintah berhenti tak terduga.");
      if (karantina) return catat(paths, "karantina");
      const tolak = (p: string) => ({ path: p, kode: "terlalu_besar" as const, pesan: "Terlalu besar untuk Recycle Bin" });
      if (hapus === "tolak") return kosong({ skipped: paths.map(tolak) });
      if (hapus === "tanparecycle") return kosong({ skipped: paths.map((p) => tolak(`E:${p.slice(2)}`)) });
      if (hapus === "campuran")
        return {
          ...catat(paths.slice(0, 1), "recycle"),
          skipped: [tolak("C:\\Contoh\\Video Mentah\\rekaman besar.mp4"), { path: longPath("C:\\", 3), kode: "dipakai", pesan: "Sedang dipakai aplikasi lain." }],
          perlu_pindai_ulang: ["C:\\"],
        };
      return catat(paths, "recycle");
    });
  }

  return {
    async tangani(cmd: string, a: Record<string, unknown>): Promise<unknown> {
      switch (cmd) {
        case "delete_items":
          return hapusItem(a.paths as string[], false);
        case "quarantine_items":
          return hapusItem(a.paths as string[], true);
        case "delete_duplicates":
          return hapusItem((a.selections as { keep: string }[]).map((s) => `${s.keep} (salinan)`), false);
        case "history": {
          if (cara === "gagal") throw galat("riwayat_tidak_terbaca", "Riwayat tidak terbaca (kode 5)");
          const offset = Number(a.offset ?? 0);
          return { total: entri.length, items: entri.slice(offset, offset + Number(a.limit ?? 100)) };
        }
        case "history_items": {
          const e = entri.find((x) => x.id === a.op_id);
          if (!e) throw galat("entri_tidak_ada", "Entri riwayat tidak ditemukan");
          return { total: e.item_total, items: Array.from({ length: Math.min(e.item_total, Number(a.limit ?? 100)) }, (_, i) => e.sampel[i] ?? opSample(i, i % 5 !== 4)) };
        }
        case "operation_contents": {
          const e = entri.find((x) => x.id === a.op_id);
          if (!e) throw galat("entri_tidak_ada", "Entri riwayat tidak ditemukan");
          // Karantina yang terputus: hanya yang sempat dipindah, seperti backend.
          const jumlah = e.jenis === "karantina" && e.status === "tidak_selesai" ? e.item_ok : e.item_total;
          // `?isi=berubah`, atau karantina yang selesai: contoh isi yang ditambahi dari luar.
          const berubah = params.get("isi") === "berubah";
          const ditambah = e.jenis === "karantina" && (berubah || e.status === "selesai") ? 3 : 0;
          const ubah_di = ditambah ? "C:\\.lega-karantina\\20261215-100000\\Contoh\\Aplikasi Portabel" : null;
          return { jumlah, berkas: jumlah + ditambah, bytes: e.size, sampel: e.sampel.slice(0, jumlah), sidik: `${e.id}-${jumlah}`, tak_terbaca: berubah ? ["C:\\.lega-karantina\\20261215-100000\\Contoh\\Aplikasi Portabel\\terkunci"] : [], ditambah, hilang: 0, ubah_di, ukuran_beda: false };
        }
        case "undo":
          return operasi(async () => {
            const e = entri.find((x) => x.id === a.op_id);
            if (!e || !e.bisa_diurungkan) throw galat("tidak_bisa_diurungkan", "Entri ini tidak bisa diurungkan.");
            await tidur(params.get("urung") === "lama" ? 600_000 : 500);
            entri = entri.map((x) => (x.id === e.id ? { ...x, status: "diurungkan", bisa_diurungkan: false, bisa_dikosongkan: false } : x));
            const done = e.sampel.map((s) => ({ ...s, ok: true, error: null }));
            if (params.get("urung") !== "sebagian") return kosong({ op_id: e.id, done, bytes: e.size });
            return kosong({
              op_id: e.id,
              done,
              renamed: [{ asal: done[0]?.from ?? "C:\\Contoh\\a.txt", pulih: `${done[0]?.from ?? "C:\\Contoh\\a.txt"} (2)` }],
              skipped: [{ path: "C:\\Contoh\\Unduhan\\sudah hilang.txt", kode: "gagal", pesan: "Recycle Bin sudah dikosongkan" }],
            });
          });
        case "empty_recycle_bin":
        case "empty_quarantine":
          return operasi(async () => {
            await tidur(400);
            if (params.get("kosongkan") === "gagal") throw galat("gagal", "Recycle Bin gagal dikosongkan (kode 0x80070005).");
            entri = entri.map((x) =>
              (cmd === "empty_quarantine" ? x.id === a.op_id : x.jenis === "recycle") && x.bisa_diurungkan
                ? { ...x, status: "tidak_bisa_diurungkan", alasan: cmd === "empty_quarantine" ? "Karantina sudah dikosongkan" : "Recycle Bin sudah dikosongkan", bisa_diurungkan: false, bisa_dikosongkan: false }
                : x,
            );
            return params.get("kosongkan") === "takterukur"
              ? { freed: null, bytes: 1_181_116_006, peringatan: "Ruang kosong drive tidak bisa diukur ulang." }
              : { freed: Math.round(2.4 * 1024 ** 3), bytes: Math.round(2.3 * 1024 ** 3), peringatan: null };
          });
        default:
          throw galat("gagal", `Perintah belum ada di mock: ${cmd}`);
      }
    },
    entri: () => entri,
  };
}
