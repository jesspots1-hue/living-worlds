import "pixi.js/unsafe-eval"; // Tauri CSP forbids eval; this ships Pixi's eval-free shader paths.
import { Application } from "pixi.js";
import { onMonitor, onSettings, reportView } from "../shared/ipc";
import { computeRenderScale, parseMonitor, type MonitorInfo } from "../shared/monitor";
import { DEFAULT_SETTINGS, normalizeSettings, type WallpaperSettings } from "../shared/settings";
import { Diagnostics } from "./diagnostics";
import { PlaceholderScene } from "./scene";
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

  const scene = new PlaceholderScene();
  app.stage.addChild(scene.root);
  const diag = new Diagnostics(index);

  const relayout = (): void => {
    scale = computeRenderScale(monitor, window.innerWidth, window.devicePixelRatio);
    if (app.renderer.resolution !== scale.resolution) app.renderer.resolution = scale.resolution;
    app.renderer.resize(window.innerWidth, window.innerHeight);
    scene.resize(window.innerWidth, window.innerHeight, scale.worldScale);
    app.render();
    void reportView({
      monitor: monitor?.device ?? null,
      devicePixelRatio: window.devicePixelRatio,
      cssWidth: window.innerWidth,
      cssHeight: window.innerHeight,
      canvasWidth: app.canvas.width,
      canvasHeight: app.canvas.height,
      resolution: app.renderer.resolution,
      worldScale: scale.worldScale,
    }).catch(() => undefined);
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
