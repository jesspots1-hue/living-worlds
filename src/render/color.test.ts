import { describe, expect, it } from "vitest";
import { mixColor } from "./color";

describe("mixColor", () => {
  it("interpolates per channel and clamps t", () => {
    expect(mixColor(0x000000, 0xffffff, 0.5)).toBe(0x808080);
    expect(mixColor(0x102030, 0x405060, 0)).toBe(0x102030);
    expect(mixColor(0x102030, 0x405060, 2)).toBe(0x405060);
  });
});
