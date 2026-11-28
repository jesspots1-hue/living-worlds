/**
 * Maps world objects to sprite keys in the forest atlas
 * (public/atlases/forest@{1,2}x.json, built by tools/art/build_atlas.py).
 */
import type { WorldObject } from "../world/types";

export const ATLAS_SET = "forest-v0";
export const WATER_FRAMES = 6;
export const GRASS_VARIANTS = 4;
export const CLIFF_VARIANTS = 2;

export function objectKey(o: WorldObject): string {
  if (o.kind === "tree") return `tree/${o.species}-${o.stage}`;
  if (o.kind === "mushrooms" || o.kind === "reeds" || o.kind === "log") return `prop/${o.kind}`;
  return `prop/${o.kind}-${o.variant}`;
}

/** Sway strength per object (0 = rigid). */
export function swayOf(o: WorldObject): number {
  switch (o.kind) {
    case "tree":
      return o.stage === "sapling" ? 0.07 : o.species === "birch" ? 0.05 : o.species === "pine" ? 0.025 : 0.035;
    case "reeds":
    case "flowers":
      return 0.12;
    case "bush":
      return 0.04;
    default:
      return 0;
  }
}

/** Contact shadow scale relative to the 64×32 shadow sprite. */
export function shadowOf(o: WorldObject): number {
  if (o.kind === "tree") return { sapling: 0.35, young: 0.6, mature: 0.95, ancient: 1.3 }[o.stage];
  if (o.kind === "bush" || o.kind === "log") return 0.6;
  if (o.kind === "rock") return 0.55;
  return 0;
}

export const groundKeys = {
  grass: (v: number) => `ground/grass-${v}`,
  water: (f: number) => `ground/water-${f}`,
  bank: (edge: "nw" | "ne" | "sw" | "se") => `ground/bank-${edge}`,
  cliff: (side: "left" | "right", v: number) => `ground/cliff-${side}-${v}`,
  shadow: "fx/shadow",
  soft: "fx/soft",
  glow: "fx/glow",
};
