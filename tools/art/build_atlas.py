#!/usr/bin/env python3
"""
Living Worlds in-house art generator (art set "forest-v0").

Every sprite is drawn procedurally from the palette and rules in
docs/style-guide.md, supersampled 4x for smooth edges, then packed into
texture atlases at 1x and 2x in the PixiJS/TexturePacker JSON format:

    public/atlases/forest@1x.{png,json}
    public/atlases/forest@2x.{png,json}
    assets/manifest.json          (key, anchor, size, status of every sprite)

Run from the repo root:  python3 tools/art/build_atlas.py
Requires Pillow. The output is committed, so the app build does not need Python.
All art produced here is original and owned by the project (see assets/LICENSE.md).
"""
from __future__ import annotations

import json
import math
import random
from dataclasses import dataclass, field
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
SS = 4  # supersampling factor on top of the 2x target
BASE = 2  # the master resolution is 2x; 1x is a downscale of it
U = SS * BASE  # drawing pixels per 1x unit

TILE_W, TILE_H = 64, 32
TILE_GROW = 2.0
CLIFF = 24  # height of the soil face under the front edge tiles, 1x px


def hexc(h: str, a: int = 255) -> tuple[int, int, int, int]:
    h = h.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)


def mix(c1, c2, t: float):
    return tuple(round(a + (b - a) * t) for a, b in zip(c1, c2))


# ---------------------------------------------------------------- palette
# Keep in sync with docs/style-guide.md and src/render/palette.ts.
P = {
    "grass": hexc("#7fa35a"),
    "grass_light": hexc("#9dbd6a"),
    "grass_dark": hexc("#62874a"),
    "grass_deep": hexc("#4f7340"),
    "soil": hexc("#7a5a3e"),
    "soil_dark": hexc("#5b4230"),
    "soil_deep": hexc("#3f2e22"),
    "soil_light": hexc("#94704d"),
    "water": hexc("#4f8fa0"),
    "water_deep": hexc("#3b6f80"),
    "water_light": hexc("#86bcc4"),
    "foam": hexc("#e6f2ee"),
    "bark": hexc("#6b4c35"),
    "bark_dark": hexc("#4a3424"),
    "bark_light": hexc("#8c6847"),
    "oak_dark": hexc("#3d6a3e"),
    "oak_mid": hexc("#52864c"),
    "oak_light": hexc("#77a75d"),
    "oak_hi": hexc("#b2d388"),
    "pine_dark": hexc("#2c5240"),
    "pine_mid": hexc("#3c6b50"),
    "pine_light": hexc("#5a8c63"),
    "pine_hi": hexc("#8fbb82"),
    "birch_bark": hexc("#ebe5d6"),
    "birch_mark": hexc("#3b3631"),
    "birch_dark": hexc("#6f9a45"),
    "birch_mid": hexc("#8db85a"),
    "birch_light": hexc("#b2d273"),
    "birch_hi": hexc("#dcebaa"),
    "rock": hexc("#8b8a82"),
    "rock_light": hexc("#b3b0a5"),
    "rock_dark": hexc("#64635d"),
    "moss": hexc("#7a9a4f"),
    "flower_yellow": hexc("#f1dc95"),
    "flower_pink": hexc("#e6a4ae"),
    "flower_lilac": hexc("#c4b4e4"),
    "flower_white": hexc("#f5f1e6"),
    "mushroom": hexc("#c9573f"),
    "mushroom_cap_hi": hexc("#e88a6a"),
    "stem": hexc("#efe6d2"),
    "reed": hexc("#8aa25a"),
    "reed_dark": hexc("#5f7a3e"),
    "reed_head": hexc("#7b5636"),
    "shadow": (22, 36, 22, 255),
}


# ---------------------------------------------------------------- canvas
@dataclass
class Sprite:
    key: str
    image: Image.Image  # at 2x master resolution
    anchor: tuple[float, float]  # normalised, the ground-contact point
    tags: list[str] = field(default_factory=list)


