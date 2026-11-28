/**
 * Draws a WorldView as an isometric diorama with PixiJS.
 *
 * Layers, back to front:
 *   sky          gradient behind everything, redrawn when the light changes
 *   world        scaled/positioned by the camera, tinted for day/night
 *     base       soft shadow under the diorama
 *     ground     grass tiles + cliff faces, in chunks cached as textures
 *     water      animated water tiles + bank overlays (not cached)
 *     shadows    contact shadows of objects (cached)
 *     objects    trees and props, depth-sorted once by screen y; some sway
 *   fx           fireflies (additive), visible at night; same camera as the
 *                world but outside it, so the night tint does not dim them
 *
 * Only water frames, swaying sprites and fireflies change per frame.
 */
import { Container, Graphics, Sprite, type Spritesheet, type Texture } from "pixi.js";
import { CLIFF_VARIANTS, GRASS_VARIANTS, groundKeys, objectKey, shadowOf, swayOf, WATER_FRAMES } from "../assets/sprites";
import { tileAt, type WorldView } from "../world/types";
import type { Bounds, Camera } from "./camera";
import { gridToScreen, hash2, TILE_H, TILE_W } from "./iso";
import { lightingAt, type Lighting } from "./lighting";
import { windAt } from "./wind";

const CHUNK = 8;
const CLIFF_H = 24;
const TREE_HEADROOM = 200;
const FIREFLIES = 40;

interface Swayer {
  sprite: Sprite;
  amp: number;
  x: number;
}

interface Firefly {
  sprite: Sprite;
  cx: number;
  cy: number;
  phase: number;
  speed: number;
}

export class WorldRenderer {
  readonly root = new Container();
  private readonly sky = new Graphics();
  private readonly world = new Container();
  private readonly chunks: Container[] = [];
  private readonly water = new Container();
  private readonly shadows = new Container();
  private readonly objects = new Container();
  private readonly fx = new Container();
  private readonly waterSprites: Sprite[] = [];
  private readonly waterFrames: Texture[];
  private readonly swayers: Swayer[] = [];
  private readonly fireflies: Firefly[] = [];
  private time = 0;
  private waterFrame = -1;
  private lightMinute = -1;
  private light: Lighting = lightingAt(new Date());
  private viewW = 0;
  private viewH = 0;
  private cacheResolution = 0;
  /** Override the clock (tests and the panel preview). */
  clock: () => Date = () => new Date();

  constructor(
    private readonly sheet: Spritesheet,
    readonly view: WorldView,
  ) {
    this.waterFrames = Array.from({ length: WATER_FRAMES }, (_, f) => this.tex(groundKeys.water(f)));
    this.root.addChild(this.sky, this.world, this.fx);
    this.buildBase();
    this.buildGround();
    this.world.addChild(this.water);
    this.world.addChild(this.shadows);
    this.buildObjects();
    this.world.addChild(this.objects);
    this.buildFireflies();
  }

  private tex(key: string): Texture {
    const t = this.sheet.textures[key];
    if (!t) throw new Error(`sprite "${key}" is missing from the atlas`);
    return t;
  }

  private sprite(key: string, x: number, y: number): Sprite {
    const s = new Sprite(this.tex(key));
    s.position.set(x, y);
    return s;
  }

  /** World-space bounds of the diorama including tree headroom and the cliff. */
  bounds(): Bounds {
    const n = this.view.size;
    return { x: (-n * TILE_W) / 2 - 8, y: -TREE_HEADROOM, w: n * TILE_W + 16, h: n * TILE_H + CLIFF_H + TREE_HEADROOM + 20 };
  }

  private center(col: number, row: number): { x: number; y: number } {
    const p = gridToScreen(col, row);
    return { x: p.x, y: p.y + TILE_H / 2 };
  }

  private buildBase(): void {
    const n = this.view.size;
    const c = this.center((n - 1) / 2, (n - 1) / 2);
    const s = this.sprite(groundKeys.shadow, c.x + 20, c.y + CLIFF_H + 10);
    s.anchor.set(0.5);
    s.scale.set((n * TILE_W) / 52, (n * TILE_H) / 20);
    s.alpha = 0.35;
    this.world.addChild(s);
  }

