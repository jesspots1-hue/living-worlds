/**
 * Maps world objects to sprite keys in the forest atlas
 * (public/atlases/forest@{1,2}x.json, built by tools/art/build_atlas.py).
 */
import type { AnimalKind, PropView, TreeView } from "../world/types";

export const ATLAS_SET = "forest-v0";
export const WATER_FRAMES = 6;
export const GRASS_VARIANTS = 4;
export const CLIFF_VARIANTS = 2;
export const ANIMAL_FRAMES = 2;

export const treeKey = (t: Pick<TreeView, "species" | "stage">): string => `tree/${t.species}-${t.stage}`;

export function propKey(p: Pick<PropView, "kind" | "variant">): string {
  if (p.kind === "mushrooms" || p.kind === "reeds" || p.kind === "log") return `prop/${p.kind}`;
  return `prop/${p.kind}-${p.variant}`;
}

export const animalKey = (kind: AnimalKind, frame: number): string => `animal/${kind}-${frame}`;

/** Sway strength (0 = rigid). */
export function treeSway(t: Pick<TreeView, "species" | "stage">): number {
  return t.stage === "sapling" ? 0.07 : t.species === "birch" ? 0.05 : t.species === "pine" ? 0.025 : 0.035;
}

export function propSway(p: Pick<PropView, "kind">): number {
  return p.kind === "reeds" || p.kind === "flowers" ? 0.12 : p.kind === "bush" ? 0.04 : 0;
}

/** Contact shadow scale relative to the 64×32 shadow sprite. */
export function treeShadow(t: Pick<TreeView, "stage">): number {
  return { sapling: 0.35, young: 0.6, mature: 0.95, ancient: 1.3 }[t.stage];
}

export function propShadow(p: Pick<PropView, "kind">): number {
  return p.kind === "bush" || p.kind === "log" ? 0.6 : p.kind === "rock" ? 0.55 : 0;
}

/** Gradual growth inside a stage: a tree starts a stage at 82 % and reaches 100 % just before the next. */
export function growthScale(growth: number): number {
  const frac = growth >= 3 ? 1 : growth - Math.floor(growth);
  return 0.82 + 0.18 * Math.min(1, Math.max(0, frac));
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
