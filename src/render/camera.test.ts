import { describe, expect, it } from "vitest";
import { clampCamera, fitCamera, zoomAt } from "./camera";

const world = { x: -800, y: -200, w: 1600, h: 1000 };

describe("camera", () => {
  it("fits and centres the world", () => {
    const c = fitCamera(world, 1920, 1080, 0);
    expect(c.scale).toBeCloseTo(1.08);
    // world centre (0,300) lands on the screen centre
    expect(0 * c.scale + c.x).toBeCloseTo(960);
    expect(300 * c.scale + c.y).toBeCloseTo(540);
  });
  it("zooms around the cursor and respects limits", () => {
    const c = { scale: 1, x: 100, y: 50 };
    const z = zoomAt(c, 2, 400, 300, 0.5, 4);
    // the world point under the cursor stays under the cursor
    expect((400 - c.x) / c.scale).toBeCloseTo((400 - z.x) / z.scale);
    expect(zoomAt(c, 100, 0, 0, 0.5, 4).scale).toBe(4);
    expect(zoomAt(c, 0.01, 0, 0, 0.5, 4).scale).toBe(0.5);
  });
  it("stops panning once the view centre leaves the world", () => {
    const far = { scale: 1, x: 99999, y: 0 };
    const c = clampCamera(far, world, 800, 600);
    expect((400 - c.x) / c.scale).toBe(world.x);
  });
});
