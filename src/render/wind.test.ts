import { describe, expect, it } from "vitest";
import { windAt } from "./wind";

describe("windAt", () => {
  it("stays bounded", () => {
    for (let t = 0; t < 120; t += 0.37) for (let x = -900; x < 900; x += 113) expect(Math.abs(windAt(t, x))).toBeLessThan(1.5);
  });
  it("is smooth frame to frame", () => {
    for (let t = 0; t < 60; t += 1 / 30) expect(Math.abs(windAt(t + 1 / 30, 200) - windAt(t, 200))).toBeLessThan(0.1);
  });
  it("differs across the world so trees do not move in lockstep", () => {
    expect(windAt(10, -500)).not.toBeCloseTo(windAt(10, 500), 2);
  });
});
