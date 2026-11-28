import { Assets, type Spritesheet } from "pixi.js";

/** Load the forest atlas at the density that matches the screen (2x above 125% scaling). */
export async function loadForestAtlas(resolution: number): Promise<Spritesheet> {
  const scale = resolution > 1.25 ? 2 : 1;
  return Assets.load<Spritesheet>(`atlases/forest@${scale}x.json`);
}
