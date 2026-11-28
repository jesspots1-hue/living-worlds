/**
 * Interactive world view in the panel: the same renderer as the wallpaper,
 * with mouse-wheel zoom around the cursor and drag to pan (clamped so the
 * forest never leaves the view). Animation stops while the panel is hidden.
 */
import "pixi.js/unsafe-eval"; // Tauri CSP forbids eval
import { Application } from "pixi.js";
import { clampCamera, fitCamera, zoomAt, type Camera } from "../render/camera";
import { loadForestAtlas } from "../render/loadAtlas";
import { WorldRenderer } from "../render/worldRenderer";
import type { WorldView } from "../world/types";

export async function mountWorldView(host: HTMLElement, world: WorldView): Promise<WorldRenderer> {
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
  let drag: { x: number; y: number } | null = null;
  host.addEventListener("pointerdown", (e) => {
    drag = { x: e.clientX, y: e.clientY };
    host.setPointerCapture(e.pointerId);
  });
  host.addEventListener("pointermove", (e) => {
    if (!drag) return;
    cam = { ...cam, x: cam.x + e.clientX - drag.x, y: cam.y + e.clientY - drag.y };
    drag = { x: e.clientX, y: e.clientY };
    apply();
  });
  host.addEventListener("pointerup", () => (drag = null));
  host.addEventListener("dblclick", refit);
  new ResizeObserver(refit).observe(host);

  app.ticker.add((t) => scene.update(Math.min(t.deltaMS, 250) / 1000, false));
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") app.ticker.start();
    else app.ticker.stop();
  });
  refit();
  return scene;
}
