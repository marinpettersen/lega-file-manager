import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { Preview, resetPratinjau } from "../components/Preview";
import { jeda, pasang, tb, tunda, MB } from "../test/dup";
import type { Preview as Isi, PreviewResult } from "../lib/types";

const hasil = (preview: Isi, o: Partial<PreviewResult> = {}): PreviewResult => ({ preview, ukuran: 3 * MB, mtime: 1_790_000_000, jenis: "dokumen", ...o });
const jawab = (preview: Isi) => (tb.timpa.preview = () => hasil(preview));

const P = "C:\\Contoh\\Folder\\berkas.bin";
const gambarCtx = { drawImage: vi.fn() };
let buat: ReturnType<typeof vi.fn>;
let cabut: ReturnType<typeof vi.fn>;
let jedaMedia: ReturnType<typeof vi.fn>;

beforeEach(() => {
  pasang();
  resetPratinjau();
  gambarCtx.drawImage.mockClear();
  buat = vi.fn(() => "blob:uji-1");
  cabut = vi.fn();
  jedaMedia = vi.fn();
  URL.createObjectURL = buat as unknown as typeof URL.createObjectURL;
  URL.revokeObjectURL = cabut as unknown as typeof URL.revokeObjectURL;
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(gambarCtx as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(jedaMedia as unknown as () => void);
  vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
  clearMocks();
});

async function tampil(el: React.ReactElement) {
  const r = render(el);
  await jeda(0);
  return r;
}
const q = (s: string) => document.querySelector(s);

describe("r37 setiap jenis pratinjau", () => {
  it("r37_gambar_dimuat_lewat_skema_lega_lalu_diperkecil_di_kanvas", async () => {
    jawab({ kind: "Gambar", path: P, exif: null });
    await tampil(<Preview path={P} />);
    const img = q("img")!;
    expect(img.getAttribute("src")).toContain("lega.localhost");
    expect(img).not.toHaveAttribute("crossorigin");
    Object.defineProperty(img, "naturalWidth", { value: 8000 });
    Object.defineProperty(img, "naturalHeight", { value: 6000 });
    await act(async () => void fireEvent.load(img));
    await jeda(0);
    const kanvas = q("canvas") as HTMLCanvasElement;
    expect(kanvas.width).toBeLessThanOrEqual(1024);
    expect(kanvas.width / kanvas.height).toBeCloseTo(4 / 3, 1);
    expect(gambarCtx.drawImage).toHaveBeenCalledTimes(1);
    expect(q("img")).toBeNull();
  });

  it("r36_gambar_yang_gagal_dimuat_menampilkan_keterangan", async () => {
    jawab({ kind: "Gambar", path: P, exif: null });
    await tampil(<Preview path={P} />);
    await act(async () => void fireEvent.error(q("img")!));
    expect(q("img")).toBeNull();
    expect(screen.getByText(/Gambar tidak bisa dimuat/)).toBeInTheDocument();
  });

  it("r36_paling_banyak_dua_foto_dimuat_sekaligus", async () => {
    tb.timpa.preview = (a) => hasil({ kind: "Gambar", path: String(a.path), exif: null });
    await tampil(
      <>
        {[1, 2, 3, 4].map((i) => (
          <Preview key={i} path={`C:\\Contoh\\${i}.jpg`} mode="kartu" />
        ))}
      </>,
    );
    await jeda(0);
    expect(document.querySelectorAll("img")).toHaveLength(2);
    await act(async () => void fireEvent.error(document.querySelector("img")!));
    await jeda(0);
    expect(document.querySelectorAll("img")).toHaveLength(2); // yang ketiga mengambil tempatnya
    expect(tb.dipanggil("preview")).toHaveLength(4);
  });

  it("r37_teks_disorot_menurut_ranges_utf16_dan_tidak_pernah_dirender_sebagai_html", async () => {
    const isi = '📚 Zéta <img src=x onerror=alert(1)> zeta';
    jawab({ kind: "Teks", content: isi, truncated: true, hits: 2, ranges: [[3, 7], [isi.length - 4, isi.length]] });
    await tampil(<Preview path={P} kw="zeta" />);
    expect(tb.dipanggil("preview")).toEqual([{ path: P, kw: "zeta" }]);
    expect(Array.from(document.querySelectorAll("mark"), (m) => m.textContent)).toEqual(["Zéta", "zeta"]);
    const pre = q("pre")!;
    expect(pre.textContent).toBe(isi);
    expect(pre.className).toContain("font-mono");
    expect(q("img")).toBeNull();
    expect(document.body.textContent).toContain("2 kemunculan kata kunci");
    expect(screen.getByText(/Hanya bagian awal/)).toBeInTheDocument();
  });

  it("ac20_docx_menampilkan_paragraf_dan_menyorot_kata_kunci", async () => {
    jawab({ kind: "Docx", paragraphs: ["Laporan Zéta", "Ringkasan zeta."], hits: 2, ranges: [[[8, 12]], [[10, 14]]], truncated: false });
    await tampil(<Preview path={P} kw="zeta" />);
    expect(Array.from(document.querySelectorAll("p[data-paragraf]"), (p) => p.textContent)).toEqual(["Laporan Zéta", "Ringkasan zeta."]);
    expect(Array.from(document.querySelectorAll("mark"), (m) => m.textContent)).toEqual(["Zéta", "zeta"]);
  });

  it("r37_sheet_menjadi_tabel", async () => {
    jawab({ kind: "Sheet", rows: [["a", "b"], ["<b>x</b>", ""]], truncated: true });
    await tampil(<Preview path={P} />);
    expect(screen.getByRole("table")).toBeInTheDocument();
    expect(screen.getAllByRole("cell").map((c) => c.textContent)).toEqual(["a", "b", "<b>x</b>", ""]);
    expect(screen.getByText(/Hanya sebagian baris/)).toBeInTheDocument();
  });

  it("r37_pdf_memakai_iframe_lewat_skema_lega", async () => {
    jawab({ kind: "Pdf", path: P });
    await tampil(<Preview path={P} />);
    const f = q("iframe")!;
    expect(f.getAttribute("src")).toContain("lega.localhost");
    expect(f).toHaveAttribute("title", "Pratinjau PDF berkas.bin");
    expect(f).not.toHaveAttribute("sandbox");
  });

  it.each([
    ["C:\\Contoh\\klip.mp4", "video"],
    ["C:\\Contoh\\lagu.mp3", "audio"],
  ])("r37_media_%s_dengan_kontrol_tanpa_putar_otomatis_dan_dilepas", async (path, tag) => {
    jawab({ kind: "Media", path });
    const r = await tampil(<Preview path={path} />);
    const m = q(tag) as HTMLMediaElement;
    expect(m.getAttribute("src")).toContain("lega.localhost");
    expect(m).toHaveAttribute("controls");
    expect(m).not.toHaveAttribute("autoplay");
    expect(m).not.toHaveAttribute("crossorigin");
    r.unmount();
    expect(jedaMedia).toHaveBeenCalled();
    expect(m.hasAttribute("src")).toBe(false);
  });

  it("r36_media_yang_gagal_diputar_menampilkan_keterangan", async () => {
    jawab({ kind: "Media", path: "C:\\Contoh\\klip.mp4" });
    await tampil(<Preview path={"C:\\Contoh\\klip.mp4"} />);
    await act(async () => void fireEvent.error(q("video")!));
    expect(q("video")).toBeNull();
    expect(screen.getByText(/tidak bisa diputar/i)).toBeInTheDocument();
  });

  it.each([
    ["gambar", "image/png", "img"],
    ["pdf", "application/pdf", "iframe"],
    ["video", "video/mp4", "video"],
    ["audio", "audio/mpeg", "audio"],
  ] as const)("r37_isi_arsip_%s_lewat_blob_url_yang_dicabut", async (jenis, mime, tag) => {
    jawab({ kind: "Inline", jenis, mime, data: btoa("data-sintetis"), exif: null });
    const r = await tampil(<Preview path={P} entry={`x/isi.${jenis}`} />);
    expect(tb.dipanggil("preview")).toEqual([{ path: P, entry: `x/isi.${jenis}` }]);
    expect(q(tag)!.getAttribute("src")).toBe("blob:uji-1");
    expect((buat.mock.calls[0][0] as Blob).type).toBe(mime);
    expect(cabut).not.toHaveBeenCalled();
    r.unmount();
    expect(cabut).toHaveBeenCalledWith("blob:uji-1");
  });

  it("r37_daftar_arsip_divirtualisasi_dan_entri_bisa_dipilih", async () => {
    const entries = Array.from({ length: 5000 }, (_, i) => ({ path: `dalam/berkas-${i}.txt`, size: 1200, is_dir: false }));
    jawab({ kind: "Arsip", listing: { status: "Ok", total: 12_000, entries }, truncated: true });
    const pilih = vi.fn();
    await tampil(<Preview path={P} onPilihEntri={pilih} />);
    expect(document.body.textContent).toContain("12.000 item di dalam arsip, menampilkan 5.000 pertama");
    expect(screen.getAllByRole("listitem").length).toBeLessThan(40);
    fireEvent.click(screen.getByRole("button", { name: /berkas-0\.txt/ }));
    expect(pilih).toHaveBeenCalledWith("dalam/berkas-0.txt");
  });

  it.each([
    ["TerlaluBesar", /terlalu besar/i],
    ["Terkunci", /Terkunci/],
    ["Rusak", /Rusak/],
    ["TidakDidukung", /tidak didukung/i],
    ["HanyaOnline", /hanya tersimpan online/i],
    ["TidakBisaDibuka", /Tidak bisa dibuka/],
  ] as const)("r37_status_arsip_%s_dijelaskan", async (status, kata) => {
    jawab({ kind: "Arsip", listing: { status, total: 0, entries: [] }, truncated: false });
    await tampil(<Preview path={P} />);
    expect(screen.getByText(kata)).toBeInTheDocument();
    expect(screen.queryByText(/0 item/)).toBeNull();
  });

  it("r37_thumbnail_dari_base64", async () => {
    jawab({ kind: "Thumbnail", png: "aGFsbw==" });
    await tampil(<Preview path={P} />);
    expect(q("img")!.getAttribute("src")).toBe("data:image/png;base64,aGFsbw==");
  });

  it("r36_meta_menampilkan_alasan_dan_metadata", async () => {
    tb.timpa.preview = () => hasil({ kind: "Meta", note: "Pratinjau dihentikan: melewati batas waktu 2 detik" }, { mtime: null });
    await tampil(<Preview path={P} />);
    const t = document.body.textContent!;
    expect(t).toContain("melewati batas waktu 2 detik");
    expect(t).toContain("3 MB");
    expect(t).toContain("Dokumen");
    expect(t).toMatch(/Diubah\s*Tidak tersedia/);
  });
});

describe("r36 memuat, galat, dan waktu", () => {
  it("r36_memuat_lalu_galat_dengan_coba_lagi", async () => {
    const t = tunda<PreviewResult>();
    tb.timpa.preview = () => t.janji;
    await tampil(<Preview path={P} />);
    expect(screen.getByRole("status").textContent).toContain("Memuat pratinjau");
    await act(async () => t.gagal({ kode: "path_tidak_dipindai", pesan: "File ini tidak ada di hasil pindaian." }));
    expect(screen.getByRole("alert").textContent).toContain("tidak ada di hasil pindaian");
    jawab({ kind: "Meta", note: "Sudah bisa" });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Coba lagi" })));
    await jeda(0);
    expect(screen.getByText("Sudah bisa")).toBeInTheDocument();
  });

  it("r36_pratinjau_lambat_diberi_keterangan_tidak_menahan_yang_lain_dan_tetap_diterima", async () => {
    vi.useFakeTimers();
    const lama = [tunda<PreviewResult>(), tunda<PreviewResult>()];
    let n = 0;
    tb.timpa.preview = () => (n < 2 ? lama[n++].janji : hasil({ kind: "Meta", note: "yang ketiga" }));
    render(
      <>
        <Preview path={"C:\\a"} />
        <Preview path={"C:\\b"} />
        <Preview path={"C:\\c"} />
      </>,
    );
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(tb.dipanggil("preview")).toHaveLength(2);
    await act(() => vi.advanceTimersByTimeAsync(10_000));
    expect(screen.getAllByText(/belum selesai/)).toHaveLength(2);
    expect(screen.getByText("yang ketiga")).toBeInTheDocument();
    await act(async () => lama[0].selesai(hasil({ kind: "Meta", note: "akhirnya" })));
    expect(screen.getByText("akhirnya")).toBeInTheDocument();
  });

  it("r36_jawaban_yang_terlambat_tidak_muncul_di_bawah_file_lain", async () => {
    const t = tunda<PreviewResult>();
    tb.timpa.preview = (a) => (a.path === "C:\\a" ? t.janji : hasil({ kind: "Meta", note: "milik b" }));
    const r = await tampil(<Preview path={"C:\\a"} />);
    r.rerender(<Preview path={"C:\\b"} />);
    await jeda(0);
    await act(async () => t.selesai(hasil({ kind: "Meta", note: "milik a" })));
    expect(tb.dipanggil("preview").map((a) => a.path)).toEqual(["C:\\a", "C:\\b"]);
    expect(screen.queryByText("milik a")).toBeNull();
    expect(screen.getByText("milik b")).toBeInTheDocument();
  });

  it("r36_yang_dilepas_sebelum_gilirannya_tidak_pernah_diminta", async () => {
    const t = tunda<PreviewResult>();
    tb.timpa.preview = () => t.janji;
    const r = await tampil(
      <>
        <Preview path={"C:\\a"} />
        <Preview path={"C:\\b"} />
        <Preview path={"C:\\c"} />
      </>,
    );
    r.unmount();
    await act(async () => t.selesai(hasil({ kind: "Meta", note: "x" })));
    await jeda(0);
    expect(tb.dipanggil("preview")).toHaveLength(2);
  });
});
