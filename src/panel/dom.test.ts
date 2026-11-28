import { describe, expect, it } from "vitest";
import { ago, timeOfDay } from "./dom";

describe("panel text helpers", () => {
  it("formats elapsed time", () => {
    const now = 10 * 86_400_000;
    expect(ago(now, now)).toBe("just now");
    expect(ago(now - 5 * 60_000, now)).toBe("5 min ago");
    expect(ago(now - 3 * 3_600_000, now)).toBe("3 h ago");
    expect(ago(now - 86_400_000, now)).toBe("yesterday");
    expect(ago(now - 4 * 86_400_000, now)).toBe("4 days ago");
    expect(ago(now + 60_000, now)).toBe("just now");
  });

  it("formats the time of day", () => {
    expect(timeOfDay(0)).toBe("00:00 · night");
    expect(timeOfDay(6 * 60 + 5)).toBe("06:05 · dawn");
    expect(timeOfDay(14 * 60 + 30)).toBe("14:30 · afternoon");
    expect(timeOfDay(19 * 60)).toBe("19:00 · evening");
  });
});
