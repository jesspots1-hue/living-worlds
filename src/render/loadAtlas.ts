import { Assets, type Spritesheet } from "pixi.js";

/** Load the forest atlas at the density that matches the screen (2x above 125% scaling). */
export async function loadForestAtlas(resolution: number): Promise<Spritesheet> {
  // Pixi decodes images in a worker created from a blob: URL, which the app's
  // Content Security Policy (script-src 'self') blocks, and loading then hangs.
  Assets.setPreferences({ preferWorkers: false });
  const scale = resolution > 1.25 ? 2 : 1;
  return Assets.load<Spritesheet>(`atlases/forest@${scale}x.json`);
}
