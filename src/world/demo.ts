/**
 * Deterministic demo forest used until the simulation exists: a diorama with a
 * stream, a clearing in the middle and denser woods towards the edges.
 */
import { hash2 } from "../render/iso";
import { GROWTH_STAGES, tileAt, type TileKind, type TreeSpecies, type WorldObject, type WorldView } from "./types";

export function streamRow(col: number, size: number, seed: number): number {
  const phase = hash2(seed, 11) * Math.PI * 2;
  // Gentle bends only: every change of row is a visible step in the tile grid.
  return size * 0.42 + Math.sin(col * 0.13 + phase) * 2.6 + col * 0.08;
}

export function demoWorld(size = 26, seed = 1): WorldView {
  const tiles: TileKind[] = [];
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      const center = streamRow(col, size, seed);
      tiles.push(row >= Math.floor(center) && row <= Math.floor(center) + 1 ? "water" : "grass");
    }
  }
  const world: WorldView = { size, seed, tiles, objects: [] };
  const nearWater = (c: number, r: number): boolean =>
    [-1, 0, 1].some((dc) => [-1, 0, 1].some((dr) => tileAt(world, c + dc, r + dr) === "water"));

  const mid = (size - 1) / 2;
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      if (tileAt(world, col, row) === "water") continue;
      const h = (k: number): number => hash2(col, row, seed * 31 + k);
      const dx = (h(1) - 0.5) * 16;
      const dy = (h(2) - 0.5) * 8;
      const edge = Math.max(Math.abs(col - mid), Math.abs(row - mid)) / mid; // 0 centre .. 1 edge
      const water = nearWater(col, row);
      const treeChance = water ? 0.02 : 0.06 + Math.pow(edge, 2) * 0.42;
      const r = h(3);
      if (r < treeChance) {
        const s = h(4);
        const species: TreeSpecies = s < 0.45 ? "oak" : s < 0.75 ? "pine" : "birch";
        const g = h(5);
        const stage = GROWTH_STAGES[g < 0.12 ? 0 : g < 0.35 ? 1 : g < 0.88 ? 2 : 3] ?? "mature";
        world.objects.push({ kind: "tree", species, stage, col, row, dx, dy });
      } else if (water && r < 0.35) {
        world.objects.push({ kind: "reeds", variant: 0, col, row, dx: dx * 0.5, dy: dy * 0.5 });
      } else if (r < treeChance + 0.1) {
        const p = h(6);
        if (p < 0.3) world.objects.push({ kind: "flowers", variant: Math.floor(h(7) * 3), col, row, dx, dy });
        else if (p < 0.55) world.objects.push({ kind: "bush", variant: Math.floor(h(7) * 2), col, row, dx, dy });
        else if (p < 0.72) world.objects.push({ kind: "rock", variant: Math.floor(h(7) * 3), col, row, dx, dy });
        else if (p < 0.84) world.objects.push({ kind: "mushrooms", variant: 0, col, row, dx, dy });
        else if (p < 0.9 && edge < 0.8) world.objects.push({ kind: "log", variant: 0, col, row, dx, dy });
      }
    }
  }
  return world;
}