  private buildGround(): void {
    const n = this.view.size;
    const per = Math.ceil(n / CHUNK);
    // Chunks are added back to front so their overlapping edges layer correctly.
    const order: [number, number][] = [];
    for (let cy = 0; cy < per; cy++) for (let cx = 0; cx < per; cx++) order.push([cx, cy]);
    order.sort((a, b) => a[0] + a[1] - (b[0] + b[1]) || a[0] - b[0]);
    for (const [cx, cy] of order) {
      const chunk = new Container();
      for (let row = cy * CHUNK; row < Math.min(n, (cy + 1) * CHUNK); row++) {
        for (let col = cx * CHUNK; col < Math.min(n, (cx + 1) * CHUNK); col++) {
          const { x, y } = this.center(col, row);
          const kind = tileAt(this.view, col, row);
          if (kind === "grass") {
            const v = Math.floor(hash2(col, row, this.view.seed) * GRASS_VARIANTS);
            chunk.addChild(this.sprite(groundKeys.grass(v), x, y));
          } else {
            const w = this.sprite(groundKeys.water(0), x, y);
            this.waterSprites.push(w);
            this.water.addChild(w);
            this.addBanks(col, row, x, y);
          }
          if (row === n - 1) chunk.addChild(this.sprite(groundKeys.cliff("left", (col + row) % CLIFF_VARIANTS), x, y));
          if (col === n - 1) chunk.addChild(this.sprite(groundKeys.cliff("right", (col * 3 + row) % CLIFF_VARIANTS), x, y));
        }
      }
      this.addPatches(chunk, cx, cy);
      this.chunks.push(chunk);
      this.world.addChild(chunk);
    }
    // Water on the front edges also needs a face; use the cliff, it reads as a stream bed.
    for (let i = 0; i < n; i++) {
      if (tileAt(this.view, i, n - 1) === "water") {
        const { x, y } = this.center(i, n - 1);
        this.water.addChild(this.sprite(groundKeys.cliff("left", 0), x, y));
      }
      if (tileAt(this.view, n - 1, i) === "water") {
        const { x, y } = this.center(n - 1, i);
        this.water.addChild(this.sprite(groundKeys.cliff("right", 0), x, y));
      }
    }
  }

  /** Soft light and dark patches across tile borders so the grid does not show. */
  private addPatches(chunk: Container, cx: number, cy: number): void {
    const n = this.view.size;
    for (let i = 0; i < 10; i++) {
      const col = cx * CHUNK + hash2(i, cx * 31 + cy, this.view.seed + 5) * CHUNK;
      const row = cy * CHUNK + hash2(cx * 17 + cy, i, this.view.seed + 6) * CHUNK;
      if (col > n - 1.5 || row > n - 1.5 || col < 0.5 || row < 0.5) continue;
      if (tileAt(this.view, Math.round(col), Math.round(row)) !== "grass") continue;
      const { x, y } = this.center(col, row);
      const s = this.sprite(groundKeys.soft, x, y);
      const k = hash2(i, cx + cy * 7, 3);
      s.tint = k < 0.5 ? 0xc6e08a : 0x3f6a34;
      s.alpha = 0.16 + k * 0.1;
      s.scale.set(1.6 + hash2(i, 9, cx) * 1.6);
      chunk.addChild(s);
    }
  }

  private addBanks(col: number, row: number, x: number, y: number): void {
    const land = (c: number, r: number): boolean => tileAt(this.view, c, r) === "grass";
    // Grid neighbours in screen terms: row-1 is up-right (ne), col-1 is up-left (nw).
    if (land(col - 1, row)) this.water.addChild(this.sprite(groundKeys.bank("nw"), x, y));
    if (land(col, row - 1)) this.water.addChild(this.sprite(groundKeys.bank("ne"), x, y));
    if (land(col, row + 1)) this.water.addChild(this.sprite(groundKeys.bank("sw"), x, y));
    if (land(col + 1, row)) this.water.addChild(this.sprite(groundKeys.bank("se"), x, y));
  }

  private buildObjects(): void {
    const placed = this.view.objects
      .map((o) => {
        const c = this.center(o.col, o.row);
        return { o, x: c.x + o.dx, y: c.y + o.dy };
      })
      .sort((a, b) => a.y - b.y || a.x - b.x);
    for (const { o, x, y } of placed) {
      const shadow = shadowOf(o);
      if (shadow > 0) {
        // Light comes from the top left, so shadows fall to the lower right.
        const s = this.sprite(groundKeys.shadow, x + 6 * shadow, y + 2 * shadow);
        s.scale.set(shadow);
        s.alpha = 0.55;
        this.shadows.addChild(s);
      }
      const s = this.sprite(objectKey(o), x, y);
      // Mirror half of the objects for variety; the light rule only allows this
      // for art without strong directional shading, which here is the props.
      if (o.kind !== "tree" && hash2(o.col, o.row, 99) < 0.5) s.scale.x = -1;
      this.objects.addChild(s);
      const amp = swayOf(o);
      if (amp > 0) this.swayers.push({ sprite: s, amp, x });
    }
  }

