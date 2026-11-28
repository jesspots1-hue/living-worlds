import { describe, expect, it } from "vitest";
import { demoWorld } from "./demo";
import { tileAt } from "./types";

describe("demoWorld", () => {
  it("is deterministic per seed", () => {
    expect(demoWorld(20, 3)).toEqual(demoWorld(20, 3));
    expect(demoWorld(20, 3)).not.toEqual(demoWorld(20, 4));
  });
  it("has a stream that crosses the whole world", () => {
    const w = demoWorld(26, 1);
    for (let col = 0; col < w.size; col++) {
      let water = 0;
      for (let row = 0; row < w.size; row++) if (tileAt(w, col, row) === "water") water++;
      expect(water).toBeGreaterThan(0);
    }
  });
  it("never puts objects on water and keeps them inside the world", () => {
    const w = demoWorld(26, 1);
    expect(w.objects.length).toBeGreaterThan(50);
    for (const o of w.objects) {
      expect(tileAt(w, o.col, o.row)).toBe("grass");
      expect(Math.abs(o.dx)).toBeLessThanOrEqual(8);
    }
  });
  it("keeps the middle more open than the edges", () => {
    const w = demoWorld(26, 1);
    const trees = w.objects.filter((o) => o.kind === "tree");
    const inner = trees.filter((t) => Math.abs(t.col - 12.5) < 6 && Math.abs(t.row - 12.5) < 6).length;
    expect(inner / trees.length).toBeLessThan(0.3);
  });
});
