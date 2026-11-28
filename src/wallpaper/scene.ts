/**
 * PHASE 0 PLACEHOLDER SCENE.
 *
 * This exists only to prove that the wallpaper layer animates smoothly at a
 * capped frame rate. It is procedurally drawn vector art, not the product's
 * art direction; Phase 1 replaces it with the asset pipeline described in
 * docs/implementation-plan.md.
 */
import { Container, Graphics } from "pixi.js";
import { daylightAt } from "./daylight";
import { depthKey, gridToScreen, hash2, TILE_H, TILE_W } from "./iso";

const GRID = 14;

interface Swayer {
  node: Container;
  phase: number;
  amp: number;
}

function mix(a: number, b: number, t: number): number {
  const ar = (a >> 16) & 255, ag = (a >> 8) & 255, ab = a & 255;
  const br = (b >> 16) & 255, bg = (b >> 8) & 255, bb = b & 255;
  const r = Math.round(ar + (br - ar) * t);
  const g = Math.round(ag + (bg - ag) * t);
  const bl = Math.round(ab + (bb - ab) * t);
  return (r << 16) | (g << 8) | bl;
}

/** The stream runs diagonally through the clearing. */
function isWater(col: number, row: number): boolean {
  const center = 3 + Math.round(Math.sin(col * 0.55) * 1.2) + Math.floor(col * 0.45);
  return row === center || row === center + 1;
}

export class PlaceholderScene {
  readonly root = new Container();
  private readonly sky = new Graphics();
  private readonly world = new Container();
  private readonly water = new Graphics();
  private readonly tint = new Graphics();
  private readonly swayers: Swayer[] = [];
  private readonly waterTiles: { col: number; row: number }[] = [];
  private width = 0;
  private height = 0;
  private time = 0;

  constructor() {
    this.root.addChild(this.sky, this.world, this.tint);
    this.world.sortableChildren = true;
    this.buildGround();
    this.buildObjects();
  }

  private buildGround(): void {
    const ground = new Graphics();
    ground.zIndex = -1;
    for (let r = 0; r < GRID; r++) {
      for (let c = 0; c < GRID; c++) {
        const p = gridToScreen(c, r);
        if (isWater(c, r)) {
          this.waterTiles.push({ col: c, row: r });
          continue;
        }
        const v = hash2(c, r);
        const grass = mix(0x6f8f55, 0x86a061, v * 0.7);
        ground
          .poly([p.x, p.y, p.x + TILE_W / 2, p.y + TILE_H / 2, p.x, p.y + TILE_H, p.x - TILE_W / 2, p.y + TILE_H / 2])
          .fill(grass);
      }
    }
    // Soil edges on the two front faces of the diorama.
    const depth = 22;
    for (let i = 0; i < GRID; i++) {
      const a = gridToScreen(i, GRID - 1);
      ground
        .poly([a.x - TILE_W / 2, a.y + TILE_H / 2, a.x, a.y + TILE_H, a.x, a.y + TILE_H + depth, a.x - TILE_W / 2, a.y + TILE_H / 2 + depth])
        .fill(mix(0x5c4633, 0x4f3c2c, hash2(i, 99)));
      const b = gridToScreen(GRID - 1, i);
      ground
        .poly([b.x, b.y + TILE_H, b.x + TILE_W / 2, b.y + TILE_H / 2, b.x + TILE_W / 2, b.y + TILE_H / 2 + depth, b.x, b.y + TILE_H + depth])
        .fill(mix(0x46362a, 0x3d2f24, hash2(i, 77)));
    }
    this.world.addChild(ground);
    this.water.zIndex = -0.5;
    this.world.addChild(this.water);
  }

  private buildObjects(): void {
    for (let r = 0; r < GRID; r++) {
      for (let c = 0; c < GRID; c++) {
        if (isWater(c, r) || isWater(c, r - 1) || isWater(c, r + 1)) continue;
        const v = hash2(c, r, 7);
        const p = gridToScreen(c, r);
        if (v < 0.16) this.addTree(p.x, p.y + TILE_H / 2, depthKey(c, r, 1), hash2(c, r, 3));
        else if (v < 0.2) this.addRock(p.x, p.y + TILE_H / 2, depthKey(c, r, 1));
        else if (v < 0.3) this.addFlowers(p.x, p.y + TILE_H / 2, depthKey(c, r, 1), v);
      }
    }
  }

