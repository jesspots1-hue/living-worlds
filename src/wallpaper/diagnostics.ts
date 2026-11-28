/**
 * Phase 0 test overlay: corner markers prove the window exactly covers its
 * monitor, and the text block reports what the renderer believes about
 * size, DPI and frame rate. Plain DOM so it costs nothing when hidden.
 */
import type { MonitorInfo, RenderScale } from "../shared/monitor";

export class Diagnostics {
  private readonly el: HTMLDivElement;
  private readonly text: HTMLPreElement;
  private frames = 0;
  private lastSample = performance.now();
  private fps = 0;

  constructor(private readonly index: number) {
    this.el = document.createElement("div");
    this.el.className = "diag";
    for (const pos of ["tl", "tr", "bl", "br"]) {
      const c = document.createElement("div");
      c.className = `corner ${pos}`;
      this.el.appendChild(c);
    }
    this.text = document.createElement("pre");
    this.el.appendChild(this.text);
    document.body.appendChild(this.el);
  }

  setVisible(v: boolean): void {
    this.el.style.display = v ? "block" : "none";
  }

  frame(): void {
    this.frames++;
  }

  update(monitor: MonitorInfo | null, scale: RenderScale, fpsCap: number, paused: boolean): void {
    const now = performance.now();
    if (now - this.lastSample >= 1000) {
      this.fps = (this.frames * 1000) / (now - this.lastSample);
      this.frames = 0;
      this.lastSample = now;
    }
    const r = monitor?.rect;
    this.text.textContent = [
      `LIVING WORLDS  Phase 0 test build  (placeholder art)`,
      `window ${this.index}  ${monitor ? `${monitor.device}${monitor.primary ? "  primary" : ""}` : "preview (no monitor info)"}`,
      r ? `monitor ${r.right - r.left}x${r.bottom - r.top} at (${r.left}, ${r.top})  dpi ${monitor?.dpi}` : "",
      `viewport ${window.innerWidth}x${window.innerHeight} css  devicePixelRatio ${window.devicePixelRatio}`,
      `render resolution ${scale.resolution.toFixed(3)}  world scale ${scale.worldScale.toFixed(3)}`,
      `fps ${this.fps.toFixed(1)} / cap ${fpsCap}${paused ? "  PAUSED" : ""}  visibility ${document.visibilityState}`,
      `local time ${new Date().toLocaleTimeString()}`,
    ]
      .filter(Boolean)
      .join("\n");
  }
}
