import { describe, expect, it } from "vitest";
import { bytesOrNA, countOrNA, formatBytes, formatClock, formatCount, formatPct, midTruncate, NA, relTime, relTimeOrNA } from "../lib/format";

// Waktu lokal supaya hasilnya tidak bergantung zona waktu mesin.
const t = (y: number, m: number, d: number, h = 12) => new Date(y, m - 1, d, h, 0, 0).getTime() / 1000;

describe("format", () => {
  it("ru2_ac21_format_angka_dan_path", () => {
    expect(formatBytes(65712999219)).toBe("61,2 GB");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1,5 KB");
    // Ukuran bulat tanpa ",0" (SPEC R-U2, disetujui pemilik).
    expect(formatBytes(270 * 1024 ** 3)).toBe("270 GB");
    expect(formatBytes(1024 ** 2)).toBe("1 MB");
    expect(formatBytes(1024 ** 2 * 1.04)).toBe("1 MB"); // 1,04 dibulatkan ke 1,0 lalu ditulis 1
    expect(formatBytes(1024 ** 2 * 1.06)).toBe("1,1 MB");
    expect(formatBytes(1024 ** 4 * 2)).toBe("2 TB");
    expect(formatCount(412380)).toBe("412.380");
    expect(formatCount(1204)).toBe("1.204");
    expect(formatCount(7)).toBe("7");
    expect(formatPct(0.43)).toBe("43%");
    expect(formatPct(1)).toBe("100%");

    const p = "D:\\Kantor\\Laporan\\2026\\Triwulan III\\a.xlsx";
    const s = midTruncate(p, 24);
    expect(s.startsWith("D:\\Kan")).toBe(true);
    expect(s.endsWith("\\a.xlsx")).toBe(true);
    expect(s).toContain("…");
    expect(Array.from(s).length).toBeLessThanOrEqual(24);
    expect(midTruncate("D:\\a.txt", 24)).toBe("D:\\a.txt");
  });

  it("ru2_ac21_pembulatan_tidak_menghasilkan_1024_dalam_satuan_lama", () => {
    expect(formatBytes(1024 * 1024 - 1)).toBe("1 MB");
    expect(formatBytes(1023)).toBe("1.023 B");
    expect(formatBytes(1024 ** 3 * 1023.97)).toBe("1 TB");
  });

  it("ru2_ac21_byte_kecil_yang_dibulatkan_ke_1024_naik_ke_kb", () => {
    expect(formatBytes(1023.6)).toBe("1 KB");
    expect(formatBytes(1023.4)).toBe("1.023 B");
    expect(formatBytes(1023.5)).toBe("1 KB");
    expect(formatBytes(1023)).toBe("1.023 B");
  });

  it("ru2_ac21_path_unicode_tidak_terbelah_di_tengah_karakter", () => {
    const p = "D:\\Berkas 📚\\Zéta\\" + "😀".repeat(40) + "\\catatan.txt";
    const s = midTruncate(p, 30);
    // Tidak ada setengah pasangan surrogat.
    expect(s).not.toMatch(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/);
    expect(s.endsWith("\\catatan.txt")).toBe(true);
    expect(Array.from(s).length).toBeLessThanOrEqual(30);
  });

  it("ru2_ac21_waktu_relatif", () => {
    const now = t(2026, 12, 16, 15);
    expect(relTime(t(2026, 12, 16, 1), now)).toBe("Hari ini");
    expect(relTime(t(2026, 12, 15, 23), now)).toBe("Kemarin");
    expect(relTime(t(2026, 12, 13, 9), now)).toBe("3 hari lalu");
    expect(relTime(t(2026, 10, 10, 9), now)).toBe("2 bulan lalu");
    expect(relTime(t(2026, 3, 12, 9), now)).toBe("9 bulan lalu");
    expect(relTime(t(2025, 3, 12, 9), now)).toBe("12 Mar 2025");
    // Jam komputer maju: tanggal di masa depan tidak boleh jadi "-3 hari lalu".
    expect(relTime(t(2026, 12, 19, 9), now)).toBe("19 Des 2026");
  });

  it("ru5_tidak_diketahui_ditulis_tidak_tersedia_bukan_nol", () => {
    expect(NA).toBe("Tidak tersedia");
    expect(bytesOrNA(null)).toBe("Tidak tersedia");
    expect(bytesOrNA(undefined)).toBe("Tidak tersedia");
    expect(bytesOrNA(0)).toBe("0 B"); // 0 yang sungguhan tetap 0
    expect(countOrNA(null)).toBe("Tidak tersedia");
    expect(relTimeOrNA(null, 1)).toBe("Tidak tersedia");
    expect(formatBytes(Number.NaN)).toBe("Tidak tersedia");
  });

  it("ru2_ru5_tepi_relTime_dan_midTruncate", () => {
    const now = t(2026, 12, 16, 15);
    expect(relTime(Number.NaN, now)).toBe("Tidak tersedia");
    expect(relTime(Infinity, now)).toBe("Tidak tersedia");
    expect(relTime(t(2026, 12, 16, 1), Number.NaN)).toBe("Tidak tersedia");
    expect(relTimeOrNA(Number.NaN, now)).toBe("Tidak tersedia");
    // Gabungan emoji (ZWJ), bendera, dan tanda gabung dihitung satu karakter dan tidak terbelah.
    const keluarga = "👨‍👩‍👧‍👦";
    const bendera = "🇮🇩";
    const e = "e\u0301"; // e + tanda aksen
    const p = `D:\\${keluarga.repeat(10)}\\${bendera.repeat(6)}\\${e.repeat(10)}\\akhir.txt`;
    const s = midTruncate(p, 20);
    const seg = Array.from(new Intl.Segmenter("id", { granularity: "grapheme" }).segment(s), (x) => x.segment);
    expect(seg.length).toBeLessThanOrEqual(20);
    expect(s.endsWith("akhir.txt")).toBe(true);
    expect(s.startsWith("D:\\")).toBe(true);
    expect(s).not.toMatch(/\u200d$|^\u200d|\u200d…|…\u200d/); // ZWJ tidak menggantung di sambungan
    for (const g of seg) expect(["…", ...Array.from(g)].length).toBeGreaterThan(0);
    // Setiap keluarga utuh (7 titik kode) atau tidak ada sama sekali.
    const sisaKeluarga = s.replace(new RegExp(keluarga, "gu"), "");
    expect(sisaKeluarga).not.toMatch(/[\u{1F468}\u{1F469}\u{1F467}\u{1F466}]/u);
    const sisaE = s.replace(new RegExp(e, "gu"), "");
    expect(sisaE).not.toMatch(/\u0301/);
    expect(midTruncate("abc", 0)).toBe("…");
    expect(midTruncate("abc", Number.NaN)).toBe("abc");
  });

  it("ru2_formatClock_mm_ss", () => {
    expect(formatClock(65_000)).toBe("1:05");
    expect(formatClock(3_725_000)).toBe("1:02:05");
  });
});
