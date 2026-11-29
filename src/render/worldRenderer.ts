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
 *     overlay    placement ghost footprint and selection outline (panel only)
 *     objects    trees, props and animals, depth-sorted by screen y; some sway.
 *                Updated from world snapshots (one per simulated minute):
 *                trees appear, grow gradually and fall; animals walk smoothly
 *                from their last position to the new one over the minute.
 *   fx           fireflies and the glow of lanterns and the shrine (additive),
 *                visible at night; same camera as the world but outside it,
 *                so the night tint does not dim them
 *
 * Only water frames, swaying sprites and fireflies change per frame.
 */
import { Container, Graphics, Sprite, type Spritesheet, type Texture } from "pixi.js";
import {
  animalKey,
  buildingKey,
  buildingLight,
  CLIFF_VARIANTS,
  GRASS_VARIANTS,
  groundKeys,
  growthScale,
  propKey,
  propShadow,
  propSway,
  treeKey,
  treeShadow,
  treeSway,
  WATER_FRAMES,
} from "../assets/sprites";
import { tileAt, type AnimalView, type BuildingView, type PropView, type TreeView, type WorldView } from "../world/types";
import type { Bounds, Camera } from "./camera";
import { gridToScreen, hash2, screenToGrid, TILE_H, TILE_W } from "./iso";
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

/** Alpha of a tree that stands in front of a building. */
const SEE_THROUGH = 0.35;

interface Rect {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** A sprite's picture rectangle in its parent's coordinates. */
function spriteRect(s: Sprite): Rect {
  const w = Math.abs(s.scale.x) * s.texture.width;
  const h = Math.abs(s.scale.y) * s.texture.height;
  const x0 = s.x - s.anchor.x * w;
  const y0 = s.y - s.anchor.y * h;
  return { x0, y0, x1: x0 + w, y1: y0 + h };
}

function area(r: Rect): number {
  return Math.max(0, r.x1 - r.x0) * Math.max(0, r.y1 - r.y0);
}

function overlap(a: Rect, b: Rect): number {
  return area({ x0: Math.max(a.x0, b.x0), y0: Math.max(a.y0, b.y0), x1: Math.min(a.x1, b.x1), y1: Math.min(a.y1, b.y1) });
}

interface TreeSprite {
  sprite: Sprite;
  shadow: Sprite;
  swayer: Swayer;
  key: string;
}

interface AnimalSprite {
  sprite: Sprite;
  shadow: Sprite;
  data: AnimalView;
  /** Interpolation from (fx,fy) to (tx,ty) in tile coordinates over `duration` seconds. */
  fx: number;
  fy: number;
  tx: number;
  ty: number;
  t: number;
  duration: number;
  phase: number;
}

/** Seconds an animal takes to cover one simulation step (the sim ticks every minute). */
const ANIMAL_STEP_SECONDS = 60;

interface BuildingSprite {
  sprite: Sprite;
  glow: Sprite | null;
  sig: string;
}

/** A building drawn semi-transparent where the player is about to put it. */
export interface Ghost {
  kind: string;
  col: number;
  row: number;
  footprint: [number, number];
  ok: boolean;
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
  private readonly trees = new Map<number, TreeSprite>();
  private readonly animals = new Map<number, AnimalSprite>();
  private readonly propSprites: Sprite[] = [];
  private readonly buildings = new Map<number, BuildingSprite>();
  private readonly overlay = new Graphics();
  private ghostSprite: Sprite | null = null;
  private footprints: Record<string, [number, number]> = {};
  private camera: Camera = { scale: 1, x: 0, y: 0 };
  private propsSignature = "";
  private view: WorldView;
  private time = 0;
  private waterFrame = -1;
  private lightMinute = -1;
  private light: Lighting = lightingAt(new Date());
  private viewW = 0;
  private viewH = 0;
  private cacheResolution = 0;
  /** Real time when the current snapshot arrived, to run the world's clock between snapshots. */
  private viewReceived = Date.now();
  /**
   * The time of day to light the scene for. By default the world's own clock
   * (the simulation's local minute of day, advanced between snapshots), so the
   * light always matches the simulation. Tests may override it.
   */
  clock: () => Date = () => {
    const minutes = this.view.minuteOfDay + (Date.now() - this.viewReceived) / 60000;
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    return new Date(d.getTime() + minutes * 60000);
  };

