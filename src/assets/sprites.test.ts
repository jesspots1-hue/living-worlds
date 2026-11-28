import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { GROWTH_STAGES, type PropView } from "../world/types";
import { ANIMAL_FRAMES, animalKey, CLIFF_VARIANTS, GRASS_VARIANTS, groundKeys, growthScale, propKey, treeKey, WATER_FRAMES } from "./sprites";

function atlasKeys(scale: 1 | 2): Set<string> {
  const json = JSON.parse(readFileSync(resolve(import.meta.dirname, `../../public/atlases/forest@${scale}x.json`), "utf8")) as {
    frames: Record<string, unknown>;
    meta: { scale: string };
  };
  expect(json.meta.scale).toBe(String(scale));
  return new Set(Object.keys(json.frames));
}

const props: Pick<PropView, "kind" | "variant">[] = [
  ...[0, 1, 2].map((variant) => ({ kind: "rock" as const, variant })),
  ...[0, 1].map((variant) => ({ kind: "bush" as const, variant })),
  ...[0, 1, 2].map((variant) => ({ kind: "flowers" as const, variant })),
  { kind: "mushrooms", variant: 0 },
  { kind: "reeds", variant: 0 },
  { kind: "log", variant: 0 },
];

describe("growthScale", () => {
  it("grows gradually within a stage", () => {
    expect(growthScale(1)).toBeCloseTo(0.82);
    expect(growthScale(1.5)).toBeGreaterThan(growthScale(1.2));
    expect(growthScale(3)).toBe(1);
  });
});

describe("forest atlas", () => {
  for (const scale of [1, 2] as const) {
    it(`@${scale}x contains every sprite the renderer asks for`, () => {
      const keys = atlasKeys(scale);
      const wanted = [
        ...(["oak", "pine", "birch"] as const).flatMap((species) => GROWTH_STAGES.map((stage) => treeKey({ species, stage }))),
        ...props.map(propKey),
        ...(["rabbit", "deer", "fox", "bird"] as const).flatMap((k) => Array.from({ length: ANIMAL_FRAMES }, (_, f) => animalKey(k, f))),
        ...Array.from({ length: GRASS_VARIANTS }, (_, v) => groundKeys.grass(v)),
        ...Array.from({ length: WATER_FRAMES }, (_, f) => groundKeys.water(f)),
        ...(["nw", "ne", "sw", "se"] as const).map(groundKeys.bank),
        ...(["left", "right"] as const).flatMap((s) => Array.from({ length: CLIFF_VARIANTS }, (_, v) => groundKeys.cliff(s, v))),
        groundKeys.shadow,
        groundKeys.glow,
        groundKeys.soft,
      ];
      for (const k of wanted) expect(keys, k).toContain(k);
    });
  }
});