  private buildFireflies(): void {
    const glow = this.tex(groundKeys.glow);
    const n = this.view.size;
    for (let i = 0; i < FIREFLIES; i++) {
      const c = this.center(hash2(i, 1, this.view.seed) * n, hash2(i, 2, this.view.seed) * n);
      const s = new Sprite(glow);
      s.blendMode = "add";
      s.tint = i % 3 ? 0xf3f0a0 : 0xc8f59a;
      s.scale.set(0.9 + hash2(i, 3) * 0.6);
      this.fx.addChild(s);
      this.fireflies.push({ sprite: s, cx: c.x, cy: c.y - 18, phase: hash2(i, 4) * 100, speed: 0.4 + hash2(i, 5) * 0.5 });
    }
    this.fx.visible = false;
  }

  /** Apply a camera; `resolution` is the device resolution the cached ground should match. */
  setCamera(cam: Camera, viewW: number, viewH: number, resolution: number): void {
    this.viewW = viewW;
    this.viewH = viewH;
    this.world.scale.set(cam.scale);
    this.world.position.set(cam.x, cam.y);
    this.fx.scale.set(cam.scale);
    this.fx.position.set(cam.x, cam.y);
    // Cache the static ground at the on-screen pixel density so it stays sharp.
    const res = Math.round(Math.min(4, Math.max(0.25, cam.scale * resolution)) * 8) / 8;
    if (res !== this.cacheResolution) {
      this.cacheResolution = res;
      for (const layer of [...this.chunks, this.shadows]) {
        layer.cacheAsTexture(false);
        layer.cacheAsTexture({ resolution: res, antialias: false });
      }
    }
    this.drawSky();
  }

  private drawSky(): void {
    const { skyTop, skyBottom } = this.light;
    this.sky.clear();
    const bands = 48;
    for (let i = 0; i < bands; i++) {
      const t = i / (bands - 1);
      const mixT = t * t * (3 - 2 * t);
      const r = Math.round(((skyTop >> 16) & 255) + (((skyBottom >> 16) & 255) - ((skyTop >> 16) & 255)) * mixT);
      const g = Math.round(((skyTop >> 8) & 255) + (((skyBottom >> 8) & 255) - ((skyTop >> 8) & 255)) * mixT);
      const b = Math.round((skyTop & 255) + ((skyBottom & 255) - (skyTop & 255)) * mixT);
      this.sky.rect(0, (this.viewH * i) / bands, this.viewW, this.viewH / bands + 1).fill((r << 16) | (g << 8) | b);
    }
  }

  private updateLight(): void {
    const now = this.clock();
    const minute = Math.floor(now.getTime() / 60000);
    if (minute === this.lightMinute) return;
    this.lightMinute = minute;
    this.light = lightingAt(now);
    this.world.tint = this.light.worldTint;
    this.fx.visible = this.light.nightGlow > 0.01;
    this.drawSky();
  }

  /** Advance animation by `dt` seconds. */
  update(dt: number, reducedMotion: boolean): void {
    this.time += dt;
    this.updateLight();
    const motion = reducedMotion ? 0.25 : 1;
    const t = this.time;

    const frame = Math.floor(t * (reducedMotion ? 1.5 : 4)) % WATER_FRAMES;
    if (frame !== this.waterFrame) {
      this.waterFrame = frame;
      const tex = this.waterFrames[frame];
      if (tex) for (const w of this.waterSprites) w.texture = tex;
    }

    for (const s of this.swayers) s.sprite.skew.x = windAt(t, s.x) * s.amp * motion;

    if (this.fx.visible) {
      const glow = this.light.nightGlow;
      for (const f of this.fireflies) {
        const a = t * f.speed * motion + f.phase;
        f.sprite.position.set(f.cx + Math.sin(a) * 30 + Math.sin(a * 2.3) * 8, f.cy + Math.cos(a * 0.7) * 10 - Math.abs(Math.sin(a * 1.3)) * 14);
        f.sprite.alpha = glow * (0.35 + 0.65 * Math.max(0, Math.sin(a * 3.1 + f.phase)));
      }
    }
  }

  /** Number of display objects, for the diagnostics overlay. */
  stats(): { objects: number; swaying: number; water: number } {
    return { objects: this.objects.children.length, swaying: this.swayers.length, water: this.waterSprites.length };
  }
}
