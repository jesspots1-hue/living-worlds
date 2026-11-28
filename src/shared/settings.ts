/** Settings pushed from the control panel to every wallpaper window. */
export interface WallpaperSettings {
  fps: number;
  paused: boolean;
  showDiagnostics: boolean;
  reducedMotion: boolean;
}

export const FPS_OPTIONS = [15, 30, 60] as const;

export const DEFAULT_SETTINGS: WallpaperSettings = {
  fps: 30,
  paused: false,
  // Phase 0 is a test build: diagnostics are on so alignment and DPI can be checked.
  showDiagnostics: true,
  reducedMotion: false,
};

/** Accept untrusted input (event payloads, storage) and return valid settings. */
export function normalizeSettings(input: unknown): WallpaperSettings {
  const o = (typeof input === "object" && input !== null ? input : {}) as Record<string, unknown>;
  const fps = typeof o.fps === "number" && Number.isFinite(o.fps) ? o.fps : DEFAULT_SETTINGS.fps;
  const bool = (k: keyof WallpaperSettings): boolean =>
    typeof o[k] === "boolean" ? (o[k] as boolean) : (DEFAULT_SETTINGS[k] as boolean);
  return {
    fps: Math.min(60, Math.max(5, Math.round(fps))),
    paused: bool("paused"),
    showDiagnostics: bool("showDiagnostics"),
    reducedMotion: bool("reducedMotion"),
  };
}
