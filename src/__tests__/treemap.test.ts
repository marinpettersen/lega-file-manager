import { describe, expect, it } from "vitest";
import { layoutTreemap, tetangga } from "../treemap/layout";

const items = [500, 250, 120, 80, 30, 12, 6, 2].map((size, i) => ({ key: `k${i}`, size }));

describe("layout treemap", () => {
  it("r7_layout_treemap", () => {
    for (const [w, h] of [[800, 300], [616, 144], [300, 500]]) {
      const rect = layoutTreemap(items, w, h);
      expect(rect.map((r) => r.key).sort()).toEqual(items.map((i) => i.key));
      const total = items.reduce((a, i) => a + i.size, 0);
      for (const r of rect) {
        const bagian = items.find((i) => i.key === r.key)!.size / total;
        expect(Math.abs(r.w * r.h - bagian * w * h) / (bagian * w * h)).toBeLessThan(0.01);
        expect(r.x).toBeGreaterThanOrEqual(0);
        expect(r.y).toBeGreaterThanOrEqual(0);
        expect(r.x + r.w).toBeLessThanOrEqual(w + 0.001);
        expect(r.y + r.h).toBeLessThanOrEqual(h + 0.001);
      }
      // Squarified, bukan iris-iris: petak terbesar tidak gepeng.
      const besar = rect.find((r) => r.key === "k0")!;
      expect(Math.max(besar.w / besar.h, besar.h / besar.w)).toBeLessThan(2.5);
    }
  });

  it("r7_ukuran_nol_dan_bidang_kosong_tidak_menghasilkan_petak", () => {
    expect(layoutTreemap([{ key: "a", size: 0 }], 100, 100)).toEqual([]);
    expect(layoutTreemap([], 100, 100)).toEqual([]);
    expect(layoutTreemap(items, 0, 100)).toEqual([]);
    const satu = layoutTreemap([{ key: "a", size: 9 }, { key: "nol", size: 0 }], 100, 50);
    expect(satu).toEqual([{ key: "a", x: 0, y: 0, w: 100, h: 50 }]);
  });

  it("r8_tetangga_memilih_petak_terdekat_searah_panah", () => {
    //  a a b
    //  a a c
    const r = [
      { key: "a", x: 0, y: 0, w: 200, h: 200 },
      { key: "b", x: 200, y: 0, w: 100, h: 100 },
      { key: "c", x: 200, y: 100, w: 100, h: 100 },
    ];
    expect(tetangga(r, "a", "ArrowRight")).toBe("b");
    expect(tetangga(r, "b", "ArrowDown")).toBe("c");
    expect(tetangga(r, "c", "ArrowUp")).toBe("b");
    expect(tetangga(r, "c", "ArrowLeft")).toBe("a");
    expect(tetangga(r, "a", "ArrowLeft")).toBe("a"); // tidak ada: tetap
    expect(tetangga(r, "a", "End")).toBe("c");
    expect(tetangga(r, "c", "Home")).toBe("a");
  });
});
