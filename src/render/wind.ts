/**
 * Wind as a smooth function of time and world x: a slow base breeze plus gusts
 * that travel across the world from left to right. Returns roughly -1..1.
 */
export function windAt(t: number, x: number): number {
  const breeze = Math.sin(t * 0.9 - x * 0.006) * 0.55 + Math.sin(t * 2.1 - x * 0.013) * 0.15;
  // A gust front moves at ~120 px/s; its strength swells every ~25 s.
  const front = t * 120 - x;
  const gust = Math.max(0, Math.sin(front * 0.004)) ** 3 * (0.5 + 0.5 * Math.sin(t * 0.25));
  return breeze + gust * 0.6;
}
