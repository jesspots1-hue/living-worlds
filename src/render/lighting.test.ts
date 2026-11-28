import { describe, expect, it } from "vitest";
import { daylightAt, lightingAt } from "./lighting";

const at = (h: number, m = 0) => new Date(2026, 5, 1, h, m);

describe("daylightAt", () => {
  it("is day at noon and night at 2am", () => {
    expect(daylightAt(at(12)).sun).toBe(1);
    expect(daylightAt(at(2)).sun).toBe(0);
  });
  it("changes gradually through sunset", () => {
    const vals = [18, 19, 20, 21].map((h) => daylightAt(at(h)).sun);
    expect(vals[0]).toBeGreaterThan(vals[1]!);
    expect(vals[1]).toBeGreaterThan(vals[2]!);
    expect(daylightAt(at(19)).warmth).toBeGreaterThan(0.9);
  });
});

describe("lightingAt", () => {
  it("leaves the art untinted at noon and darkens it at night", () => {
    expect(lightingAt(at(12)).worldTint).toBe(0xffffff);
    const night = lightingAt(at(2));
    expect(night.worldTint).toBe(0x6a7aa6);
    expect(night.nightGlow).toBe(1);
    expect(lightingAt(at(12)).nightGlow).toBe(0);
  });
  it("warms the light at sunset", () => {
    const t = lightingAt(at(19)).worldTint;
    const r = (t >> 16) & 255;
    const b = t & 255;
    expect(r).toBeGreaterThan(b);
  });
});
