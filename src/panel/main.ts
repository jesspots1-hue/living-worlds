/**
 * Phase 0 control panel: shows what the native layer did, lets the tester
 * change wallpaper settings, and collects the results of the manual Windows
 * checks into a report that can be copied and sent back.
 */
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import {
  broadcastSettings,
  getStatus,
  inTauri,
  quitApp,
  resync,
  setAttached,
  type ShellStatus,
} from "../shared/ipc";
import { DEFAULT_SETTINGS, FPS_OPTIONS, normalizeSettings, type WallpaperSettings } from "../shared/settings";
import "./panel.css";

const SETTINGS_KEY = "lw.phase0.settings";
const CHECKS_KEY = "lw.phase0.checks";

/** The Phase 0 acceptance checks, verified by a person on Windows. */
const CHECKS = [
  ["behind-icons", "The forest renders behind the desktop icons"],
  ["icons-clickable", "Icons can be clicked, dragged, renamed; right-click desktop menu works"],
  ["taskbar", "Taskbar, Start, tray and notifications work normally"],
  ["animates", "The water shimmers and trees sway"],
  ["panel", "This panel opens from the tray and closes back to a clean desktop"],
  ["survives", "Survives Win+D, sleep/wake, lock/unlock and Explorer restart"],
  ["multimon", "Each monitor shows its own forest, corners line up with the screen edges"],
  ["dpi", "Text and scene look sharp at 125%/150% scaling (and mixed scaling)"],
  ["startup", "With autostart on, it attaches after sign-in without manual steps"],
  ["quit", "Quit restores the normal wallpaper"],
] as const;

type CheckState = Record<string, "untested" | "pass" | "fail">;

function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function save(key: string, value: unknown): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* storage unavailable: settings just won't persist */
  }
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> = {},
  ...children: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
}

let settings: WallpaperSettings = normalizeSettings(load(SETTINGS_KEY, DEFAULT_SETTINGS));
const checks: CheckState = load<CheckState>(CHECKS_KEY, {});
let status: ShellStatus | null = null;
let lastResyncs = -1;
let detached = false;

const root = document.getElementById("app")!;
const statusBox = el("section");
const windowsBox = el("section");
const logBox = el("pre", { className: "log" });

async function pushSettings(): Promise<void> {
  save(SETTINGS_KEY, settings);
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
  const fps = el("select");
  for (const f of FPS_OPTIONS) fps.append(el("option", { value: String(f), selected: f === settings.fps }, `${f} FPS`));
  fps.onchange = () => {
    settings = { ...settings, fps: Number(fps.value) };
    void pushSettings();
  };
  const toggle = (key: "paused" | "showDiagnostics" | "reducedMotion", text: string): HTMLLabelElement => {
    const box = el("input", { type: "checkbox", checked: settings[key] });
    box.onchange = () => {
      settings = { ...settings, [key]: box.checked };
      void pushSettings();
    };
    return el("label", {}, box, text);
  };
  const autostart = el("input", { type: "checkbox", disabled: !inTauri() });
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
    {},
    el("h2", {}, "Wallpaper"),
    el("div", { className: "row" }, el("label", {}, "Frame cap", fps), toggle("paused", "Pause"), toggle("reducedMotion", "Reduced motion")),
    el("div", { className: "row" }, toggle("showDiagnostics", "Diagnostics overlay"), el("label", {}, autostart, "Start with Windows")),
    el("div", { className: "row spaced" }, reattach, detach, quit),
  );
}

function checklist(): HTMLElement {
  const box = el("div", { className: "checks" });
  for (const [id, text] of CHECKS) {
    const sel = el("select");
    for (const v of ["untested", "pass", "fail"] as const) sel.append(el("option", { value: v, selected: (checks[id] ?? "untested") === v }, v));
    sel.onchange = () => {
      checks[id] = sel.value as CheckState[string];
      save(CHECKS_KEY, checks);
    };
    box.append(el("label", {}, sel, text));
  }
  const copy = el("button", { className: "primary" }, "Copy test report");
  copy.onclick = async () => {
    const report = {
      generated: new Date().toISOString(),
      checks: Object.fromEntries(CHECKS.map(([id]) => [id, checks[id] ?? "untested"])),
      settings,
      status,
    };
    try {
      await navigator.clipboard.writeText(JSON.stringify(report, null, 2));
      copy.textContent = "Copied";
    } catch {
      copy.textContent = "Copy failed";
    }
    setTimeout(() => (copy.textContent = "Copy test report"), 2000);
  };
  return el(
    "section",
    {},
    el("h2", {}, "Phase 0 checks (you verify these)"),
    box,
    el("div", { className: "row spaced" }, copy),
  );
}

root.append(
  el("header", {}, el("h1", {}, "Living Worlds"), el("p", { className: "sub" }, "Phase 0 wallpaper proof of concept. The forest is placeholder art.")),
  statusBox,
  windowsBox,
  controls(),
  checklist(),
  el("section", {}, el("h2", {}, "Event log"), logBox),
);

renderStatus();
void refresh();
setInterval(() => {
  if (document.visibilityState === "visible") void refresh();
}, 2000);
