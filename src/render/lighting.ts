/**
 * Day/night lighting from the local clock. The world is lit by tinting the
 * whole world container (free on the GPU), the sky is a gradient behind it,
 * and at night additive glow sprites (fireflies) fade in.
 */
import { mixColor } from "./color";

export interface Daylight {
  /** 0 = night, 1 = full day. */
  sun: number;
  /** 0..1 warmth peaking at sunrise/sunset. */
  warmth: number;
}

export interface Lighting extends Daylight {
  worldTint: number;
  skyTop: number;
  skyBottom: number;
  /** 0..1 strength of night lights. */
  nightGlow: number;
}

const smooth = (a: number, b: number, x: number): number => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

export function daylightAt(date: Date): Daylight {
  const h = date.getHours() + date.getMinutes() / 60;
  const sun = smooth(5.5, 8, h) * (1 - smooth(18, 20.5, h));
  const warmth = Math.max(1 - Math.abs(h - 7) / 1.5, 1 - Math.abs(h - 19) / 1.5, 0);
  return { sun, warmth };
}

// Palette: docs/style-guide.md, "Lighting".
const DAY_TINT = 0xffffff;
const NIGHT_TINT = 0x6a7aa6;
const GOLDEN_TINT = 0xffd9b0;

export function lightingAt(date: Date): Lighting {
  const { sun, warmth } = daylightAt(date);
  const base = mixColor(NIGHT_TINT, DAY_TINT, sun);
  const worldTint = mixColor(base, GOLDEN_TINT, warmth * 0.55 * Math.max(sun, 0.4));
  const skyTop = mixColor(mixColor(0x0c1424, 0x93b6c8, sun), 0xb98a74, warmth * 0.4);
  const skyBottom = mixColor(mixColor(0x1b2838, 0xe2e8d6, sun), 0xf0b98c, warmth * 0.55);
  return { sun, warmth, worldTint, skyTop, skyBottom, nightGlow: smooth(0.5, 0, sun) };
}