class Canvas:
    """Draws in 1x units; stores pixels at U per unit."""

    def __init__(self, w: float, h: float, ox: float, oy: float):
        self.w, self.h = w, h
        self.ox, self.oy = ox, oy  # origin (anchor) in 1x units
        self.img = Image.new("RGBA", (round(w * U), round(h * U)), (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.img)

    def p(self, x: float, y: float) -> tuple[float, float]:
        return ((x + self.ox) * U, (y + self.oy) * U)

    def poly(self, pts, fill):
        self.d.polygon([self.p(x, y) for x, y in pts], fill=fill)

    def ellipse(self, cx, cy, rx, ry, fill):
        x0, y0 = self.p(cx - rx, cy - ry)
        x1, y1 = self.p(cx + rx, cy + ry)
        self.d.ellipse([x0, y0, x1, y1], fill=fill)

    def line(self, pts, fill, width):
        self.d.line([self.p(x, y) for x, y in pts], fill=fill, width=max(1, round(width * U)), joint="curve")

    def layer(self) -> "Canvas":
        c = Canvas(self.w, self.h, self.ox, self.oy)
        return c

    def paste(self, other: "Canvas", alpha: float = 1.0):
        src = other.img
        if alpha < 1:
            a = src.getchannel("A").point(lambda v: round(v * alpha))
            src = src.copy()
            src.putalpha(a)
        self.img.alpha_composite(src)

    def finish(self, key: str, tags=()) -> Sprite:
        img = self.img.resize((round(self.w * BASE), round(self.h * BASE)), Image.BOX)
        return Sprite(key, img, (self.ox / self.w, self.oy / self.h), list(tags))


def diamond(cx=0.0, cy=0.0, w=TILE_W, h=TILE_H, grow=0.0):
    hw, hh = w / 2 + grow, h / 2 + grow / 2
    return [(cx, cy - hh), (cx + hw, cy), (cx, cy + hh), (cx - hw, cy)]


def in_diamond(x, y, w=TILE_W, h=TILE_H, margin=0.0):
    return abs(x) / (w / 2 - margin) + abs(y) / (h / 2 - margin / 2) <= 1


# ---------------------------------------------------------------- ground
def tile_canvas() -> Canvas:
    # Anchor at the tile centre. The canvas has a 2 px margin and the diamond grows
    # by TILE_GROW, so the opaque part of each tile covers its neighbours'
    # anti-aliased edges and no background shows through the seams.
    return Canvas(TILE_W + 4, TILE_H + 4, TILE_W / 2 + 2, TILE_H / 2 + 2)


def grass_tile(variant: int) -> Sprite:
    rng = random.Random(100 + variant)
    c = tile_canvas()
    c.poly(diamond(grow=TILE_GROW), P["grass"])
    # broad soft patches keep the tiling from reading as a grid
    # Large-scale variation comes from soft patches the renderer scatters across
    # tiles (fx/soft); inside a tile only small details, kept off the edges.
    patches = c.layer()
    for _ in range(3):
        x, y = rng.uniform(-12, 12), rng.uniform(-5, 5)
        col = rng.choice([P["grass_light"], P["grass_dark"]])
        patches.ellipse(x, y, rng.uniform(4, 8), rng.uniform(2, 3.5), col)
    patches.img = patches.img.filter(ImageFilter.GaussianBlur(3 * U))
    c.paste(patches, 0.3)
    # blades: short strokes, light on the upper left side of each tuft
    for _ in range(26 + variant * 3):
        x, y = rng.uniform(-28, 28), rng.uniform(-13, 13)
        if not in_diamond(x, y, margin=6):
            continue
        dark = rng.random() < 0.55
        col = P["grass_deep"] if dark else P["grass_light"]
        lean = rng.uniform(-1.2, 0.6)
        c.line([(x, y), (x + lean, y - rng.uniform(1.6, 3.2))], col, 0.55)
    if variant == 3:  # a few tiny flowers
        for _ in range(4):
            x, y = rng.uniform(-18, 18), rng.uniform(-7, 7)
            c.ellipse(x, y, 0.9, 0.7, rng.choice([P["flower_yellow"], P["flower_white"]]))
    c.img = clip_to(c.img, diamond_mask(c, grow=TILE_GROW))
    return c.finish(f"ground/grass-{variant}", ["ground"])


def diamond_mask(c: Canvas, grow: float) -> Image.Image:
    m = Image.new("L", c.img.size, 0)
    ImageDraw.Draw(m).polygon([c.p(x, y) for x, y in diamond(grow=grow)], fill=255)
    return m


def clip_to(img: Image.Image, mask: Image.Image) -> Image.Image:
    out = img.copy()
    out.putalpha(ImageChops.multiply(img.getchannel("A"), mask))
    return out


def water_tile(frame: int, frames: int) -> Sprite:
    c = tile_canvas()
    c.poly(diamond(grow=TILE_GROW), P["water"])
    # Uniform base colour: any shading inside the tile would show the grid.
    # ripples drift along the stream; positions wrap so the cycle loops
    rng = random.Random(7)
    phase = frame / frames
    rip = c.layer()
    for i in range(7):
        bx, by = rng.uniform(-26, 26), rng.uniform(-11, 11)
        x = ((bx + phase * 16 + 32) % 64) - 32
        y = by + math.sin((phase + i * 0.37) * math.tau) * 0.8
        if not in_diamond(x, y, margin=5):
            continue
        a = 0.5 + 0.5 * math.sin((phase + i * 0.21) * math.tau)
        rip.line([(x - 3.2, y), (x + 3.2, y)], P["water_light"] if i % 2 else P["foam"], 0.7)
        if a < 0.35:
            continue
    c.paste(rip, 0.55)
    c.img = clip_to(c.img, diamond_mask(c, grow=TILE_GROW))
    return c.finish(f"ground/water-{frame}", ["ground", "water"])


def bank_overlay(edge: str) -> Sprite:
    """Drawn on a water tile where the neighbour across `edge` is land.

    Back edges (nw, ne) show a soil wall dropping to the water; front edges
    (sw, se) show a thin foam line. The water surface reads as lower than the grass.
    """
    c = tile_canvas()
    top, right, bottom, left = diamond()
    a, b = {"nw": (left, top), "ne": (top, right), "sw": (left, bottom), "se": (bottom, right)}[edge]
    if edge in ("nw", "ne"):
        drop = 4.0
        c.poly([a, b, (b[0], b[1] + drop), (a[0], a[1] + drop)], P["soil_dark"] if edge == "ne" else P["soil"])
        c.line([(a[0], a[1] + drop), (b[0], b[1] + drop)], P["foam"], 0.6)
        c.line([a, b], P["grass_deep"], 0.9)
    else:
        inset = 1.6
        ax, ay = a[0] * 0.92, a[1] * 0.92 - inset * (1 if edge == "sw" else 1)
        bx, by = b[0] * 0.92, b[1] * 0.92 - inset
        c.line([(ax, ay), (bx, by)], P["foam"], 0.8)
    return c.finish(f"ground/bank-{edge}", ["ground", "overlay"])


def cliff_face(side: str, variant: int) -> Sprite:
    """The soil face under a front edge tile. Anchor = the tile centre, like tiles."""
    rng = random.Random(300 + variant * 7 + (0 if side == "left" else 50))
    c = Canvas(TILE_W, TILE_H + CLIFF, TILE_W / 2, TILE_H / 2)
    top, right, bottom, left = diamond()
    if side == "left":
        a, b = left, bottom
        base, dark = P["soil"], P["soil_dark"]
    else:
        a, b = bottom, right
        base, dark = P["soil_dark"], P["soil_deep"]
    face = [(a[0] - 0.4, a[1]), (b[0] + 0.4, b[1]), (b[0] + 0.4, b[1] + CLIFF), (a[0] - 0.4, a[1] + CLIFF)]
    c.poly(face, base)
    strata = c.layer()
    for i in range(3):
        t = (i + 1) / 4 + rng.uniform(-0.04, 0.04)
        y0, y1 = a[1] + CLIFF * t, b[1] + CLIFF * t
        strata.line([(a[0], y0), (b[0], y1)], dark, 1.3)
    for _ in range(5):  # pebbles
        t = rng.uniform(0.1, 0.9)
        x = a[0] + (b[0] - a[0]) * t
        y = a[1] + (b[1] - a[1]) * t + rng.uniform(5, CLIFF - 3)
        strata.ellipse(x, y, 1.4, 1.0, P["rock_dark"] if side == "right" else P["soil_light"])
    c.paste(strata, 0.8)
    # roots and a grass lip hanging over the edge
    for _ in range(3):
        t = rng.uniform(0.15, 0.85)
        x = a[0] + (b[0] - a[0]) * t
        y = a[1] + (b[1] - a[1]) * t
        c.line([(x, y), (x + rng.uniform(-1, 1), y + rng.uniform(4, 9))], P["bark_dark"], 0.5)
    c.poly([(a[0] - 0.4, a[1] - 0.6), (b[0] + 0.4, b[1] - 0.6), (b[0] + 0.4, b[1] + 2.2), (a[0] - 0.4, a[1] + 2.2)], P["grass_deep"])
    shade = c.layer()
    shade.poly([(a[0], a[1] + CLIFF * 0.55), (b[0], b[1] + CLIFF * 0.55), (b[0], b[1] + CLIFF), (a[0], a[1] + CLIFF)], (0, 0, 0, 255))
    shade.img = shade.img.filter(ImageFilter.GaussianBlur(3 * U))
    c.paste(shade, 0.25)
    m = Image.new("L", c.img.size, 0)
    ImageDraw.Draw(m).polygon([c.p(x, y) for x, y in face], fill=255)
    c.img = clip_to(c.img, m)
    return c.finish(f"ground/cliff-{side}-{variant}", ["ground", "cliff"])


# ---------------------------------------------------------------- objects
def leaf_cluster(c: Canvas, rng, cx, cy, rx, ry, cols, blobs, hi):
    """A crown made of overlapping blobs, shaded dark (back) to light (front, top-left)."""
    dark, mid, light = cols
    base = c.layer()
    for _ in range(blobs):
        a = rng.uniform(0, math.tau)
        r = math.sqrt(rng.random())
        x, y = cx + math.cos(a) * rx * 0.6 * r, cy + math.sin(a) * ry * 0.6 * r
        s = rng.uniform(0.38, 0.55)
        base.ellipse(x, y, rx * s, ry * s, dark)
    c.paste(base)
    midl = c.layer()
    for _ in range(blobs):
        a = rng.uniform(math.pi * 0.9, math.pi * 1.9)  # biased to the upper left
        r = math.sqrt(rng.random()) * 0.55
        x, y = cx + math.cos(a) * rx * r - rx * 0.06, cy + math.sin(a) * ry * r - ry * 0.08
        s = rng.uniform(0.3, 0.45)
        midl.ellipse(x, y, rx * s, ry * s, mid)
    c.paste(midl)
    lit = c.layer()
    for _ in range(max(3, blobs // 2)):
        a = rng.uniform(math.pi * 1.0, math.pi * 1.6)
        r = rng.uniform(0.25, 0.6)
        x, y = cx + math.cos(a) * rx * r, cy + math.sin(a) * ry * r
        s = rng.uniform(0.16, 0.26)
        lit.ellipse(x, y, rx * s, ry * s * 0.9, light)
    c.paste(lit)
    glow = c.layer()
    glow.ellipse(cx - rx * 0.35, cy - ry * 0.38, rx * 0.32, ry * 0.22, hi)
    glow.img = glow.img.filter(ImageFilter.GaussianBlur(rx * 0.15 * U))
    c.paste(glow, 0.55)
    # occlusion under the crown
    occ = c.layer()
    occ.ellipse(cx + rx * 0.15, cy + ry * 0.45, rx * 0.7, ry * 0.3, (10, 25, 15, 255))
    occ.img = occ.img.filter(ImageFilter.GaussianBlur(rx * 0.2 * U))
    occ.img = clip_to(occ.img, c.img.getchannel("A"))
    c.paste(occ, 0.35)


def trunk(c: Canvas, rng, h, w_base, w_top, cols, lean=0.0, marks=None):
    base, dark, light = cols
    pts = [(-w_base / 2, 0), (w_base / 2, 0), (w_top / 2 + lean, -h), (-w_top / 2 + lean, -h)]
    c.poly(pts, base)
    # right side in shade (light comes from the top left)
    c.poly([(w_base * 0.1, 0), (w_base / 2, 0), (w_top / 2 + lean, -h), (w_top * 0.1 + lean, -h)], dark)
    c.line([(-w_base * 0.28, -1), (-w_top * 0.25 + lean, -h + 1)], light, max(0.5, w_base * 0.12))
    if marks:
        for _ in range(int(h / 5)):
            y = -rng.uniform(2, h - 2)
            t = -y / h
            wx = w_base + (w_top - w_base) * t
            x0 = -wx / 2 + lean * t + rng.uniform(0, wx * 0.4)
            c.line([(x0, y), (x0 + wx * rng.uniform(0.2, 0.45), y + 0.3)], marks, 0.7)
    # root flare
    c.ellipse(-w_base * 0.55, -0.4, w_base * 0.3, 1.0, base)
    c.ellipse(w_base * 0.55, -0.4, w_base * 0.3, 1.0, dark)


STAGES = ["sapling", "young", "mature", "ancient"]
STAGE_SCALE = {"sapling": 0.36, "young": 0.6, "mature": 0.85, "ancient": 1.12}


def oak(stage: str) -> Sprite:
    s = STAGE_SCALE[stage]
    rng = random.Random(f"oak-{stage}")
    w, h = 110 * s + 16, 150 * s + 14
    c = Canvas(w, h, w / 2, h - 6)
    th = 62 * s
    trunk(c, rng, th, 11 * s + 2, 6 * s + 1.5, (P["bark"], P["bark_dark"], P["bark_light"]))
    if stage in ("mature", "ancient"):  # branches into the crown
        c.line([(0, -th * 0.75), (-14 * s, -th - 8 * s)], P["bark"], 3 * s)
        c.line([(1, -th * 0.8), (15 * s, -th - 6 * s)], P["bark_dark"], 2.6 * s)
    cols = (P["oak_dark"], P["oak_mid"], P["oak_light"])
    leaf_cluster(c, rng, 0, -th - 22 * s, 48 * s, 40 * s, cols, 10 + int(10 * s), P["oak_hi"])
    if stage == "ancient":
        leaf_cluster(c, rng, -30 * s, -th - 6 * s, 22 * s, 18 * s, cols, 7, P["oak_hi"])
        leaf_cluster(c, rng, 28 * s, -th - 4 * s, 22 * s, 17 * s, cols, 7, P["oak_hi"])
    return c.finish(f"tree/oak-{stage}", ["tree", "sway"])


def pine(stage: str) -> Sprite:
    s = STAGE_SCALE[stage]
    rng = random.Random(f"pine-{stage}")
    w, h = 80 * s + 14, 178 * s + 14
    c = Canvas(w, h, w / 2, h - 6)
    th = 24 * s
    trunk(c, rng, th + 10 * s, 8 * s + 2, 5 * s + 1, (P["bark"], P["bark_dark"], P["bark_light"]))
    tiers = 3 + (1 if stage in ("mature", "ancient") else 0) + (1 if stage == "ancient" else 0)
    top = -170 * s
    bottom = -th + 2
    for i in range(tiers):
        t = i / tiers
        y_base = bottom + (top - bottom) * t * 0.82
        y_tip = y_base - (top - bottom) * -0.42 * (1 - t * 0.35)
        half = 36 * s * (1 - t * 0.62)
        tier = [(-half, y_base), (0, y_tip), (half, y_base)]
        # jagged lower edge
        jag = []
        n = 7
        for k in range(n + 1):
            x = -half + 2 * half * k / n
            jag.append((x, y_base + (2.6 * s if k % 2 else -0.6 * s)))
        c.poly([tier[1]] + jag, P["pine_dark"])
        c.poly([tier[1], (-half * 0.95, y_base - 1.5 * s), (half * 0.05, y_base - 3 * s)], P["pine_mid"])
        c.poly([tier[1], (-half * 0.62, y_base - 4 * s), (-half * 0.18, y_base - 5.5 * s)], P["pine_light"])
    hi = c.layer()
    hi.ellipse(-8 * s, top * 0.6, 8 * s, 30 * s, P["pine_hi"])
    hi.img = hi.img.filter(ImageFilter.GaussianBlur(6 * s * U))
    hi.img = clip_to(hi.img, c.img.getchannel("A"))
    c.paste(hi, 0.45)
    return c.finish(f"tree/pine-{stage}", ["tree", "sway"])


def birch(stage: str) -> Sprite:
    s = STAGE_SCALE[stage]
    rng = random.Random(f"birch-{stage}")
    w, h = 84 * s + 16, 168 * s + 14
    c = Canvas(w, h, w / 2, h - 6)
    th = 92 * s
    trunk(c, rng, th, 7 * s + 1.5, 4 * s + 1, (P["birch_bark"], mix(P["birch_bark"], P["rock_dark"], 0.35), (255, 255, 250, 255)),
          lean=2 * s, marks=P["birch_mark"])
    cols = (P["birch_dark"], P["birch_mid"], P["birch_light"])
    leaf_cluster(c, rng, 2 * s, -th - 18 * s, 30 * s, 40 * s, cols, 9 + int(8 * s), P["birch_hi"])
    if stage in ("mature", "ancient"):
        leaf_cluster(c, rng, -16 * s, -th + 8 * s, 15 * s, 18 * s, cols, 6, P["birch_hi"])
        leaf_cluster(c, rng, 19 * s, -th + 2 * s, 14 * s, 17 * s, cols, 6, P["birch_hi"])
    return c.finish(f"tree/birch-{stage}", ["tree", "sway"])


def rock(variant: int) -> Sprite:
    rng = random.Random(500 + variant)
    size = [1.0, 0.7, 1.35][variant]
    w, h = 40 * size + 6, 30 * size + 6
    c = Canvas(w, h, w / 2, h - 5)
    n = 8
    pts = []
    for k in range(n):
        a = math.pi + k / (n - 1) * math.pi
        r = rng.uniform(0.85, 1.1)
        pts.append((math.cos(a) * 16 * size * r, math.sin(a) * 18 * size * r * 0.85))
    pts += [(15 * size, 2), (-15 * size, 2)]
    c.poly(pts, P["rock"])
    # facet lit from the upper left
    c.poly([pts[1], pts[2], pts[3], pts[4], (0, -4 * size), (-10 * size, -2 * size)], P["rock_light"])
    c.poly([pts[5], pts[6], pts[7], (15 * size, 2), (2 * size, 1), (0, -4 * size)], P["rock_dark"])
    if variant != 1:
        moss = c.layer()
        moss.ellipse(-4 * size, -11 * size, 8 * size, 3 * size, P["moss"])
        moss.img = clip_to(moss.img, c.img.getchannel("A"))
        c.paste(moss, 0.8)
    return c.finish(f"prop/rock-{variant}", ["prop"])


def bush(variant: int) -> Sprite:
    rng = random.Random(600 + variant)
    s = [1.0, 0.75][variant]
    w, h = 48 * s + 8, 36 * s + 8
    c = Canvas(w, h, w / 2, h - 4)
    leaf_cluster(c, rng, 0, -13 * s, 22 * s, 15 * s, (P["oak_dark"], P["oak_mid"], P["oak_light"]), 9, P["oak_hi"])
    if variant == 0:
        for _ in range(5):
            c.ellipse(rng.uniform(-14, 14) * s, rng.uniform(-22, -6) * s, 1.4, 1.4, P["flower_pink"])
    return c.finish(f"prop/bush-{variant}", ["prop", "sway"])


def flowers(variant: int) -> Sprite:
    rng = random.Random(700 + variant)
    col = [P["flower_yellow"], P["flower_pink"], P["flower_lilac"]][variant]
    c = Canvas(40, 22, 20, 15)
    for _ in range(9):
        x, y = rng.uniform(-14, 14), rng.uniform(-4, 4)
        if not in_diamond(x, y, 34, 12):
            continue
        hgt = rng.uniform(4, 8)
        c.line([(x, y), (x + rng.uniform(-0.8, 0.8), y - hgt)], P["grass_deep"], 0.6)
        c.ellipse(x, y - hgt, 1.8, 1.5, col)
        c.ellipse(x - 0.5, y - hgt - 0.5, 0.7, 0.6, P["flower_white"])
    return c.finish(f"prop/flowers-{variant}", ["prop", "sway"])


def mushrooms() -> Sprite:
    rng = random.Random(800)
    c = Canvas(26, 20, 13, 15)
    for x, size in ((-5, 1.0), (3, 0.75), (8, 0.55)):
        y = rng.uniform(-1, 1)
        c.line([(x, y), (x, y - 5 * size)], P["stem"], 1.6 * size)
        c.ellipse(x, y - 5.5 * size, 4 * size, 2.6 * size, P["mushroom"])
        c.ellipse(x - 1.2 * size, y - 6.3 * size, 1.6 * size, 0.9 * size, P["mushroom_cap_hi"])
        c.ellipse(x + 1 * size, y - 5.6 * size, 0.6, 0.5, P["flower_white"])
    return c.finish("prop/mushrooms", ["prop"])


def reeds() -> Sprite:
    rng = random.Random(900)
    c = Canvas(30, 40, 15, 34)
    for i in range(9):
        x = rng.uniform(-10, 10)
        hgt = rng.uniform(16, 28)
        bend = rng.uniform(-3, 3)
        c.line([(x, 0), (x + bend * 0.5, -hgt * 0.5), (x + bend, -hgt)], P["reed_dark"] if i % 2 else P["reed"], 0.8)
        if i % 3 == 0:
            c.ellipse(x + bend, -hgt - 2, 1.1, 3, P["reed_head"])
    return c.finish("prop/reeds", ["prop", "sway"])


def log() -> Sprite:
    c = Canvas(56, 24, 28, 18)
    a, b = (-22, 2), (20, -8)
    c.line([a, b], P["bark_dark"], 8)
    c.line([(a[0], a[1] - 1.6), (b[0], b[1] - 1.6)], P["bark"], 5)
    c.line([(a[0] + 2, a[1] - 3), (b[0] - 2, b[1] - 3)], P["bark_light"], 1.2)
    c.ellipse(b[0] + 1, b[1], 3.6, 4.2, P["soil_light"])
    c.ellipse(b[0] + 1, b[1], 2.0, 2.4, P["bark_light"])
    moss = c.layer()
    moss.ellipse(-6, -6, 7, 2, P["moss"])
    c.paste(moss, 0.8)
    return c.finish("prop/log", ["prop"])


# ---------------------------------------------------------------- animals
# Animals face right; the renderer mirrors them to walk left. Two frames each.
P.update({
    "rabbit": hexc("#9b8571"), "rabbit_light": hexc("#c2ad97"), "rabbit_dark": hexc("#6f5c4c"),
    "deer": hexc("#a26a3f"), "deer_light": hexc("#c78f5f"), "deer_dark": hexc("#6e4528"),
    "fox": hexc("#d0662c"), "fox_light": hexc("#ec9152"), "fox_dark": hexc("#8f3f18"),
    "bird": hexc("#4d5a6a"), "bird_light": hexc("#7d8ea0"), "bird_belly": hexc("#d9a174"),
    "white": hexc("#f6f2ea"), "eye": hexc("#1d1a18"), "hoof": hexc("#3a2a20"),
})


def leg(c, x, y0, y1, width, col, kick=0.0):
    c.line([(x, y0), (x + kick, y1)], col, width)


def rabbit(frame: int) -> Sprite:
    c = Canvas(22, 18, 11, 15)
    hop = frame == 1
    lift = -2.5 if hop else 0
    c.ellipse(-1, -4 + lift, 6.5, 4.2, P["rabbit"])          # body
    c.ellipse(-2.5, -5.5 + lift, 3.5, 2.0, P["rabbit_light"])  # lit back
    c.ellipse(-6.5, -4.5 + lift, 1.8, 1.8, P["white"])         # tail
    c.ellipse(4.2, -7 + lift, 3.0, 2.6, P["rabbit"])           # head
    c.ellipse(3.6, -8 + lift, 1.6, 1.1, P["rabbit_light"])
    for dx, col in ((2.6, P["rabbit_dark"]), (4.0, P["rabbit"])):  # ears
        c.poly([(dx, -9 + lift), (dx + 0.6, -14.5 + lift), (dx + 1.8, -14 + lift), (dx + 1.6, -9 + lift)], col)
    c.ellipse(5.6, -7.4 + lift, 0.55, 0.55, P["eye"])
    if hop:
        c.ellipse(-4.5, -1.5 + lift, 3.5, 1.3, P["rabbit_dark"])  # stretched hind leg
    else:
        c.ellipse(-3.5, -0.8, 3.2, 1.4, P["rabbit_dark"])
        c.ellipse(3.0, -0.6, 1.4, 0.8, P["rabbit_dark"])
    return c.finish(f"animal/rabbit-{frame}", ["animal"])


def deer(frame: int) -> Sprite:
    c = Canvas(40, 40, 20, 35)
    k = 2.0 if frame else -2.0
    for x, kick, col in ((-8, -k, P["deer_dark"]), (-5, k, P["deer"]), (6, k, P["deer_dark"]), (9, -k, P["deer"])):
        leg(c, x, -11, 0, 1.6, col, kick)
        c.ellipse(x + kick, -0.2, 1.0, 0.6, P["hoof"])
    c.ellipse(0, -14, 12, 5.5, P["deer"])                       # body
    c.ellipse(-2, -16.5, 8.5, 2.4, P["deer_light"])             # lit back
    for sx in (-6, -2, 2):
        c.ellipse(sx, -15.5, 0.8, 0.6, P["white"])              # fawn spots
    c.ellipse(-11.5, -16, 1.8, 2.4, P["white"])                 # tail
    c.poly([(8, -16), (13, -25), (16.5, -24), (12, -12)], P["deer"])  # neck
    c.ellipse(15.5, -26, 3.6, 2.6, P["deer"])                   # head
    c.ellipse(18.6, -25.2, 1.6, 1.2, P["deer_dark"])            # muzzle
    c.ellipse(15.6, -26.8, 0.6, 0.6, P["eye"])
    c.poly([(13.0, -27.5), (11.2, -31), (13.8, -29)], P["deer_dark"])  # ear
    return c.finish(f"animal/deer-{frame}", ["animal"])


def fox(frame: int) -> Sprite:
    c = Canvas(36, 24, 16, 20)
    k = 1.8 if frame else -1.8
    for x, kick, col in ((-6, -k, P["fox_dark"]), (-4, k, P["eye"]), (5, k, P["fox_dark"]), (7, -k, P["eye"])):
        leg(c, x, -6, 0, 1.3, col, kick)
    c.ellipse(0, -8, 9, 3.8, P["fox"])                          # body
    c.ellipse(-1, -9.8, 6, 1.6, P["fox_light"])
    c.ellipse(1, -6.2, 6, 1.6, P["white"])                      # chest/belly
    c.poly([(-8, -9), (-17, -12 + k * 0.4), (-18, -8), (-9, -6)], P["fox"])  # tail
    c.ellipse(-16.5, -10 + k * 0.2, 2.2, 1.8, P["white"])       # tail tip
    c.ellipse(10, -11, 3.6, 2.8, P["fox"])                      # head
    c.poly([(12, -11.5), (16.5, -10), (12, -9)], P["fox"])      # snout
    c.ellipse(16.4, -10, 0.6, 0.5, P["eye"])
    c.ellipse(11, -11.6, 0.55, 0.55, P["eye"])
    for ex in (8.2, 10.4):
        c.poly([(ex, -13), (ex + 0.6, -16.5), (ex + 2, -13.2)], P["fox_dark"])
    return c.finish(f"animal/fox-{frame}", ["animal"])


def bird(frame: int) -> Sprite:
    c = Canvas(18, 14, 9, 10)
    c.ellipse(0, -3, 4.2, 2.6, P["bird"])
    c.ellipse(0.5, -2.2, 2.8, 1.4, P["bird_belly"])
    c.ellipse(3.6, -4.4, 2.0, 1.8, P["bird"])
    c.poly([(5.3, -4.6), (7.4, -4.1), (5.3, -3.6)], P["flower_yellow"])
    c.ellipse(4.1, -4.8, 0.45, 0.45, P["eye"])
    c.poly([(-3.5, -3.5), (-7.5, -4.5), (-7, -2.5)], P["bird"])  # tail
    if frame == 0:
        c.poly([(-1.5, -4), (1.5, -4.5), (-2.5, -10)], P["bird_light"])   # wing up
    else:
        c.poly([(-1.5, -3.5), (1.5, -3.2), (-2.5, 1.5)], P["bird_light"])  # wing down
    return c.finish(f"animal/bird-{frame}", ["animal"])


# ---------------------------------------------------------------- buildings
# Anchored at the centre of their footprint on the ground. Lit from the top
# left: faces towards the lower left are light, towards the lower right shaded.
P.update({
    "plank": hexc("#9a6b45"), "plank_light": hexc("#b98457"), "plank_dark": hexc("#6e4a30"),
    "roof": hexc("#9c4f3c"), "roof_light": hexc("#bd6a52"), "roof_dark": hexc("#743a2c"),
    "stone": hexc("#9c988c"), "stone_light": hexc("#c2beb2"), "stone_dark": hexc("#6f6c64"),
    "straw": hexc("#d8b465"), "straw_dark": hexc("#a9843f"), "glass": hexc("#ffe4a0"),
    "window": hexc("#f7d58a"), "iron": hexc("#3b3b3d"), "soil_bed": hexc("#6a4b33"),
})


def iso(u, v, z=0.0):
    """Tile-space point (u along columns, v along rows, z up in px) to sprite space."""
    return ((u - v) * TILE_W / 2, (u + v) * TILE_H / 2 - z)


def face(c, pts, col):
    c.poly([iso(*p) for p in pts], col)


def iso_box(c, a, b, h, z0, light, dark, top=None):
    face(c, [(-a, b, z0), (a, b, z0), (a, b, z0 + h), (-a, b, z0 + h)], light)   # left (lit)
    face(c, [(a, -b, z0), (a, b, z0), (a, b, z0 + h), (a, -b, z0 + h)], dark)    # right (shade)
    if top:
        face(c, [(-a, -b, z0 + h), (a, -b, z0 + h), (a, b, z0 + h), (-a, b, z0 + h)], top)


def contact(c, rx, ry, alpha=0.35):
    sh = c.layer()
    sh.ellipse(3, 1, rx, ry, P["shadow"])
    sh.img = sh.img.filter(ImageFilter.GaussianBlur(2.5 * U))
    c.paste(sh, alpha)


def birdhouse() -> Sprite:
    c = Canvas(30, 56, 15, 50)
    contact(c, 8, 3)
    c.line([(0, 0), (0, -26)], P["plank_dark"], 2.4)
    c.line([(-0.6, 0), (-0.6, -26)], P["plank"], 1.0)
    iso_box(c, 0.13, 0.13, 12, 26, P["plank_light"], P["plank"])
    x, y = iso(0.13 * 0 - 0.0, 0.13, 32)
    c.ellipse(x - 2, y, 1.6, 1.8, P["iron"])  # entrance hole on the lit face
    face(c, [(-0.2, 0, 44), (0.2, 0, 44), (0.2, 0.2, 37), (-0.2, 0.2, 37)], P["roof_light"])
    face(c, [(0.2, -0.2, 37), (0.2, 0, 44), (0.2, 0.2, 37)], P["roof_dark"])
    return c.finish("building/birdhouse", ["building"])


def bench() -> Sprite:
    c = Canvas(50, 34, 25, 24)
    contact(c, 16, 5)
    for u in (-0.3, 0.3):
        face(c, [(u - 0.03, 0.12, 0), (u + 0.03, 0.12, 0), (u + 0.03, 0.12, 7), (u - 0.03, 0.12, 7)], P["plank_dark"])
    face(c, [(-0.4, -0.05, 7), (0.4, -0.05, 7), (0.4, 0.15, 7), (-0.4, 0.15, 7)], P["plank_light"])   # seat
    face(c, [(-0.4, 0.15, 5.5), (0.4, 0.15, 5.5), (0.4, 0.15, 7), (-0.4, 0.15, 7)], P["plank"])
    face(c, [(-0.4, -0.08, 9), (0.4, -0.08, 9), (0.4, -0.08, 15), (-0.4, -0.08, 15)], P["plank"])    # back rest
    face(c, [(-0.4, -0.08, 15), (0.4, -0.08, 15), (0.4, -0.02, 15), (-0.4, -0.02, 15)], P["plank_light"])
    return c.finish("building/bench", ["building"])


def lantern() -> Sprite:
    c = Canvas(24, 56, 12, 50)
    contact(c, 6, 2.5)
    c.line([(0, 0), (0, -30)], P["iron"], 1.8)
    c.line([(0, -30), (5, -32)], P["iron"], 1.2)
    glow = c.layer()
    glow.ellipse(5, -26, 9, 9, P["glass"])
    glow.img = glow.img.filter(ImageFilter.GaussianBlur(4 * U))
    c.paste(glow, 0.45)
    c.poly([(2.5, -31), (7.5, -31), (8, -22), (2, -22)], P["iron"])
    c.poly([(3.3, -30), (6.7, -30), (7.1, -23), (2.9, -23)], P["glass"])
    c.poly([(1.6, -31), (5, -35), (8.4, -31)], P["iron"])
    return c.finish("building/lantern", ["building", "light"])


def well() -> Sprite:
    c = Canvas(56, 70, 28, 52)
    contact(c, 20, 7)
    # stone ring
    c.ellipse(0, -8, 17, 8.5, P["stone_dark"])
    c.poly([(-17, -8), (17, -8), (17, 0), (-17, 0)], P["stone"])
    c.ellipse(0, 0, 17, 8.5, P["stone"])
    c.poly([(-17, -8), (0, -8), (0, 0), (-17, 0)], P["stone_light"])
    c.ellipse(0, -8, 17, 8.5, P["stone_light"])
    c.ellipse(0, -8, 12.5, 6, P["water_deep"])
    c.ellipse(-2, -9, 6, 2.4, P["water"])
    for i, x in enumerate(range(-14, 15, 7)):  # stone joints
        c.line([(x, -6), (x, 0 + abs(x) * -0.1)], P["stone_dark"], 0.5)
    # posts and roof
    for x in (-14, 14):
        c.line([(x, -8), (x, -38)], P["plank_dark"] if x > 0 else P["plank"], 2.4)
    c.line([(-14, -30), (14, -30)], P["plank_dark"], 1.6)
    c.line([(0, -30), (0, -16)], P["iron"], 0.5)
    c.poly([(-2, -16), (2, -16), (2.4, -12), (-2.4, -12)], P["plank"])  # bucket
    c.poly([(-19, -36), (0, -50), (0, -44), (-19, -32)], P["roof_light"])
    c.poly([(19, -36), (0, -50), (0, -44), (19, -32)], P["roof_dark"])
    return c.finish("building/well", ["building"])


def beehive() -> Sprite:
    c = Canvas(34, 40, 17, 33)
    contact(c, 11, 4)
    face(c, [(-0.22, -0.22, 6), (0.22, -0.22, 6), (0.22, 0.22, 6), (-0.22, 0.22, 6)], P["plank_light"])
    iso_box(c, 0.22, 0.22, 2, 4, P["plank"], P["plank_dark"])
    for leg_x in (-8, 8):
        c.line([(leg_x, -4), (leg_x, 0)], P["plank_dark"], 1.4)
    # straw skep made of bands
    for i in range(6):
        y = -8 - i * 3.4
        r = 9.5 - i * 1.4
        c.ellipse(0, y, r, 2.6, P["straw_dark"] if i % 2 else P["straw"])
    hi = c.layer()
    hi.ellipse(-3, -17, 3.5, 6, (255, 240, 190, 255))
    hi.img = hi.img.filter(ImageFilter.GaussianBlur(2 * U))
    hi.img = clip_to(hi.img, c.img.getchannel("A"))
    c.paste(hi, 0.35)
    c.ellipse(0, -9, 1.6, 1.0, P["iron"])  # entrance
    for bx, by in ((10, -22), (-11, -26), (6, -30)):
        c.ellipse(bx, by, 1.1, 0.8, P["flower_yellow"])
        c.ellipse(bx, by, 0.5, 0.5, P["iron"])
    return c.finish("building/beehive", ["building"])


def nursery() -> Sprite:
    c = Canvas(70, 48, 35, 24)
    a = 0.42
    face(c, [(-a, -a, 0), (a, -a, 0), (a, a, 0), (-a, a, 0)], P["soil_bed"])
    rng = random.Random(77)
    for _ in range(40):
        u, v = rng.uniform(-a, a), rng.uniform(-a, a)
        x, y = iso(u, v)
        c.ellipse(x, y, 0.8, 0.5, P["soil_dark"])
    for (u, v) in ((-0.2, -0.2), (0.2, -0.2), (-0.2, 0.2), (0.2, 0.2)):
        x, y = iso(u, v)
        c.line([(x, y), (x, y - 7)], P["bark"], 0.8)
        c.ellipse(x, y - 9, 3.2, 3.0, P["oak_mid"])
        c.ellipse(x - 1, y - 10, 1.6, 1.4, P["oak_light"])
    # little fence along the two front edges
    for i in range(7):
        t = -a + 2 * a * i / 6
        for (u, v, col) in ((t, a, P["plank_light"]), (a, t, P["plank"])):
            x, y = iso(u, v)
            c.line([(x, y), (x, y - 6)], col, 1.0)
    face(c, [(-a, a, 4), (a, a, 4), (a, a, 5), (-a, a, 5)], P["plank_light"])
    face(c, [(a, -a, 4), (a, a, 4), (a, a, 5), (a, -a, 5)], P["plank"])
    return c.finish("building/nursery", ["building"])


def shrine() -> Sprite:
    c = Canvas(40, 62, 20, 54)
    contact(c, 12, 4)
    face(c, [(-0.3, -0.3, 3), (0.3, -0.3, 3), (0.3, 0.3, 3), (-0.3, 0.3, 3)], P["stone_light"])
    iso_box(c, 0.3, 0.3, 3, 0, P["stone"], P["stone_dark"])
    stone = [(-7, -3), (-8, -26), (-4, -40), (3, -42), (8, -30), (7, -3)]
    c.poly(stone, P["stone"])
    c.poly([(0.5, -3), (0.5, -41), (3, -42), (8, -30), (7, -3)], P["stone_dark"])
    c.poly([(-8, -26), (-4, -40), (-1, -40), (-3, -26)], P["stone_light"])
    moss = c.layer()
    moss.ellipse(-3, -40, 6, 3, P["moss"]); moss.ellipse(5, -6, 4, 3, P["moss"])
    moss.img = clip_to(moss.img, c.img.getchannel("A"))
    c.paste(moss, 0.9)
    glyph = c.layer()
    glyph.ellipse(-2, -22, 2.6, 2.6, (200, 255, 220, 255))
    glyph.line([(-2, -28), (-2, -16)], (200, 255, 220, 255), 0.7)
    glyph.img = glyph.img.filter(ImageFilter.GaussianBlur(0.6 * U))
    c.paste(glyph, 0.8)
    return c.finish("building/shrine", ["building", "light"])


def cabin() -> Sprite:
    c = Canvas(150, 140, 75, 90)
    a, b, h = 0.8, 0.7, 34
    contact(c, 56, 18, 0.3)
    iso_box(c, a, b, h, 0, P["plank_light"], P["plank"])
    # log lines
    for z in range(5, h, 6):
        face(c, [(-a, b, z), (a, b, z), (a, b, z + 0.8), (-a, b, z + 0.8)], P["plank"])
        face(c, [(a, -b, z), (a, b, z), (a, b, z + 0.8), (a, -b, z + 0.8)], P["plank_dark"])
    # door and windows on the lit face
    face(c, [(-0.15, b, 0), (0.15, b, 0), (0.15, b, 20), (-0.15, b, 20)], P["plank_dark"])
    face(c, [(-0.6, b, 12), (-0.35, b, 12), (-0.35, b, 22), (-0.6, b, 22)], P["window"])
    face(c, [(0.35, b, 12), (0.6, b, 12), (0.6, b, 22), (0.35, b, 22)], P["window"])
    face(c, [(a, -0.3, 12), (a, 0.1, 12), (a, 0.1, 22), (a, -0.3, 22)], mix(P["window"], P["plank_dark"], 0.35))
    # gable end on the right face, then the roof
    rh, o = 26, 0.12
    face(c, [(a, -b, h), (a, b, h), (a, 0, h + rh)], P["plank"])
    face(c, [(-a - o, 0, h + rh), (a + o, 0, h + rh), (a + o, -b - o, h - 3), (-a - o, -b - o, h - 3)], P["roof_dark"])
    face(c, [(-a - o, 0, h + rh), (a + o, 0, h + rh), (a + o, b + o, h - 3), (-a - o, b + o, h - 3)], P["roof"])
    for i in range(1, 5):  # shingle rows
        t = i / 5
        z = h + rh - (rh + 3) * t
        v = (b + o) * t
        face(c, [(-a - o, v, z), (a + o, v, z), (a + o, v + 0.02, z - 0.8), (-a - o, v + 0.02, z - 0.8)], P["roof_dark"])
    face(c, [(-a - o, 0, h + rh), (a + o, 0, h + rh), (a + o, 0.05, h + rh - 1.5), (-a - o, 0.05, h + rh - 1.5)], P["roof_light"])
    # chimney
    iso_box(c, 0.09, 0.09, 16, h + rh - 8, P["stone"], P["stone_dark"], P["stone_dark"])
    # woodpile beside the right wall
    for i in range(3):
        for j in range(3 - i):
            x, y = iso(a + 0.15, -0.4 + j * 0.22 + i * 0.11, 2 + i * 4.2)
            c.ellipse(x, y, 2.4, 2.2, P["plank_light"])
            c.ellipse(x, y, 1.2, 1.1, P["soil_light"])
    return c.finish("building/cabin", ["building"])


def shadow() -> Sprite:
    """Generic soft contact shadow; scaled per object and offset down-right."""
    c = Canvas(64, 32, 32, 16)
    c.ellipse(0, 0, 26, 10, P["shadow"])
    c.img = c.img.filter(ImageFilter.GaussianBlur(4 * U))
    return c.finish("fx/shadow", ["fx"])


def soft() -> Sprite:
    """White soft blob; tinted and scattered over the ground to break up the tile grid."""
    c = Canvas(64, 32, 32, 16)
    c.ellipse(0, 0, 24, 11, (255, 255, 255, 255))
    c.img = c.img.filter(ImageFilter.GaussianBlur(5 * U))
    return c.finish("fx/soft", ["fx"])


def glow() -> Sprite:
    """Radial light used additively for fireflies and night lights (tinted in code)."""
    c = Canvas(32, 32, 16, 16)
    for r, a in ((15, 40), (9, 90), (5, 170), (2.2, 255)):
        lay = c.layer()
        lay.ellipse(0, 0, r, r, (255, 255, 255, a))
        lay.img = lay.img.filter(ImageFilter.GaussianBlur(r * 0.45 * U))
        c.paste(lay)
    return c.finish("fx/glow", ["fx"])


# ---------------------------------------------------------------- packing
WATER_FRAMES = 6


def all_sprites() -> list[Sprite]:
    out: list[Sprite] = []
    out += [grass_tile(v) for v in range(4)]
    out += [water_tile(f, WATER_FRAMES) for f in range(WATER_FRAMES)]
    out += [bank_overlay(e) for e in ("nw", "ne", "sw", "se")]
    out += [cliff_face(side, v) for side in ("left", "right") for v in range(2)]
    for fn in (oak, pine, birch):
        out += [fn(st) for st in STAGES]
    out += [rock(v) for v in range(3)]
    out += [bush(v) for v in range(2)]
    out += [flowers(v) for v in range(3)]
    out += [mushrooms(), reeds(), log(), shadow(), soft(), glow()]
    for fn in (rabbit, deer, fox, bird):
        out += [fn(f) for f in range(2)]
    out += [birdhouse(), bench(), lantern(), well(), beehive(), nursery(), shrine(), cabin()]
    return out


def pack(images: list[tuple[str, Image.Image]], width: int, pad: int):
    """Shelf packer, tallest first. Returns positions and the atlas height."""
    order = sorted(images, key=lambda kv: (-kv[1].height, kv[0]))
    x = y = shelf = 0
    pos: dict[str, tuple[int, int]] = {}
    for key, img in order:
        w, h = img.width + pad * 2, img.height + pad * 2
        if x + w > width:
            x, y, shelf = 0, y + shelf, 0
        pos[key] = (x + pad, y + pad)
        x += w
        shelf = max(shelf, h)
    height = y + shelf
    return pos, (height + 3) // 4 * 4  # WebGL2 handles non-power-of-two textures


def extrude(atlas: Image.Image, img: Image.Image, x: int, y: int, pad: int):
    """Copy edge pixels into the padding so filtering never samples a neighbour."""
    atlas.alpha_composite(img, (x, y))
    w, h = img.size
    for i in range(1, pad + 1):
        atlas.paste(img.crop((0, 0, w, 1)), (x, y - i))
        atlas.paste(img.crop((0, h - 1, w, h)), (x, y + h - 1 + i))
    for i in range(1, pad + 1):
        atlas.paste(atlas.crop((x, y - pad, x + 1, y + h + pad)), (x - i, y - pad))
        atlas.paste(atlas.crop((x + w - 1, y - pad, x + w, y + h + pad)), (x + w - 1 + i, y - pad))


def write_atlas(sprites: list[Sprite], scale: int, out_dir: Path):
    imgs = []
    for s in sprites:
        img = s.image if scale == BASE else s.image.resize(
            (max(1, round(s.image.width * scale / BASE)), max(1, round(s.image.height * scale / BASE))), Image.BOX)
        imgs.append((s.key, img))
    pad = 2
    width = 1024 if scale == 1 else 2048
    pos, height = pack(imgs, width, pad)
    atlas = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    frames = {}
    by_key = dict(imgs)
    meta_anchor = {s.key: s.anchor for s in sprites}
    for key in sorted(pos):
        img = by_key[key]
        x, y = pos[key]
        extrude(atlas, img, x, y, pad)
        ax, ay = meta_anchor[key]
        frames[key] = {
            "frame": {"x": x, "y": y, "w": img.width, "h": img.height},
            "rotated": False,
            "trimmed": False,
            "spriteSourceSize": {"x": 0, "y": 0, "w": img.width, "h": img.height},
            "sourceSize": {"w": img.width, "h": img.height},
            "anchor": {"x": round(ax, 4), "y": round(ay, 4)},
        }
    name = f"forest@{scale}x"
    atlas.save(out_dir / f"{name}.png", optimize=True)
    animations = {"water": [f"ground/water-{f}" for f in range(WATER_FRAMES)]}
    doc = {
        "frames": frames,
        "animations": animations,
        "meta": {
            "app": "living-worlds tools/art/build_atlas.py",
            "version": "forest-v0",
            "image": f"{name}.png",
            "format": "RGBA8888",
            "size": {"w": width, "h": height},
            "scale": str(scale),
        },
    }
    (out_dir / f"{name}.json").write_text(json.dumps(doc, indent=1) + "\n")
    return width, height


def main():
    sprites = all_sprites()
    out = ROOT / "public" / "atlases"
    out.mkdir(parents=True, exist_ok=True)
    sizes = {s: write_atlas(sprites, s, out) for s in (1, 2)}
    manifest = {
        "set": "forest-v0",
        "status": "in-house v0: original procedural art, replaceable by hand-made art with the same keys",
        "tile": {"w": TILE_W, "h": TILE_H, "cliff": CLIFF},
        "waterFrames": WATER_FRAMES,
        "sprites": [
            {"key": s.key, "w": s.image.width // BASE, "h": s.image.height // BASE,
             "anchor": [round(s.anchor[0], 4), round(s.anchor[1], 4)], "tags": s.tags}
            for s in sorted(sprites, key=lambda s: s.key)
        ],
    }
    (ROOT / "assets").mkdir(exist_ok=True)
    (ROOT / "assets" / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n")
    # one preview sheet for humans, not shipped
    for s, (w, h) in sizes.items():
        print(f"forest@{s}x: {w}x{h}, {len(sprites)} sprites")


if __name__ == "__main__":
    main()
