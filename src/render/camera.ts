/**
 * Camera maths for the diorama: fit it to a viewport, then allow a limited
 * zoom and pan (interactive view in the panel). Pure functions, unit-tested.
 */
export interface Bounds {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Camera {
  /** World → screen scale. */
  scale: number;
  /** Screen position of the world origin. */
  x: number;
  y: number;
}

/** Scale and offset that centre `world` inside the viewport with a margin (fraction of each side). */
export function fitCamera(world: Bounds, viewW: number, viewH: number, margin = 0.04, maxScale = 3): Camera {
  const scale = Math.min(maxScale, (viewW * (1 - margin * 2)) / world.w, (viewH * (1 - margin * 2)) / world.h);
  return {
    scale,
    x: viewW / 2 - (world.x + world.w / 2) * scale,
    y: viewH / 2 - (world.y + world.h / 2) * scale,
  };
}

/** Zoom around a screen point, keeping that point fixed, within [minScale, maxScale]. */
export function zoomAt(cam: Camera, factor: number, sx: number, sy: number, minScale: number, maxScale: number): Camera {
  const scale = Math.min(maxScale, Math.max(minScale, cam.scale * factor));
  const k = scale / cam.scale;
  return { scale, x: sx - (sx - cam.x) * k, y: sy - (sy - cam.y) * k };
}

/** Keep the world's centre region on screen: the view centre may not leave the world bounds. */
export function clampCamera(cam: Camera, world: Bounds, viewW: number, viewH: number): Camera {
  const cx = (viewW / 2 - cam.x) / cam.scale;
  const cy = (viewH / 2 - cam.y) / cam.scale;
  const ccx = Math.min(world.x + world.w, Math.max(world.x, cx));
  const ccy = Math.min(world.y + world.h, Math.max(world.y, cy));
  return { scale: cam.scale, x: viewW / 2 - ccx * cam.scale, y: viewH / 2 - ccy * cam.scale };
}
