/**
 * Interactive world view in the panel: the same renderer as the wallpaper,
 * with mouse-wheel zoom around the cursor and drag to pan (clamped so the
 * forest never leaves the view). A click that is not a drag is reported to the
 * caller (to place or select buildings). Animation stops while the panel is hidden.
 */
import "pixi.js/unsafe-eval"; // Tauri CSP forbids eval
import { Application } from "pixi.js";
import { clampCamera, fitCamera, zoomAt, type Camera } from "../render/camera";
import { loadForestAtlas } from "../render/loadAtlas";
import { WorldRenderer } from "../render/worldRenderer";
import type { WorldView } from "../world/types";

export interface WorldViewEvents {
  /** Pointer moved over the world (canvas CSS pixels); null when it left. */
  onHover?: (p: { x: number; y: number } | null) => void;
  /** A click or tap that was not a drag. */
  onTap?: (p: { x: number; y: number }) => void;
}

/** A press that moves less than this many pixels is a click, not a drag. */
const TAP_SLOP = 5;

export async function mountWorldView(host: HTMLElement, world: WorldView, events: WorldViewEvents = {}): Promise<{ scene: WorldRenderer; refit: () => void }> {
  const app = new Application();
  await app.init({
    resizeTo: host,
    antialias: true,
    autoDensity: true,
    resolution: window.devicePixelRatio || 1,
    background: 0x1d2a33,
    powerPreference: "low-power",
  });
  app.ticker.maxFPS = 30;
  host.appendChild(app.canvas);
  const scene = new WorldRenderer(await loadForestAtlas(app.renderer.resolution), world);
  app.stage.addChild(scene.root);

  let fit: Camera = { scale: 1, x: 0, y: 0 };
  let cam: Camera = fit;
  const size = (): [number, number] => [host.clientWidth, host.clientHeight];
  const apply = (): void => {
    const [w, h] = size();
    cam = clampCamera(cam, scene.bounds(), w, h);
    scene.setCamera(cam, w, h, app.renderer.resolution);
  };
  const refit = (): void => {
    const [w, h] = size();
    fit = fitCamera(scene.bounds(), w, h, 0.02);
    cam = fit;
    apply();
  };

  host.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const r = host.getBoundingClientRect();
      cam = zoomAt(cam, Math.exp(-e.deltaY * 0.0015), e.clientX - r.left, e.clientY - r.top, fit.scale, fit.scale * 4);
      apply();
    },
    { passive: false },
  );
  let drag: { x: number; y: number; sx: number; sy: number; moved: boolean } | null = null;
  const local = (e: PointerEvent): { x: number; y: number } => {
    const r = host.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  host.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    drag = { x: e.clientX, y: e.clientY, sx: e.clientX, sy: e.clientY, moved: false };
    host.setPointerCapture(e.pointerId);
  });
  host.addEventListener("pointermove", (e) => {
    events.onHover?.(local(e));
    if (!drag) return;
    if (!drag.moved && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < TAP_SLOP) return;
    drag.moved = true;
    host.classList.add("dragging");
    cam = { ...cam, x: cam.x + e.clientX - drag.x, y: cam.y + e.clientY - drag.y };
    drag = { ...drag, x: e.clientX, y: e.clientY };
    apply();
  });
  host.addEventListener("pointerup", (e) => {
    const tap = drag && !drag.moved;
    drag = null;
    host.classList.remove("dragging");
    if (tap) events.onTap?.(local(e));
  });
  host.addEventListener("pointerleave", () => events.onHover?.(null));
  new ResizeObserver(refit).observe(host);

  app.ticker.add((t) => scene.update(Math.min(t.deltaMS, 250) / 1000, false));
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") app.ticker.start();
    else app.ticker.stop();
  });
  refit();
  return { scene, refit };
}