  constructor(
    private readonly sheet: Spritesheet,
    view: WorldView,
  ) {
    this.view = view;
    this.waterFrames = Array.from({ length: WATER_FRAMES }, (_, f) => this.tex(groundKeys.water(f)));
    this.root.addChild(this.sky, this.world, this.fx);
    this.buildBase();
    this.buildGround();
    this.world.addChild(this.water);
    this.world.addChild(this.shadows);
    this.world.addChild(this.overlay);
    this.objects.sortableChildren = true;
    this.world.addChild(this.objects);
    this.setWorld(view);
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

  private tilePoint(x: number, y: number): { x: number; y: number } {
    return this.center(x, y);
  }

  /** Apply a new world snapshot. Ground is built once; objects are diffed. */
  setWorld(view: WorldView): void {
    if (view.size !== this.view.size || view.tiles.join() !== this.view.tiles.join()) {
      throw new Error("the ground changed; create a new renderer");
    }
    this.view = view;
    this.viewReceived = Date.now();
    let shadowsChanged = this.syncProps(view.props);
    shadowsChanged = this.syncTrees(view.trees) || shadowsChanged;
    shadowsChanged = this.syncBuildings(view.buildings ?? []) || shadowsChanged;
    this.syncAnimals(view.animals);
    this.revealBuildings();
    if (shadowsChanged && this.shadows.isCachedAsTexture) this.shadows.updateCacheTexture();
  }

  private place(sprite: Sprite, x: number, y: number): void {
    sprite.position.set(x, y);
    sprite.zIndex = y;
  }

  private syncProps(props: PropView[]): boolean {
    const sig = props.map((p) => `${p.kind}${p.variant}@${p.col},${p.row}`).join("|");
    if (sig === this.propsSignature) return false;
    this.propsSignature = sig;
    const old = new Set(this.propSprites);
    for (let i = this.swayers.length - 1; i >= 0; i--) {
      if (old.has(this.swayers[i]?.sprite as Sprite)) this.swayers.splice(i, 1);
    }
    for (const s of this.propSprites) s.destroy();
    this.propSprites.length = 0;
    for (const p of props) {
      const c = this.center(p.col, p.row);
      const x = c.x + p.dx;
      const y = c.y + p.dy;
      const shadow = propShadow(p);
      if (shadow > 0) {
        const sh = this.sprite(groundKeys.shadow, x + 6 * shadow, y + 2 * shadow);
        sh.scale.set(shadow);
        sh.alpha = 0.55;
        this.shadows.addChild(sh);
        this.propSprites.push(sh);
      }
      const s = this.sprite(propKey(p), 0, 0);
      this.place(s, x, y);
      // Props without strong directional shading may be mirrored for variety.
      if (hash2(p.col, p.row, 99) < 0.5) s.scale.x = -1;
      this.objects.addChild(s);
      this.propSprites.push(s);
      const amp = propSway(p);
      if (amp > 0) this.swayers.push({ sprite: s, amp, x });
    }
    return true;
  }

  private syncTrees(trees: TreeView[]): boolean {
    let changed = false;
    const seen = new Set<number>();
    for (const t of trees) {
      seen.add(t.id);
      const c = this.center(t.col, t.row);
      const x = c.x + t.dx;
      const y = c.y + t.dy;
      const key = treeKey(t);
      let ts = this.trees.get(t.id);
      if (!ts) {
        const shadow = this.sprite(groundKeys.shadow, 0, 0);
        shadow.alpha = 0.55;
        this.shadows.addChild(shadow);
        const sprite = this.sprite(key, 0, 0);
        this.place(sprite, x, y);
        this.objects.addChild(sprite);
        const swayer = { sprite, amp: treeSway(t), x };
        this.swayers.push(swayer);
        ts = { sprite, shadow, swayer, key: "" };
        this.trees.set(t.id, ts);
        changed = true;
      }
      if (ts.key !== key) {
        ts.key = key;
        ts.sprite.texture = this.tex(key);
        ts.swayer.amp = treeSway(t);
        const k = treeShadow(t);
        ts.shadow.scale.set(k);
        ts.shadow.position.set(x + 6 * k, y + 2 * k);
        changed = true;
      }
      ts.sprite.scale.set(growthScale(t.growth));
    }
    for (const [id, ts] of this.trees) {
      if (seen.has(id)) continue;
      this.swayers.splice(this.swayers.indexOf(ts.swayer), 1);
      ts.sprite.destroy();
      ts.shadow.destroy();
      this.trees.delete(id);
      changed = true;
    }
    return changed;
  }

  /** Footprint sizes by building kind (from the catalog); unknown kinds are 1x1. */
  setFootprints(footprints: Record<string, [number, number]>): void {
    this.footprints = footprints;
    for (const b of this.buildings.values()) b.sig = "";
    this.syncBuildings(this.view.buildings ?? []);
    this.revealBuildings();
  }

  footprint(kind: string): [number, number] {
    return this.footprints[kind] ?? [1, 1];
  }

  /** Screen anchor of a footprint: the centre of its tiles. */
  private footprintCenter(col: number, row: number, fp: [number, number]): { x: number; y: number } {
    return this.center(col + (fp[0] - 1) / 2, row + (fp[1] - 1) / 2);
  }

  private syncBuildings(buildings: BuildingView[]): boolean {
    let changed = false;
    const seen = new Set<number>();
    for (const b of buildings) {
      seen.add(b.id);
      const fp = this.footprint(b.kind);
      const sig = `${b.kind}@${b.col},${b.row}:${fp.join("x")}`;
      let bs = this.buildings.get(b.id);
      if (bs && bs.sig === sig) continue;
      if (!bs) {
        const sprite = this.sprite(buildingKey(b.kind), 0, 0);
        this.objects.addChild(sprite);
        const light = buildingLight(b.kind);
        let glow: Sprite | null = null;
        if (light) {
          glow = new Sprite(this.tex(groundKeys.glow));
          glow.blendMode = "add";
          glow.anchor.set(0.5);
          glow.tint = light.tint;
          glow.scale.set(light.scale);
          this.fx.addChild(glow);
        }
        bs = { sprite, glow, sig: "" };
        this.buildings.set(b.id, bs);
      }
      bs.sig = sig;
      const c = this.footprintCenter(b.col, b.row, fp);
      // Buildings sit a little in front of objects on the same tile row so a
      // tree's trunk behind the footprint does not cut through the roof.
      bs.sprite.position.set(c.x, c.y);
      bs.sprite.zIndex = c.y + ((fp[0] + fp[1] - 2) * TILE_H) / 4;
      const light = buildingLight(b.kind);
      if (bs.glow && light) bs.glow.position.set(c.x, c.y - light.height);
      changed = true;
    }
    for (const [id, bs] of this.buildings) {
      if (seen.has(id)) continue;
      bs.sprite.destroy();
      bs.glow?.destroy();
      this.buildings.delete(id);
      changed = true;
    }
    return changed;
  }

  /**
   * Trees standing in front of a building turn see-through, so a small
   * building (a bench, a lantern) is never hidden in a dense forest.
   */
  private revealBuildings(): void {
    const boxes = [...this.buildings.values()].map((b) => ({ z: b.sprite.zIndex, r: spriteRect(b.sprite) }));
    for (const ts of this.trees.values()) {
      const r = spriteRect(ts.sprite);
      const hides = boxes.some((b) => ts.sprite.zIndex > b.z && overlap(r, b.r) > 0.1 * area(b.r));
      ts.sprite.alpha = hides ? SEE_THROUGH : 1;
    }
  }

  /**
   * For tests: of the least visible building, the share of its picture not
   * covered by an opaque tree in front of it (1 when there are no buildings).
   */
  buildingVisibility(): number {
    let worst = 1;
    const trees = [...this.trees.values()].filter((t) => t.sprite.alpha > 0.5).map((t) => ({ z: t.sprite.zIndex, r: spriteRect(t.sprite) }));
    for (const b of this.buildings.values()) {
      const r = spriteRect(b.sprite);
      const front = trees.filter((t) => t.z > b.sprite.zIndex && overlap(t.r, r) > 0);
      let seen = 0;
      const n = 12;
      for (let i = 0; i < n; i++) {
        for (let j = 0; j < n; j++) {
          const x = r.x0 + ((i + 0.5) / n) * (r.x1 - r.x0);
          const y = r.y0 + ((j + 0.5) / n) * (r.y1 - r.y0);
          if (!front.some((t) => x >= t.r.x0 && x <= t.r.x1 && y >= t.r.y0 && y <= t.r.y1)) seen++;
        }
      }
      worst = Math.min(worst, seen / (n * n));
    }
    return worst;
  }

  /** Tile under a point in canvas CSS pixels, or null when it is off the island. */
  tileAtScreen(x: number, y: number): { col: number; row: number } | null {
    const wx = (x - this.camera.x) / this.camera.scale;
    const wy = (y - this.camera.y) / this.camera.scale;
    const g = screenToGrid(wx, wy);
    const col = Math.round(g.col);
    const row = Math.round(g.row);
    if (col < 0 || row < 0 || col >= this.view.size || row >= this.view.size) return null;
    return { col, row };
  }

  /** The building covering a tile, if any. */
  buildingAtTile(col: number, row: number): BuildingView | null {
    for (const b of this.view.buildings ?? []) {
      const [w, h] = this.footprint(b.kind);
      if (col >= b.col && col < b.col + w && row >= b.row && row < b.row + h) return b;
    }
    return null;
  }

  /** Screen point (canvas CSS pixels) of a tile centre, for tests and tooltips. */
  tileToScreen(col: number, row: number): { x: number; y: number } {
    const c = this.center(col, row);
    return { x: c.x * this.camera.scale + this.camera.x, y: c.y * this.camera.scale + this.camera.y };
  }

  private outline(col: number, row: number, w: number, h: number, color: number, fill: number): void {
    const top = gridToScreen(col, row);
    const right = gridToScreen(col + w, row);
    const bottom = gridToScreen(col + w, row + h);
    const left = gridToScreen(col, row + h);
    this.overlay
      .poly([top.x, top.y, right.x, right.y, bottom.x, bottom.y, left.x, left.y])
      .fill({ color, alpha: fill })
      .stroke({ color, alpha: 0.9, width: 1.5 });
  }

  /** Show (or with null, hide) the placement ghost and the selected building. */
  setOverlay(ghost: Ghost | null, selected: number | null): void {
    this.overlay.clear();
    if (selected !== null) {
      const b = (this.view.buildings ?? []).find((x) => x.id === selected);
      if (b) {
        const [w, h] = this.footprint(b.kind);
        this.outline(b.col, b.row, w, h, 0xffe08a, 0.18);
      }
    }
    if (!ghost) {
      this.ghostSprite?.destroy();
      this.ghostSprite = null;
      return;
    }
    const [w, h] = ghost.footprint;
    this.outline(ghost.col, ghost.row, w, h, ghost.ok ? 0x8fe39a : 0xff7a66, 0.3);
    const key = buildingKey(ghost.kind);
    if (!this.ghostSprite) {
      this.ghostSprite = this.sprite(key, 0, 0);
      this.objects.addChild(this.ghostSprite);
    } else {
      this.ghostSprite.texture = this.tex(key);
    }
    const c = this.footprintCenter(ghost.col, ghost.row, ghost.footprint);
    this.ghostSprite.position.set(c.x, c.y);
    this.ghostSprite.zIndex = c.y + 10000; // always readable on top while placing
    this.ghostSprite.alpha = 0.6;
    this.ghostSprite.tint = ghost.ok ? 0xffffff : 0xff9a8a;
  }

  private syncAnimals(animals: AnimalView[]): void {
    const seen = new Set<number>();
    for (const a of animals) {
      seen.add(a.id);
      let as = this.animals.get(a.id);
      if (!as) {
        const shadow = this.sprite(groundKeys.shadow, 0, 0);
        shadow.alpha = 0.4;
        shadow.scale.set(a.kind === "deer" ? 0.45 : 0.25);
        this.objects.addChild(shadow);
        const sprite = this.sprite(animalKey(a.kind, 0), 0, 0);
        this.objects.addChild(sprite);
        as = { sprite, shadow, data: a, fx: a.x, fy: a.y, tx: a.x, ty: a.y, t: 0, duration: 1, phase: hash2(a.id, 3) * 10 };
        this.animals.set(a.id, as);
      }
      // Continue from wherever the animal is drawn now.
      const k = Math.min(1, as.t / as.duration);
      as.fx = as.fx + (as.tx - as.fx) * k;
      as.fy = as.fy + (as.ty - as.fy) * k;
      as.tx = a.x;
      as.ty = a.y;
      as.t = 0;
      as.duration = ANIMAL_STEP_SECONDS;
      as.data = a;
    }
    for (const [id, as] of this.animals) {
      if (seen.has(id)) continue;
      as.sprite.destroy();
      as.shadow.destroy();
      this.animals.delete(id);
    }
  }

  private updateAnimals(dt: number, t: number, motion: number): void {
    for (const as of this.animals.values()) {
      as.t += dt;
      const k = Math.min(1, as.t / as.duration);
      const x = as.fx + (as.tx - as.fx) * k;
      const y = as.fy + (as.ty - as.fy) * k;
      const p = this.tilePoint(x, y);
      const moving = k < 1 && Math.hypot(as.tx - as.fx, as.ty - as.fy) > 0.02;
      const kind = as.data.kind;
      const asleep = as.data.activity.state === "sleep";
      // Walk cycle while moving; rabbits hop, birds flap.
      const speed = kind === "bird" ? 9 : kind === "rabbit" ? 4 : 3;
      const frame = moving && !asleep ? Math.floor((t + as.phase) * speed * motion) % 2 : 0;
      as.sprite.texture = this.tex(animalKey(kind, frame));
      const hop = kind === "rabbit" && moving ? Math.abs(Math.sin((t + as.phase) * Math.PI * 2)) * 3 : 0;
      const fly = kind === "bird" ? (moving ? 26 + Math.sin(t * 2 + as.phase) * 4 : 0) : 0;
      // Face the direction of travel (screen x grows with col - row).
      const sx = as.tx - as.ty - (as.fx - as.fy);
      if (Math.abs(sx) > 0.01) as.sprite.scale.x = sx < 0 ? -1 : 1;
      as.sprite.position.set(p.x, p.y - hop - fly);
      as.sprite.zIndex = p.y;
      as.sprite.alpha = asleep ? 0.9 : 1;
      as.shadow.position.set(p.x + 2, p.y + 1);
      as.shadow.zIndex = p.y - 0.5;
      as.shadow.alpha = fly > 0 ? 0.15 : 0.4;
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
    this.camera = cam;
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
    this.updateAnimals(dt, t, motion);

    if (this.fx.visible) {
      const glow = this.light.nightGlow;
      let i = 0;
      for (const b of this.buildings.values()) {
        if (b.glow) b.glow.alpha = glow * (0.75 + 0.25 * Math.sin(t * 2.1 + i++ * 1.7));
      }
      for (const f of this.fireflies) {
        const a = t * f.speed * motion + f.phase;
        f.sprite.position.set(f.cx + Math.sin(a) * 30 + Math.sin(a * 2.3) * 8, f.cy + Math.cos(a * 0.7) * 10 - Math.abs(Math.sin(a * 1.3)) * 14);
        f.sprite.alpha = glow * (0.35 + 0.65 * Math.max(0, Math.sin(a * 3.1 + f.phase)));
      }
    }
  }

  /** Number of display objects, for the diagnostics overlay. */
  stats(): { objects: number; swaying: number; water: number; animals: number; buildings: number; buildingVisibility: number; seeThroughTrees: number } {
    return {
      objects: this.objects.children.length,
      swaying: this.swayers.length,
      water: this.waterSprites.length,
      animals: this.animals.size,
      buildings: this.buildings.size,
      buildingVisibility: this.buildingVisibility(),
      seeThroughTrees: [...this.trees.values()].filter((t) => t.sprite.alpha < 1).length,
    };
  }
}
