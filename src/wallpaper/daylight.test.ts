import { describe, expect, it } from "vitest";
import { daylightAt } from "./daylight";

const at = (h: number, m = 0) => daylightAt(new Date(2026, 5, 1, h, m));

describe("daylightAt", () => {
  it("is day at noon and night at 2am", () => {
    expect(at(12).sun).toBe(1);
    expect(at(2).sun).toBe(0);
  });
  it("changes gradually through sunset", () => {
    const vals = [18, 19, 20, 21].map((h) => at(h).sun);
    expect(vals[0]).toBeGreaterThan(vals[1]!);
    expect(vals[1]).toBeGreaterThan(vals[2]!);
    expect(at(19).warmth).toBeGreaterThan(0.9);
  });
});
