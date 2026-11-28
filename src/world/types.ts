/**
 * View-side description of a world: what the renderer needs to draw.
 * In Phase 2 the Rust simulation (sim-core) produces this; for now the demo
 * generator in demo.ts does.
 */
export type TileKind = "grass" | "water";

export type TreeSpecies = "oak" | "pine" | "birch";
export type GrowthStage = "sapling" | "young" | "mature" | "ancient";
export type PropKind = "rock" | "bush" | "flowers" | "mushrooms" | "reeds" | "log";

export const GROWTH_STAGES: readonly GrowthStage[] = ["sapling", "young", "mature", "ancient"];

export type WorldObject =
  | { kind: "tree"; species: TreeSpecies; stage: GrowthStage; col: number; row: number; dx: number; dy: number }
  | { kind: PropKind; variant: number; col: number; row: number; dx: number; dy: number };

export interface WorldView {
  /** The world is a square of size × size tiles. */
  size: number;
  seed: number;
  /** Row-major, length size*size. */
  tiles: TileKind[];
  objects: WorldObject[];
}

export function tileAt(w: WorldView, col: number, row: number): TileKind | undefined {
  if (col < 0 || row < 0 || col >= w.size || row >= w.size) return undefined;
  return w.tiles[row * w.size + col];
}
