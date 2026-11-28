/**
 * View-side description of the world, as broadcast by the Rust simulation
 * (crates/sim-core, `World::snapshot`). In a plain browser the demo generator
 * in demo.ts produces the same shape.
 */
export type TileKind = "grass" | "water";
export type TreeSpecies = "oak" | "pine" | "birch";
export type GrowthStage = "sapling" | "young" | "mature" | "ancient";
export type PropKind = "rock" | "bush" | "flowers" | "mushrooms" | "reeds" | "log";
export type AnimalKind = "rabbit" | "deer" | "fox" | "bird";

export const GROWTH_STAGES: readonly GrowthStage[] = ["sapling", "young", "mature", "ancient"];

export interface TreeView {
  id: number;
  species: TreeSpecies;
  stage: GrowthStage;
  /** 0..3: integer part is the stage, fraction is progress to the next. */
  growth: number;
  col: number;
  row: number;
  dx: number;
  dy: number;
}

export interface PropView {
  kind: PropKind;
  variant: number;
  col: number;
  row: number;
  dx: number;
  dy: number;
}

export type Activity =
  | { state: "idle"; minutes: number }
  | { state: "wander" }
  | { state: "seekWater" }
  | { state: "drink"; minutes: number }
  | { state: "flee" }
  | { state: "sleep" };

export interface AnimalView {
  id: number;
  kind: AnimalKind;
  /** Tile coordinates (col, row), fractional. */
  x: number;
  y: number;
  tx: number;
  ty: number;
  activity: Activity;
  thirst: number;
}

export interface Resources {
  sunlight: number;
  water: number;
  wood: number;
  essence: number;
}

export interface JournalEvent {
  wallMs: number;
  kind: string;
  text: string;
}

export interface BuildingView {
  id: number;
  kind: string;
  /** Top-left tile of the footprint. */
  col: number;
  row: number;
  builtMs: number;
}

export interface Discovery {
  id: string;
  title: string;
  text: string;
  wallMs: number;
}

export interface Cost {
  sunlight: number;
  water: number;
  wood: number;
  essence: number;
}

export interface CatalogEntry {
  kind: string;
  name: string;
  description: string;
  footprint: [number, number];
  cost: Cost;
  unlocked: boolean;
  needs: string;
  affordable: boolean;
  built: number;
}

export interface PlacementCheck {
  ok: boolean;
  message: string;
}

export interface WorldView {
  size: number;
  seed: number;
  /** Row-major, length size*size. */
  tiles: TileKind[];
  trees: TreeView[];
  props: PropView[];
  animals: AnimalView[];
  resources: Resources;
  minuteOfDay: number;
  daylight: number;
  wallMs: number;
  journal: JournalEvent[];
  buildings: BuildingView[];
  discoveries: Discovery[];
  discoveriesTotal: number;
}

export function tileAt(w: Pick<WorldView, "size" | "tiles">, col: number, row: number): TileKind | undefined {
  if (col < 0 || row < 0 || col >= w.size || row >= w.size) return undefined;
  return w.tiles[row * w.size + col];
}

/** Loose runtime check for payloads from the shell. */
export function isWorldView(v: unknown): v is WorldView {
  const o = v as Partial<WorldView> | null;
  return (
    !!o &&
    typeof o.size === "number" &&
    Array.isArray(o.tiles) &&
    o.tiles.length === o.size * o.size &&
    Array.isArray(o.trees) &&
    Array.isArray(o.props) &&
    Array.isArray(o.animals)
  );
}
