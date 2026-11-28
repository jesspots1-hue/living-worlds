import { describe, expect, it } from "vitest";
import { demoWorld } from "./demo";
import { isWorldView, tileAt } from "./types";

describe("demoWorld", () => {
  it("is deterministic per seed and has the snapshot shape", () => {
    const t = new Date(2026, 5, 1, 12, 0);
    expect(demoWorld(20, 3, t)).toEqual(demoWorld(20, 3, t));
    expect(demoWorld(20, 3)).not.toEqual(demoWorld(20, 4));
    expect(isWorldView(demoWorld())).toBe(true);
    expect(isWorldView({ size: 2, tiles: [] })).toBe(false);
  });
  it("has a stream that crosses the whole world", () => {
    const w = demoWorld(26, 1);
    for (let col = 0; col < w.size; col++) {
      let water = 0;
      for (let row = 0; row < w.size; row++) if (tileAt(w, col, row) === "water") water++;
      expect(water).toBeGreaterThan(0);
    }
  });
  it("never puts trees or props on water", () => {
    const w = demoWorld(26, 1);
    expect(w.trees.length).toBeGreaterThan(40);
    for (const o of [...w.trees, ...w.props]) expect(tileAt(w, o.col, o.row)).toBe("grass");
  });
  it("keeps the middle more open than the edges", () => {
    const w = demoWorld(26, 1);
    const inner = w.trees.filter((t) => Math.abs(t.col - 12.5) < 6 && Math.abs(t.row - 12.5) < 6).length;
    expect(inner / w.trees.length).toBeLessThan(0.3);
  });
});
