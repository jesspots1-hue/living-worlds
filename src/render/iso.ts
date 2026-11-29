/** Isometric projection helpers (2:1 diamond tiles). */
export const TILE_W = 64;
export const TILE_H = 32;

export interface ScreenPoint {
  x: number;
  y: number;
}

/** Grid (col,row) to screen offset of the tile's top vertex. */
export function gridToScreen(col: number, row: number): ScreenPoint {
  return { x: (col - row) * (TILE_W / 2), y: (col + row) * (TILE_H / 2) };
}

/**
 * Painter's-order key: objects further "back" (smaller col+row) draw first;
 * ties broken by column so neighbours on the same diagonal are stable.
 */
export function depthKey(col: number, row: number, layer = 0): number {
  return (col + row) * 1000 + col + layer * 0.1;
}

/** Small deterministic hash in [0,1) for stable per-tile variation. */
export function hash2(x: number, y: number, seed = 1): number {
  // World seeds come from Rust as u64, far beyond 2^53: fold them to 31 bits
  // first, or every call with such a seed returns the same value (all the
  // fireflies once sat on one spot). Integer multiplies keep it exact.
  const s = Number.isSafeInteger(seed) ? seed % 2147483647 : Math.floor(seed / 4294967296) % 2147483647;
  let h = (Math.imul(Math.round(x), 374761393) + Math.imul(Math.round(y), 668265263) + Math.imul(s, 2147483647)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

/** Inverse of the tile-centre projection: world point → fractional (col,row). */
export function screenToGrid(x: number, y: number): { col: number; row: number } {
  const a = x / (TILE_W / 2);
  const b = (y - TILE_H / 2) / (TILE_H / 2);
  return { col: (a + b) / 2, row: (b - a) / 2 };
}
