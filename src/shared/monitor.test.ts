import { describe, expect, it } from "vitest";
import { computeRenderScale, parseMonitor, type MonitorInfo } from "./monitor";

const m = (width: number, dpi: number): MonitorInfo => ({
  device: "\\\\.\\DISPLAY1",
  rect: { left: -width, top: 0, right: 0, bottom: 1080 },
  work: { left: -width, top: 0, right: 0, bottom: 1040 },
  primary: false,
  dpi,
});

describe("computeRenderScale", () => {
  it("is 1:1 at 100% scaling", () => {
    expect(computeRenderScale(m(1920, 96), 1920, 1)).toEqual({ resolution: 1, worldScale: 1 });
  });
  it("handles a correctly scaled webview at 150%", () => {
    const s = computeRenderScale(m(3840, 144), 2560, 1.5);
    expect(s.resolution).toBeCloseTo(1.5);
    expect(s.worldScale).toBeCloseTo(1);
  });
  it("compensates when the webview inherited the wrong DPI", () => {
    // Monitor is 150% but the webview thinks it is 100% (CSS px == physical px).
    const s = computeRenderScale(m(3840, 144), 3840, 1);
    expect(s.resolution).toBeCloseTo(1);
    expect(s.worldScale).toBeCloseTo(1.5);
  });
  it("falls back to devicePixelRatio without monitor info", () => {
    expect(computeRenderScale(null, 1000, 2)).toEqual({ resolution: 2, worldScale: 1 });
  });
});

describe("parseMonitor", () => {
  it("rejects malformed input", () => {
    expect(parseMonitor(null)).toBeNull();
    expect(parseMonitor("{")).toBeNull();
    expect(parseMonitor('{"dpi":96}')).toBeNull();
  });
  it("parses the shell's JSON", () => {
    expect(parseMonitor(JSON.stringify(m(1920, 120)))?.dpi).toBe(120);
  });
});
