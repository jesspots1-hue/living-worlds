import { describe, expect, it } from "vitest";
import { depthKey, gridToScreen, hash2, TILE_H, TILE_W } from "./iso";

describe("iso", () => {
  it("projects grid axes onto the 2:1 diamond", () => {
    expect(gridToScreen(0, 0)).toEqual({ x: 0, y: 0 });
    expect(gridToScreen(1, 0)).toEqual({ x: TILE_W / 2, y: TILE_H / 2 });
    expect(gridToScreen(0, 1)).toEqual({ x: -TILE_W / 2, y: TILE_H / 2 });
  });
  it("draws nearer tiles later", () => {
    expect(depthKey(2, 2)).toBeGreaterThan(depthKey(1, 2));
    expect(depthKey(0, 5)).toBeGreaterThan(depthKey(4, 0));
  });
  it("hash is deterministic and in range", () => {
    expect(hash2(3, 7)).toBe(hash2(3, 7));
    for (let i = 0; i < 100; i++) {
      const v = hash2(i, i * 3);
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThan(1);
    }
  });
});

import { screenToGrid } from "./iso";

describe("screenToGrid", () => {
  it("inverts the tile-centre projection", () => {
    for (const [c, r] of [[0, 0], [3, 7], [12.5, 4.25]] as const) {
      const p = gridToScreen(c, r);
      const g = screenToGrid(p.x, p.y + TILE_H / 2);
      expect(g.col).toBeCloseTo(c);
      expect(g.row).toBeCloseTo(r);
    }
  });
});

describe("hash2 with seeds from the simulation", () => {
  it("spreads values for a u64-sized seed", () => {
    const seed = 13865528630732681833; // a real seed from a Windows test run
    const values = new Set(Array.from({ length: 40 }, (_, i) => hash2(i, 1, seed).toFixed(4)));
    expect(values.size).toBeGreaterThan(35);
    for (const v of values) expect(Number(v)).toBeGreaterThanOrEqual(0);
  });
});
