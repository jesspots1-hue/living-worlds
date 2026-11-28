/**
 * Settings tab: wallpaper settings and what the native layer did (shell layout,
 * monitors, event log). Windows behaviour itself is verified by tools/desktop-e2e in CI.
 */
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { broadcastSettings, getStatus, inTauri, quitApp, resync, setAttached, type ShellStatus } from "../shared/ipc";
import { DEFAULT_SETTINGS, FPS_OPTIONS, normalizeSettings, type WallpaperSettings } from "../shared/settings";
import { el, loadJson, saveJson } from "./dom";

const SETTINGS_KEY = "lw.phase0.settings"; // key kept so saved settings survive the update

export function mountDesktopTab(host: HTMLElement): { refresh: () => Promise<void> } {
  let settings: WallpaperSettings = normalizeSettings(loadJson(SETTINGS_KEY, DEFAULT_SETTINGS));
  let status: ShellStatus | null = null;
  let lastResyncs = -1;
  let detached = false;

  const statusBox = el("section", { className: "card" });
  const windowsBox = el("section", { className: "card" });
  const logBox = el("pre", { className: "log" });

  async function pushSettings(): Promise<void> {
    saveJson(SETTINGS_KEY, settings);
    await broadcastSettings(settings);
  }

  function renderStatus(): void {
    statusBox.replaceChildren(el("h2", {}, "Desktop integration"));
    windowsBox.hidden = !status;
    if (!inTauri()) {
      statusBox.append(el("p", { className: "sub" }, "Running in a browser: no native shell. Open this through the Living Worlds app."));
      return;
    }
    if (!status) {
      statusBox.append(el("p", { className: "sub" }, "Loading…"));
      return;
    }
    const s = status;
    const attachedOk = s.attached && s.windows.every((w) => w.health === "Ok");
    const dl = el("dl");
    const add = (k: string, v: string, cls = ""): void => {
      dl.append(el("dt", {}, k), el("dd", { className: cls }, v));
    };
    add("Platform", s.platform);
    if (s.windows_build) {
      const raised = s.windows_build >= 26100;
      add("Windows build", `${s.windows_build}.${s.windows_ubr ?? 0}${raised ? " (24H2 or later)" : ""}`);
    }
    add("Shell layout", s.layout ?? "not found");
    add(
      "Wallpaper",
      s.platform !== "windows"
        ? "Preview window (not a real wallpaper on this OS)"
        : detached
          ? "Detached by you"
          : attachedOk
            ? `Attached on ${s.windows.length} monitor(s)`
            : "Not attached",
      attachedOk ? "ok" : "bad",
    );
    add("Re-attachments", String(s.resyncs));
    if (s.last_error) add("Last error", s.last_error, "bad");
    statusBox.append(dl);

    windowsBox.replaceChildren(el("h2", {}, "Monitors"));
    const table = el("table");
    table.append(el("tr", {}, el("th", {}, "Device"), el("th", {}, "Area"), el("th", {}, "DPI"), el("th", {}, "Window")));
    for (const m of s.monitors) {
      const w = s.windows.find((x) => x.monitor === m.device);
      const r = m.rect;
      table.append(
        el(
          "tr",
          {},
          el("td", {}, `${m.device}${m.primary ? " ★" : ""}`),
          el("td", {}, `${r.right - r.left}×${r.bottom - r.top} at ${r.left},${r.top}`),
          el("td", {}, `${m.dpi} (${Math.round((m.dpi / 96) * 100)}%)`),
          el("td", { className: w?.health === "Ok" ? "ok" : "bad" }, w ? w.health : "none"),
        ),
      );
    }
    windowsBox.append(table);
    logBox.textContent = s.log.slice().reverse().join("\n");
  }

  async function refresh(): Promise<void> {
    try {
      status = await getStatus();
    } catch (e) {
      status = null;
      console.error(e);
    }
    // New wallpaper windows start with defaults: re-send ours after a resync.
    if (status && status.resyncs !== lastResyncs) {
      lastResyncs = status.resyncs;
      setTimeout(() => void pushSettings(), 1500);
    }
    renderStatus();
  }

  function controls(): HTMLElement {
    const fps = el("select", { name: "fps" });
    for (const f of FPS_OPTIONS) fps.append(el("option", { value: String(f), selected: f === settings.fps }, `${f} FPS`));
    fps.onchange = () => {
      settings = { ...settings, fps: Number(fps.value) };
      void pushSettings();
    };
    const toggle = (key: "paused" | "showDiagnostics" | "reducedMotion", text: string): HTMLLabelElement => {
      const box = el("input", { type: "checkbox", checked: settings[key], name: key });
      box.onchange = () => {
        settings = { ...settings, [key]: box.checked };
        void pushSettings();
      };
      return el("label", {}, box, text);
    };
    const autostart = el("input", { type: "checkbox", disabled: !inTauri(), name: "autostart" });
    if (inTauri()) void isEnabled().then((v) => (autostart.checked = v)).catch(() => {});
    autostart.onchange = () => void (autostart.checked ? enable() : disable()).catch(console.error);

    const reattach = el("button", { onclick: () => void resync().then(refresh) }, "Re-attach now");
    const detach = el("button", {}, "Detach wallpaper");
    detach.onclick = () => {
      detached = !detached;
      detach.textContent = detached ? "Attach wallpaper" : "Detach wallpaper";
      void setAttached(!detached).then(refresh);
    };
    const quit = el("button", { onclick: () => void quitApp() }, "Quit and restore desktop");

    return el(
      "section",
      { className: "card" },
      el("h2", {}, "Wallpaper"),
      el("div", { className: "row" }, el("label", {}, "Frame cap", fps), toggle("paused", "Pause"), toggle("reducedMotion", "Reduced motion")),
      el("div", { className: "row" }, toggle("showDiagnostics", "Diagnostics overlay"), el("label", {}, autostart, "Start with Windows")),
      el("div", { className: "row spaced" }, reattach, detach, quit),
    );
  }

  host.append(controls(), statusBox, windowsBox, el("section", { className: "card" }, el("h2", {}, "Event log"), logBox));
  renderStatus();
  return { refresh };
}
