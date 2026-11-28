/** Local-time lighting for the placeholder scene (Phase 1 replaces this). */
export interface Daylight {
  /** 0 = night, 1 = full day. */
  sun: number;
  /** 0..1 warmth peaking at sunrise/sunset. */
  warmth: number;
}

const smooth = (a: number, b: number, x: number): number => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

export function daylightAt(date: Date): Daylight {
  const h = date.getHours() + date.getMinutes() / 60;
  const sun = smooth(5.5, 8, h) * (1 - smooth(18, 20.5, h));
  const warmth = Math.max(
    1 - Math.abs(h - 7) / 1.5,
    1 - Math.abs(h - 19) / 1.5,
    0,
  );
  return { sun, warmth };
}
