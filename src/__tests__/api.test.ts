import { afterEach, describe, expect, it, vi } from "vitest";
import { clearMocks, mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { api, createJobTracker, fileSrc, inlineToBlobUrl, LegaError, on, toAppError } from "../lib/api";

afterEach(() => {
  clearMocks();
  vi.restoreAllMocks();
});

describe("api", () => {
  it("api_perintah_memakai_nama_snake_case_dan_argumen_apa_adanya", async () => {
    const dicatat: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      dicatat.push([cmd, args]);
      return cmd === "start_scan" ? { id: 7 } : [];
    });
    await api.listDrives();
    await api.refreshDrives();
    expect(await api.startScan({ path: "D:\\" })).toEqual({ id: 7 });
    await api.viewChildren({ root: "D:\\", node: null, sort: "size", desc: true });
    await api.topFiles({ min_size: 104_857_600, kind: "video", limit: 500 });
    await api.deleteItems({ paths: ["D:\\a b\\é.txt"] });
    await api.emptyRecycleBin({ drive: "D:\\", volume: "v", bytes: 1, items: 1 });
    expect(dicatat.map(([c]) => c)).toEqual(["list_drives", "refresh_drives", "start_scan", "view_children", "top_files", "delete_items", "empty_recycle_bin"]);
    expect(dicatat[2][1]).toEqual({ path: "D:\\" });
    expect(dicatat[3][1]).toEqual({ root: "D:\\", node: null, sort: "size", desc: true });
    expect(dicatat[5][1]).toEqual({ paths: ["D:\\a b\\é.txt"] });
  });

  it("api_semua_perintah_kontrak_punya_pembungkus", () => {
    const kontrak = [
      "listDrives", "refreshDrives", "startScan", "cancelScan", "listScans", "viewChildren", "unreadableList", "topFiles", "startDupes", "pauseDupes",
      "cancelDupes", "dupGroups", "deleteDuplicates", "search", "startArchiveSearch", "cancelArchiveSearch", "planMove", "moveItems",
      "cancelMove", "recentDestinations", "pickFolder", "deleteItems", "quarantineItems", "emptyRecycleBin", "emptyQuarantine", "operationContents", "cancelOperationContents", "history",
      "historyItems", "undo", "preview", "openPath", "revealPath", "appStatus",
    ];
    expect(Object.keys(api).sort()).toEqual([...kontrak].sort());
  });

  it("api_galat_perintah_menjadi_kode_dan_pesan_bertipe", async () => {
    mockIPC(() => {
      throw { kode: "terlindungi", pesan: "Area terlindungi." };
    });
    const galat = await api.deleteItems({ paths: ["C:\\Windows"] }).catch((e) => e);
    expect(galat).toBeInstanceOf(LegaError);
    expect(galat.kode).toBe("terlindungi");
    expect(galat.pesan).toBe("Area terlindungi.");
    expect(galat.message).toBe("Area terlindungi.");
  });

  it("api_toAppError_menormalkan_bentuk_galat_lain", () => {
    expect(toAppError("rusak")).toEqual({ kode: "gagal", pesan: "rusak" });
    expect(toAppError(new Error("x"))).toEqual({ kode: "gagal", pesan: "x" });
    expect(toAppError({ kode: "os", pesan: "y" })).toEqual({ kode: "os", pesan: "y" });
    expect(toAppError({ kode: 5 })).toMatchObject({ kode: "gagal" });
    expect(toAppError(undefined).pesan).toMatch(/Tidak tersedia|kesalahan/i);
  });

  it("api_event_diterima_dan_berhenti_setelah_dilepas_walau_dilepas_sebelum_siap", async () => {
    mockIPC(() => null, { shouldMockEvents: true });
    const a = vi.fn();
    const b = vi.fn();
    const lepasA = on("scan://progress", a);
    const lepasB = on("scan://progress", b);
    lepasB(); // dilepas sebelum pendaftaran selesai
    await new Promise((r) => setTimeout(r, 0));
    await emit("scan://progress", { id: 1, files: 3, bytes: 9, current: "D:\\x", elapsed_ms: 5 });
    expect(a).toHaveBeenCalledTimes(1);
    expect(a.mock.calls[0][0]).toMatchObject({ id: 1, files: 3 });
    expect(b).not.toHaveBeenCalled();
    lepasA();
    await emit("scan://progress", { id: 1, files: 4, bytes: 9, current: "", elapsed_ms: 6 });
    expect(a).toHaveBeenCalledTimes(1);
  });

  it("api_pelacak_pekerjaan_mengabaikan_id_lama_dan_menampung_event_yang_datang_lebih_dulu", async () => {
    const terima: number[] = [];
    const t = createJobTracker<{ id: number; n: number }>((e) => terima.push(e.n));
    t.feed({ id: 1, n: 1 }); // tak ada pekerjaan: diabaikan
    let selesai: (v: { id: number }) => void = () => {};
    const mulai = t.begin(new Promise<{ id: number }>((r) => (selesai = r)));
    t.feed({ id: 2, n: 2 }); // datang sebelum `start_*` kembali: ditampung
    t.feed({ id: 1, n: 99 }); // sisa pekerjaan lama
    selesai({ id: 2 });
    expect(await mulai).toBe(2);
    expect(terima).toEqual([2]); // hanya milik id 2; yang lama terbuang
    t.feed({ id: 2, n: 3 });
    t.feed({ id: 1, n: 100 });
    t.feed({ id: 3, n: 101 }); // id lain yang bukan pekerjaan ini
    expect(terima).toEqual([2, 3]);
    expect(t.isCurrent(2)).toBe(true);
    expect(t.isCurrent(1)).toBe(false);
    t.reset();
    t.feed({ id: 2, n: 4 });
    expect(terima).toEqual([2, 3]);
  });

  it("api_pelacak_pekerjaan_gagal_mulai_membersihkan_antrean", async () => {
    const terima: number[] = [];
    const t = createJobTracker<{ id: number }>((e) => terima.push(e.id));
    const p = t.begin(Promise.reject({ kode: "pindai_berjalan", pesan: "Sedang memindai." }));
    t.feed({ id: 5 });
    await expect(p).rejects.toMatchObject({ kode: "pindai_berjalan" });
    t.feed({ id: 5 });
    expect(terima).toEqual([]);
  });

  it("api_foto_pdf_video_audio_dimuat_lewat_skema_lega", () => {
    mockConvertFileSrc("windows");
    const u = fileSrc("D:\\Foto Liburan 📷\\é.jpg");
    expect(u).toMatch(/^http:\/\/lega\.localhost\//);
    expect(u).toContain(encodeURIComponent("D:\\Foto Liburan 📷\\é.jpg"));
  });

  it("api_isi_arsip_inline_jadi_blob_url_yang_dicabut_setelah_dipakai", async () => {
    const dibuat: Blob[] = [];
    const dicabut: string[] = [];
    (URL as unknown as { createObjectURL: unknown }).createObjectURL = vi.fn((b: Blob) => {
      dibuat.push(b);
      return "blob:lega-uji-1";
    });
    (URL as unknown as { revokeObjectURL: unknown }).revokeObjectURL = vi.fn((u: string) => void dicabut.push(u));
    const b64 = btoa(String.fromCharCode(0x89, 0x50, 0x4e, 0x47, 1, 2, 3));
    const h = inlineToBlobUrl({ kind: "Inline", jenis: "gambar", mime: "image/png", data: b64, exif: null });
    expect(h.url).toBe("blob:lega-uji-1");
    expect(dibuat[0].type).toBe("image/png");
    expect(dibuat[0].size).toBe(7);
    expect(new Uint8Array(await dibuat[0].arrayBuffer())[0]).toBe(0x89);
    h.revoke();
    h.revoke(); // aman dipanggil dua kali
    expect(dicabut).toEqual(["blob:lega-uji-1"]);
  });
});
