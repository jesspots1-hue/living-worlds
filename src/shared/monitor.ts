/** Monitor description passed by the native shell (physical pixels). */
export interface MonitorRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface MonitorInfo {
  device: string;
  rect: MonitorRect;
  work: MonitorRect;
  primary: boolean;
  dpi: number;
}

export function parseMonitor(raw: string | null): MonitorInfo | null {
  if (!raw) return null;
  try {
    const m = JSON.parse(raw) as Partial<MonitorInfo>;
    if (!m.rect || typeof m.dpi !== "number" || typeof m.device !== "string") return null;
    return {
      device: m.device,
      rect: m.rect,
      work: m.work ?? m.rect,
      primary: Boolean(m.primary),
      dpi: m.dpi,
    };
  } catch {
    return null;
  }
}

export interface RenderScale {
  /** Renderer resolution: canvas pixels per CSS pixel. */
  resolution: number;
  /** World scale in CSS pixels, so art is sized by the monitor's real DPI. */
  worldScale: number;
}

/**
 * A wallpaper window is a child of an Explorer window, so the webview's
 * devicePixelRatio may be the DPI of Explorer's window rather than of the
 * monitor it covers (mixed-DPI setups). We measure the real ratio from the
 * physical monitor width and render 1:1 to physical pixels, then size the
 * world by the monitor's own DPI.
 */
export function computeRenderScale(
  monitor: MonitorInfo | null,
  cssWidth: number,
  devicePixelRatio: number,
): RenderScale {
  if (!monitor || cssWidth <= 0) {
    return { resolution: devicePixelRatio || 1, worldScale: 1 };
  }
  const physicalWidth = monitor.rect.right - monitor.rect.left;
  const measured = physicalWidth > 0 ? physicalWidth / cssWidth : devicePixelRatio || 1;
  const monitorScale = monitor.dpi / 96;
  return { resolution: measured, worldScale: monitorScale / measured };
}