  private addTree(x: number, y: number, z: number, size: number): void {
    const s = 0.75 + size * 0.6;
    const tree = new Container();
    tree.position.set(x, y);
    tree.zIndex = z;
    const shadow = new Graphics().ellipse(10 * s, 2, 26 * s, 9 * s).fill({ color: 0x1d2a18, alpha: 0.28 });
    const trunk = new Graphics().rect(-4 * s, -34 * s, 8 * s, 34 * s).fill(0x6b4e36);
    const crown = new Container();
    crown.position.set(0, -34 * s);
    const layers: [number, number, number][] = [
      [0, 30, 0x3f6b45],
      [-14, 24, 0x4d7d4f],
      [-28, 17, 0x5f8f5a],
    ];
    for (const [dy, rad, col] of layers) {
      crown.addChild(new Graphics().ellipse(0, dy * s, rad * s, rad * 0.78 * s).fill(col));
      // light from the upper left
      crown.addChild(
        new Graphics().ellipse(-rad * 0.3 * s, (dy - rad * 0.25) * s, rad * 0.45 * s, rad * 0.32 * s).fill({ color: 0xb5d38f, alpha: 0.18 }),
      );
    }
    tree.addChild(shadow, trunk, crown);
    this.world.addChild(tree);
    this.swayers.push({ node: crown, phase: size * 10, amp: 0.025 + size * 0.02 });
  }

  private addRock(x: number, y: number, z: number): void {
    const g = new Graphics();
    g.position.set(x, y);
    g.zIndex = z;
    g.ellipse(4, 2, 14, 5).fill({ color: 0x1d2a18, alpha: 0.25 });
    g.poly([-12, 0, -8, -10, 4, -13, 12, -4, 10, 2, -6, 4]).fill(0x8a8a80);
    g.poly([-8, -10, 4, -13, 2, -6, -6, -4]).fill(0xa3a399);
    this.world.addChild(g);
  }

  private addFlowers(x: number, y: number, z: number, v: number): void {
    const g = new Graphics();
    g.position.set(x, y);
    g.zIndex = z;
    const colors = [0xe8d8a8, 0xd9a2a8, 0xc8b8e0];
    for (let i = 0; i < 5; i++) {
      const fx = (hash2(i, v * 1000) - 0.5) * 30;
      const fy = (hash2(v * 1000, i) - 0.5) * 12;
      g.rect(fx - 0.5, fy - 6, 1, 6).fill(0x55703f);
      g.circle(fx, fy - 7, 2.2).fill(colors[i % colors.length] ?? 0xffffff);
    }
    this.world.addChild(g);
  }

  resize(width: number, height: number, worldScale: number): void {
    this.width = width;
    this.height = height;
    // Fit the diorama to ~55% of the shorter dimension, scaled by DPI.
    const span = GRID * TILE_W;
    const fit = Math.min((width * 0.62) / span, (height * 0.95) / (GRID * TILE_H + 40));
    const scale = Math.max(0.5, Math.min(fit, 2.2 * worldScale));
    this.world.scale.set(scale);
    this.world.position.set(width / 2, height * 0.5 - (GRID * TILE_H * scale) / 2);
    this.drawSky();
  }

  private drawSky(): void {
    const { sun, warmth } = daylightAt(new Date());
    const top = mix(mix(0x101826, 0x9db9c9, sun), 0xc98f6a, warmth * 0.35);
    const bottom = mix(mix(0x1d2a33, 0xdfe6d5, sun), 0xe8b48a, warmth * 0.45);
    this.sky.clear();
    const bands = 24;
    for (let i = 0; i < bands; i++) {
      this.sky
        .rect(0, (this.height * i) / bands, this.width, this.height / bands + 1)
        .fill(mix(top, bottom, i / (bands - 1)));
    }
    this.tint.clear();
    this.tint.rect(0, 0, this.width, this.height).fill({ color: 0x0b1530, alpha: (1 - sun) * 0.45 });
  }

  /** Advance animation; `dt` in seconds. */
  update(dt: number, reducedMotion: boolean): void {
    this.time += dt;
    const motion = reducedMotion ? 0.25 : 1;
    for (const s of this.swayers) {
      s.node.rotation = Math.sin(this.time * 0.9 + s.phase) * s.amp * motion;
    }
    this.water.clear();
    for (const { col, row } of this.waterTiles) {
      const p = gridToScreen(col, row);
      const shimmer = (Math.sin(this.time * 1.6 * motion + col * 0.8 + row * 0.5) + 1) / 2;
      this.water
        .poly([p.x, p.y, p.x + TILE_W / 2, p.y + TILE_H / 2, p.x, p.y + TILE_H, p.x - TILE_W / 2, p.y + TILE_H / 2])
        .fill(mix(0x4f7f8f, 0x6f9fae, shimmer * 0.6));
      this.water.ellipse(p.x + Math.sin(this.time * motion + col) * 8, p.y + TILE_H / 2, 7, 1.4).fill({ color: 0xe6f2f2, alpha: 0.25 * shimmer });
    }
    // Re-evaluate the sky once a minute is plenty.
    if (Math.floor(this.time / 60) !== Math.floor((this.time - dt) / 60)) this.drawSky();
  }
}
