import "pixi.js/unsafe-eval"; // Tauri CSP forbids eval; this ships Pixi's eval-free shader paths.
import { Application } from "pixi.js";
import { onMonitor, onSettings } from "../shared/ipc";
import { computeRenderScale, parseMonitor, type MonitorInfo } from "../shared/monitor";
import { DEFAULT_SETTINGS, normalizeSettings, type WallpaperSettings } from "../shared/settings";
import { Diagnostics } from "./diagnostics";
import { fitCamera } from "../render/camera";
import { loadForestAtlas } from "../render/loadAtlas";
import { WorldRenderer } from "../render/worldRenderer";
import { initialWorld, subscribeWorld } from "../world/source";
import "./wallpaper.css";

async function boot(): Promise<void> {
  const params = new URLSearchParams(location.search);
  const index = Number(params.get("index") ?? 0);
  let monitor: MonitorInfo | null = parseMonitor(params.get("monitor"));
  let settings: WallpaperSettings = { ...DEFAULT_SETTINGS };
  let scale = computeRenderScale(monitor, window.innerWidth, window.devicePixelRatio);

  const app = new Application();
  await app.init({
    resizeTo: window,
    background: 0x1d2a33,
    antialias: true,
    autoDensity: true,
    resolution: scale.resolution,
    powerPreference: "low-power",
  });
  document.body.appendChild(app.canvas);

  const sheet = await loadForestAtlas(scale.resolution);
  const scene = new WorldRenderer(sheet, await initialWorld());
  await subscribeWorld((w) => scene.setWorld(w));
  app.stage.addChild(scene.root);
  // Preview hook: ?time=21:30 pins the clock (used for screenshots of night and dusk).
  const pinned = /^(\d{1,2}):(\d{2})$/.exec(params.get("time") ?? "");
  if (pinned) {
    const d = new Date();
    d.setHours(Number(pinned[1]), Number(pinned[2]), 0, 0);
    scene.clock = () => d;
  }
  const diag = new Diagnostics(index);

  const relayout = (): void => {
    scale = computeRenderScale(monitor, window.innerWidth, window.devicePixelRatio);
    if (app.renderer.resolution !== scale.resolution) app.renderer.resolution = scale.resolution;
    app.renderer.resize(window.innerWidth, window.innerHeight);
    const w = window.innerWidth;
    const h = window.innerHeight;
    // Leave room at the top for the desktop icons' first row and keep the diorama
    // below a comfortable size on huge or high-DPI screens.
    const cam = fitCamera(scene.bounds(), w, h, 0.03, 1.6 * scale.worldScale);
    scene.setCamera(cam, w, h, scale.resolution);
    app.render();
  };

  const apply = (s: WallpaperSettings): void => {
    settings = s;
    app.ticker.maxFPS = s.fps;
    diag.setVisible(s.showDiagnostics);
    if (s.paused) {
      app.ticker.stop();
      app.render();
    } else if (!app.ticker.started) {
      app.ticker.start();
    }
    diag.update(monitor, scale, settings.fps, settings.paused);
  };

  app.ticker.add((t) => {
    scene.update(Math.min(t.deltaMS, 250) / 1000, settings.reducedMotion);
    diag.frame();
    diag.update(monitor, scale, settings.fps, settings.paused);
  });

  window.addEventListener("resize", relayout);
  await onSettings((p) => apply(normalizeSettings(p)));
  await onMonitor((p) => {
    monitor = parseMonitor(JSON.stringify(p)) ?? monitor;
    relayout();
  });

  apply(settings);
  relayout();
}

boot().catch((e: unknown) => {
  document.body.textContent = `Living Worlds failed to start the renderer: ${String(e)}`;
});
