# Living Worlds art style guide (art set `forest-v0`)

This guide is the contract between the art and the renderer. The current art set is
drawn in code by `tools/art/build_atlas.py` from exactly these rules, so any
hand-made replacement that keeps the same sprite keys, sizes and anchors drops in
without code changes.

## Look

A calm storybook diorama: soft, slightly muted colours, simple shapes with a
little texture, no outlines. It must be pleasant to look at for hours and never
compete with the desktop icons, so contrast stays moderate and nothing flashes.

## Projection and grid

- Isometric 2:1. One tile is **64 × 32 px at 100 % scaling** (1x). Grid column
  goes down-right on screen, grid row goes down-left.
- The world is a square diorama floating on the sky, with a soil face of
  **24 px** under the two front edges.
- Masters are drawn at **2x** (128 × 64 per tile). The build writes a 1x and a 2x
  atlas; the renderer uses 2x above 125 % display scaling.

## Light

- One sun, from the **top left**. Lit faces are on the left and top, shade on the
  right. Highlights sit on the upper left of crowns and rocks.
- Contact shadows fall to the **lower right**: one shared soft ellipse sprite
  (`fx/shadow`), scaled per object (tree stages 0.35 / 0.6 / 0.95 / 1.3).
- Trees are never mirrored, because that would flip the light. Props without
  strong directional shading may be mirrored for variety.

## Anchors

Every sprite's anchor (stored in the atlas JSON) is its **ground contact point**:
tiles and cliff faces anchor at the tile centre; trees and props at the foot of
the trunk or base. Objects are depth-sorted by the screen y of that point.

## Palette

| Use | Colours |
|---|---|
| Grass | `#7fa35a` base, `#9dbd6a` light, `#62874a` dark, `#4f7340` deep |
| Soil | `#7a5a3e`, `#94704d` light, `#5b4230` dark, `#3f2e22` deep |
| Water | `#4f8fa0`, `#86bcc4` light ripples, `#e6f2ee` foam |
| Bark | `#6b4c35`, `#8c6847` light, `#4a3424` dark |
| Oak crown | `#3d6a3e` / `#52864c` / `#77a75d`, highlight `#b2d388` |
| Pine | `#2c5240` / `#3c6b50` / `#5a8c63`, highlight `#8fbb82` |
| Birch | bark `#ebe5d6` with `#3b3631` marks; crown `#6f9a45` / `#8db85a` / `#b2d273` |
| Rock | `#8b8a82`, `#b3b0a5` lit, `#64635d` shade, moss `#7a9a4f` |
| Flowers | `#f1dc95`, `#e6a4ae`, `#c4b4e4`, `#f5f1e6` |

## Lighting over the day

The renderer tints the whole world rather than using filters (free on the GPU):
white at noon, golden `#ffd9b0` around sunrise and sunset, blue `#6a7aa6` at
night. Fireflies (additive `fx/glow`) fade in after dusk. The sky is a vertical
gradient behind the diorama. See `src/render/lighting.ts`.

## Ground tiles

- A tile may not contain shading that changes towards its edges, or the grid shows.
  Large-scale variation comes from soft patches (`fx/soft`) that the renderer
  scatters across tile borders.
- Tiles are 2 px larger than the grid on every side and overlap, so no seams show.
- Water is a separate animated layer (6 frames, looping) with bank overlays where
  it meets land: a soil wall on the back edges, a foam line on the front edges.

## Sprites in `forest-v0`

Trees: oak, pine, birch, each in four growth stages (sapling, young, mature,
ancient). Props: three rocks, two bushes, three flower patches, mushrooms, reeds,
a fallen log. Ground: four grass variants, six water frames, four bank overlays,
two cliff faces per side. Effects: shadow, soft patch, glow.

The full list with sizes and anchors is in `assets/manifest.json`.

## Movement

- Wind skews swaying sprites from their base (`src/render/wind.ts`): a slow breeze
  plus gusts that travel across the world, so trees never move in lockstep.
  Saplings, flowers and reeds sway most; pines least.
- Reduced motion cuts all movement to a quarter and slows the water.
