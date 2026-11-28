import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, normalizeSettings } from "./settings";

describe("normalizeSettings", () => {
  it("returns defaults for garbage", () => {
    expect(normalizeSettings(null)).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings("x")).toEqual(DEFAULT_SETTINGS);
  });
  it("clamps fps and rounds", () => {
    expect(normalizeSettings({ fps: 240 }).fps).toBe(60);
    expect(normalizeSettings({ fps: 1 }).fps).toBe(5);
    expect(normalizeSettings({ fps: 29.6 }).fps).toBe(30);
    expect(normalizeSettings({ fps: Number.NaN }).fps).toBe(30);
  });
  it("keeps valid booleans and ignores wrong types", () => {
    const s = normalizeSettings({ paused: true, showDiagnostics: "no" });
    expect(s.paused).toBe(true);
    expect(s.showDiagnostics).toBe(DEFAULT_SETTINGS.showDiagnostics);
  });
});
