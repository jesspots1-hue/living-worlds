/**
 * The Living Worlds window: a compact game interface over the same forest as
 * the wallpaper. Resource bar on top, the world in the middle (zoom, pan, tap
 * to place or select), and three tabs: Build, Journal and Settings.
 */
import { hasSimulation, inTauri } from "../shared/ipc";
import { initialWorld, subscribeWorld } from "../world/source";
import { mountDesktopTab } from "./desktop";
import { el, loadJson, saveJson } from "./dom";
import { createGameUi } from "./game";
import { mountWorldView } from "./worldView";
import "./panel.css";

type TabId = "build" | "journal" | "settings";
const TAB_KEY = "lw.panel.tab";

const root = document.getElementById("app")!;
const worldHost = el("div", { className: "world-view" });
const worldBox = el("section", { className: "world" }, worldHost);
const tabBar = el("nav", { className: "tabs", role: "tablist" });
const pages: Record<TabId, HTMLElement> = {
  build: el("div", { className: "page", role: "tabpanel", dataset: { tab: "build" } }),
  journal: el("div", { className: "page", role: "tabpanel", dataset: { tab: "journal" } }),
  settings: el("div", { className: "page", role: "tabpanel", dataset: { tab: "settings" } }),
};
const LABELS: Record<TabId, string> = { build: "Build", journal: "Journal", settings: "Settings" };

let tab: TabId = loadJson<TabId>(TAB_KEY, "build");
if (!(tab in pages)) tab = "build";

function showTab(t: TabId): void {
  tab = t;
  saveJson(TAB_KEY, t);
  for (const [id, page] of Object.entries(pages)) page.hidden = id !== t;
  for (const b of tabBar.querySelectorAll("button")) b.setAttribute("aria-selected", String(b.dataset.tab === t));
}
for (const t of Object.keys(pages) as TabId[]) {
  tabBar.append(el("button", { role: "tab", dataset: { tab: t }, onclick: () => showTab(t) }, LABELS[t]));
}

const desktop = mountDesktopTab(pages.settings);
const banner = hasSimulation() ? null : el("p", { className: "banner" }, "Browser preview: a fixed demo forest. Open the Living Worlds app for the living one.");

root.append(...[banner, worldBox, tabBar, pages.build, pages.journal, pages.settings].filter((x): x is HTMLElement => !!x));
showTab(tab);

void (async () => {
  try {
    const world = await initialWorld();
    const game = createGameUi(world);
    root.prepend(game.resourceBar);
    pages.build.append(game.buildTab);
    pages.journal.append(game.journalTab);
    worldBox.append(game.worldOverlay);
    const { scene, refit } = await mountWorldView(worldHost, world, {
      onHover: (p) => game.hover(p ? scene.tileAtScreen(p.x, p.y) : null),
      onTap: (p) => game.tap(scene.tileAtScreen(p.x, p.y)),
    });
    worldBox.append(el("button", { className: "fit", title: "Show the whole forest", ariaLabel: "Show the whole forest", onclick: refit }, "⤢"));
    game.attach(scene);
    game.onPlacing = () => worldBox.scrollIntoView({ block: "nearest" });
    await subscribeWorld((w) => {
      scene.setWorld(w);
      game.setWorld(w);
    });
    // For automated interface tests: where things are and what is on screen.
    (window as unknown as { __lw?: unknown }).__lw = {
      tileToScreen: (c: number, r: number) => scene.tileToScreen(c, r),
      stats: () => scene.stats(),
    };
    document.body.dataset.ready = "true";
  } catch (e: unknown) {
    worldHost.textContent = `The world could not start: ${String(e)}`;
  }
})();

void desktop.refresh();
setInterval(() => {
  // Also off the Settings tab: a refresh re-sends the settings to new wallpaper windows.
  if (document.visibilityState === "visible" && inTauri()) void desktop.refresh();
}, 2000);
