/**
 * Browser-preview world: the same generator rules as the Rust simulation
 * (crates/sim-core World::generate), static, with a few animals. Inside the
 * app the real simulation supplies the world instead.
 */
import { hash2 } from "../render/iso";
import { GROWTH_STAGES, tileAt, type PropView, type TileKind, type TreeSpecies, type TreeView, type WorldView } from "./types";

export function streamRow(col: number, size: number, seed: number): number {
  const phase = hash2(seed, 11) * Math.PI * 2;
  // Gentle bends only: every change of row is a visible step in the tile grid.
  return size * 0.42 + Math.sin(col * 0.13 + phase) * 2.6 + col * 0.08;
}

export function demoWorld(size = 26, seed = 1, now: Date = new Date()): WorldView {
  const tiles: TileKind[] = [];
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      const center = Math.floor(streamRow(col, size, seed));
      tiles.push(row === center || row === center + 1 ? "water" : "grass");
    }
  }
  const w: WorldView = {
    size,
    seed,
    tiles,
    trees: [],
    props: [],
    animals: [],
    resources: { sunlight: 40, water: 60, wood: 10, essence: 0 },
    // The demo follows the local clock like the real world does.
    minuteOfDay: now.getHours() * 60 + now.getMinutes(),
    daylight: 1,
    wallMs: now.getTime(),
    journal: [],
    buildings: [],
    discoveries: [],
    discoveriesTotal: 9,
  };
  const nearWater = (c: number, r: number): boolean =>
    [-1, 0, 1].some((dc) => [-1, 0, 1].some((dr) => tileAt(w, c + dc, r + dr) === "water"));
  const mid = (size - 1) / 2;
  let id = 1;
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      if (tileAt(w, col, row) === "water") continue;
      const h = (k: number): number => hash2(col, row, seed * 31 + k);
      const dx = (h(1) - 0.5) * 16;
      const dy = (h(2) - 0.5) * 8;
      const edge = Math.max(Math.abs(col - mid), Math.abs(row - mid)) / mid;
      const water = nearWater(col, row);
      const treeChance = water ? 0.02 : 0.06 + Math.pow(edge, 2) * 0.42;
      const r = h(3);
      if (r < treeChance) {
        const s = h(4);
        const species: TreeSpecies = s < 0.45 ? "oak" : s < 0.75 ? "pine" : "birch";
        const g = h(5);
        const stageIndex = g < 0.12 ? 0 : g < 0.35 ? 1 : g < 0.88 ? 2 : 3;
        const tree: TreeView = {
          id: id++,
          species,
          stage: GROWTH_STAGES[stageIndex] ?? "mature",
          growth: stageIndex + (stageIndex < 3 ? h(6) * 0.9 : 0),
          col,
          row,
          dx,
          dy,
        };
        w.trees.push(tree);
      } else if (water && r < 0.35) {
        w.props.push({ kind: "reeds", variant: 0, col, row, dx: dx * 0.5, dy: dy * 0.5 });
      } else if (r < treeChance + 0.1) {
        const p = h(6);
        const v = h(7);
        let prop: PropView | null = null;
        if (p < 0.3) prop = { kind: "flowers", variant: Math.floor(v * 3), col, row, dx, dy };
        else if (p < 0.55) prop = { kind: "bush", variant: Math.floor(v * 2), col, row, dx, dy };
        else if (p < 0.72) prop = { kind: "rock", variant: Math.floor(v * 3), col, row, dx, dy };
        else if (p < 0.84) prop = { kind: "mushrooms", variant: 0, col, row, dx, dy };
        else if (p < 0.9 && edge < 0.8) prop = { kind: "log", variant: 0, col, row, dx, dy };
        if (prop) w.props.push(prop);
      }
    }
  }
  const animals: [AnimalViewKind, number, number][] = [["deer", 9, 6], ["rabbit", 13, 16], ["rabbit", 14, 17], ["fox", 18, 20], ["bird", 6, 14]];
  for (const [kind, x, y] of animals) {
    w.animals.push({ id: id++, kind, x, y, tx: x + 1, ty: y, activity: { state: "wander" }, thirst: 0.2 });
  }
  return w;
}

type AnimalViewKind = WorldView["animals"][number]["kind"];
