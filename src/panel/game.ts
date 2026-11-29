/**
 * The game side of the panel: resource bar, the Build and Journal tabs, and
 * building placement on the world view (ghost, explicit confirm, inspector with
 * Move and Remove). All rules live in the simulation; this only asks and shows.
 */
import { buildingKey } from "../assets/sprites";
import type { WorldRenderer } from "../render/worldRenderer";
import { checkPlacement, getCatalog, hasSimulation, moveBuilding, placeBuilding, removeBuilding } from "../shared/ipc";
import type { CatalogEntry, Cost, PlacementCheck, WorldView } from "../world/types";
import { ago, el, timeOfDay } from "./dom";
import { ghostTile, IDLE, reduce, type Placement, type PlacementEvent, type Tile } from "./placement";
import { thumbnail } from "./thumbs";

const RESOURCES: { key: keyof Cost; label: string }[] = [
  { key: "sunlight", label: "Sunlight" },
  { key: "water", label: "Water" },
  { key: "wood", label: "Wood" },
  { key: "essence", label: "Essence" },
];

function costChips(cost: Cost, have?: Cost): HTMLElement {
  const box = el("span", { className: "cost" });
  for (const r of RESOURCES) {
    const n = cost[r.key];
    if (!n) continue;
    const short = have && have[r.key] < n;
    box.append(el("span", { className: `chip res-${r.key}${short ? " short" : ""}`, title: r.label }, el("i"), String(n)));
  }
  return box;
}

export interface GameUi {
  resourceBar: HTMLElement;
  buildTab: HTMLElement;
  journalTab: HTMLElement;
  /** Overlay shown on top of the world view (placement bar, inspector). */
  worldOverlay: HTMLElement;
  attach(scene: WorldRenderer): void;
  setWorld(w: WorldView): void;
  /** Called when the player starts placing, so the panel can show the world. */
  onPlacing: (() => void) | null;
  /** Pointer input from the world view, already converted to tiles. */
  hover(t: Tile | null): void;
  tap(t: Tile | null): void;
}

export function createGameUi(initial: WorldView): GameUi {
  let world = initial;
  let scene: WorldRenderer | null = null;
  let catalog: CatalogEntry[] = [];
  let state: Placement = IDLE;
  let check: PlacementCheck | null = null;
  let checkSeq = 0;
  let busy = false;
  let toast = "";
  let toastTimer = 0;

  const resourceBar = el("div", { className: "resources", role: "status" });
  const clock = el("span", { className: "clock" });
  const buildTab = el("div", { className: "build-tab" });
  const journalTab = el("div", { className: "journal-tab" });
  const worldOverlay = el("div", { className: "world-overlay" });

  const entry = (kind: string): CatalogEntry | undefined => catalog.find((c) => c.kind === kind);
  const fp = (kind: string): [number, number] => {
    const f = entry(kind)?.footprint;
    return f ? [f[0], f[1]] : [1, 1];
  };

  function renderResources(): void {
    resourceBar.replaceChildren(
      ...RESOURCES.map((r) =>
        el(
          "span",
          { className: `chip res-${r.key}`, title: r.label, dataset: { resource: r.key } },
          el("i"),
          el("b", {}, String(Math.floor(world.resources[r.key]))),
          el("small", {}, r.label),
        ),
      ),
      clock,
    );
    clock.textContent = timeOfDay(world.minuteOfDay);
  }

  function renderBuild(): void {
    if (!hasSimulation()) {
      buildTab.replaceChildren(
        el("p", { className: "sub" }, "Building works inside the Living Worlds app, where the forest simulation runs."),
      );
      return;
    }
    const list = el("div", { className: "cards" });
    const sorted = [...catalog].sort((a, b) => Number(b.unlocked) - Number(a.unlocked) || total(a.cost) - total(b.cost));
    for (const c of sorted) {
      const placing = state.mode === "placing" && state.moving === null && state.kind === c.kind;
      const card = el(
        "button",
        {
          className: `card build${c.unlocked ? "" : " locked"}${placing ? " active" : ""}`,
          disabled: !c.unlocked,
          dataset: { kind: c.kind },
          onclick: () => {
            if (!c.unlocked) return;
            dispatch({ type: "choose", kind: c.kind, footprint: [c.footprint[0], c.footprint[1]] });
          },
        },
        thumbnail(buildingKey(c.kind), 44),
        el(
          "span",
          { className: "info" },
          el("b", {}, c.name, c.built ? el("small", {}, ` ×${c.built}`) : null),
          el("span", { className: "desc" }, c.description),
          c.unlocked ? costChips(c.cost, world.resources) : el("span", { className: "needs" }, `Unlocks with ${c.needs}`),
        ),
      );
      list.append(card);
    }
    buildTab.replaceChildren(el("p", { className: "sub" }, "Pick a building, then a spot in the forest. Nothing is built until you confirm."), list);
  }

  function renderJournal(): void {
    const found = world.discoveries ?? [];
    const totalCount = world.discoveriesTotal ?? found.length;
    const disc = el("div", { className: "discoveries" });
    for (const d of [...found].sort((a, b) => b.wallMs - a.wallMs)) {
      disc.append(
        el("div", { className: "card discovery", dataset: { id: d.id } }, el("b", {}, d.title), el("span", {}, d.text), el("small", {}, ago(d.wallMs, world.wallMs))),
      );
    }
    for (let i = found.length; i < totalCount; i++) disc.append(el("div", { className: "card discovery unknown" }, el("b", {}, "Not yet discovered")));
    const events = el("ol", { className: "events" });
    for (const e of [...(world.journal ?? [])].reverse().slice(0, 40)) {
      events.append(el("li", { dataset: { kind: e.kind } }, el("span", {}, e.text), el("small", {}, ago(e.wallMs, world.wallMs))));
    }
    journalTab.replaceChildren(
      el("h2", {}, `Discoveries · ${found.length} of ${totalCount}`),
      disc,
      el("h2", {}, "Recently in the forest"),
      events.children.length ? events : el("p", { className: "sub" }, "Nothing has happened yet. Give it time."),
    );
  }

  function setToast(text: string): void {
    toast = text;
    renderOverlay();
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast = "";
      renderOverlay();
    }, 4000);
  }

  async function confirm(): Promise<void> {
    if (state.mode !== "placing" || !state.picked || busy) return;
    busy = true;
    renderOverlay();
    const { kind, moving, picked } = state;
    const r = moving === null ? await placeBuilding(kind, picked.col, picked.row) : await moveBuilding(moving, picked.col, picked.row);
    busy = false;
    if (r.ok) {
      setToast(moving === null ? `${entry(kind)?.name ?? kind} built.` : "Moved.");
      dispatch({ type: "done" });
    } else {
      check = r;
      renderOverlay();
    }
    void refreshCatalog();
  }

  async function remove(id: number): Promise<void> {
    if (busy) return;
    busy = true;
    const r = await removeBuilding(id);
    busy = false;
    setToast(r.ok ? "Removed. Half of its cost came back." : r.message);
    if (r.ok) dispatch({ type: "done" });
    else renderOverlay();
    void refreshCatalog();
  }

  let overlayKey = "";
  function renderOverlay(): void {
    // Rebuild only when something visible changed: world updates arrive every
    // minute (every second from the dev bridge) and replacing the buttons
    // under the pointer would swallow clicks.
    const inspected = state.mode === "inspecting" ? (world.buildings ?? []).find((x) => x.id === (state as { id: number }).id) : null;
    const key = JSON.stringify([state, check, busy, toast, inspected, catalog.length]);
    if (key === overlayKey) {
      updateGhost();
      return;
    }
    overlayKey = key;
    const parts: HTMLElement[] = [];
    if (state.mode === "placing") {
      const s = state;
      const name = entry(s.kind)?.name ?? s.kind;
      const verb = s.moving === null ? "Build" : "Move";
      let msg: string;
      let cls = "";
      if (!s.picked) msg = `${verb} ${name}: tap a spot in the forest.`;
      else if (!check) msg = "Checking…";
      else if (check.ok) msg = s.moving === null ? `${name} can go here.` : `${name} can move here.`;
      else {
        msg = check.message;
        cls = "bad";
      }
      parts.push(
        el(
          "div",
          { className: "bar placing", dataset: { state: s.picked ? (check?.ok ? "ready" : "blocked") : "choosing" } },
          el("span", { className: `msg ${cls}` }, msg),
          el(
            "span",
            { className: "actions" },
            s.picked
              ? el("button", { className: "primary", name: "confirm", disabled: busy || !check?.ok, onclick: () => void confirm() }, s.moving === null ? "Build here" : "Move here")
              : null,
            el("button", { name: "cancel", onclick: () => dispatch({ type: "cancel" }) }, s.picked ? "Back" : "Cancel"),
          ),
        ),
      );
    } else if (state.mode === "inspecting") {
      const id = state.id;
      const b = (world.buildings ?? []).find((x) => x.id === id);
      const c = b ? entry(b.kind) : undefined;
      if (b) {
        parts.push(
          el(
            "div",
            { className: "bar inspector", dataset: { id: String(id) } },
            thumbnail(buildingKey(b.kind), 40),
            el("span", { className: "info" }, el("b", {}, c?.name ?? b.kind), el("span", { className: "desc" }, `${c?.description ?? ""} Built ${ago(b.builtMs, world.wallMs)}.`)),
            el(
              "span",
              { className: "actions" },
              el("button", { name: "move", onclick: () => dispatch({ type: "move", id, kind: b.kind, footprint: fp(b.kind) }) }, "Move"),
              el("button", { name: "remove", title: "Returns half of its cost", onclick: () => void remove(id) }, "Remove"),
              el("button", { name: "close", ariaLabel: "Close", onclick: () => dispatch({ type: "done" }) }, "×"),
            ),
          ),
        );
      }
    }
    if (toast) parts.push(el("div", { className: "toast", role: "status" }, toast));
    worldOverlay.replaceChildren(...parts);
    updateGhost();
  }

  function updateGhost(): void {
    if (!scene) return;
    const t = ghostTile(state);
    const ok = check?.ok ?? false;
    scene.setOverlay(
      state.mode === "placing" && t ? { kind: state.kind, col: t.col, row: t.row, footprint: state.footprint, ok } : null,
      state.mode === "inspecting" ? state.id : state.mode === "placing" ? state.moving : null,
    );
  }

  let lastChecked = "";
  function requestCheck(): void {
    if (state.mode !== "placing") return;
    const t = ghostTile(state);
    if (!t) {
      check = null;
      lastChecked = "";
      return;
    }
    const key = `${state.kind}:${state.moving}:${t.col},${t.row}`;
    if (key === lastChecked) return;
    lastChecked = key;
    const seq = ++checkSeq;
    const { kind, moving } = state;
    void checkPlacement(kind, t.col, t.row, moving).then((r) => {
      if (seq !== checkSeq) return; // a newer tile was asked for
      check = r;
      renderOverlay();
    });
  }

  function dispatch(e: PlacementEvent): void {
    const before = state;
    state = reduce(state, e);
    if (state === before) return;
    if (state.mode !== "placing") {
      check = null;
      lastChecked = "";
    }
    if (e.type === "choose" || e.type === "move") {
      check = null;
      lastChecked = "";
      ui.onPlacing?.();
    }
    requestCheck();
    renderOverlay();
    if (e.type !== "hover") renderBuild();
  }

  async function refreshCatalog(): Promise<void> {
    const c = await getCatalog().catch(() => null);
    if (!c) return;
    const changed = JSON.stringify(c) !== JSON.stringify(catalog);
    catalog = c;
    if (scene) scene.setFootprints(Object.fromEntries(c.map((x) => [x.kind, [x.footprint[0], x.footprint[1]] as [number, number]])));
    if (changed) renderBuild();
  }

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") dispatch({ type: "cancel" });
    if (e.key === "Enter" && state.mode === "placing" && state.picked && check?.ok) void confirm();
  });

  const ui: GameUi = {
    resourceBar,
    buildTab,
    journalTab,
    worldOverlay,
    onPlacing: null,
    hover: (t) => dispatch({ type: "hover", tile: t }),
    tap: (t) => dispatch({ type: "tap", tile: t, building: t && scene ? (scene.buildingAtTile(t.col, t.row)?.id ?? null) : null }),
    attach(s) {
      scene = s;
      void refreshCatalog();
      updateGhost();
    },
    setWorld(w) {
      const journalChanged = w.journal?.length !== world.journal?.length || w.discoveries?.length !== world.discoveries?.length || w.journal?.at(-1)?.wallMs !== world.journal?.at(-1)?.wallMs;
      world = w;
      renderResources();
      if (journalChanged) renderJournal();
      // A building can vanish (removed elsewhere) while inspected.
      if (state.mode === "inspecting" && !(w.buildings ?? []).some((b) => b.id === (state as { id: number }).id)) dispatch({ type: "done" });
      // Resources changed: affordability on the cards and the current check may change.
      void refreshCatalog();
      lastChecked = "";
      requestCheck();
      updateGhost();
    },
  };

  renderResources();
  renderBuild();
  renderJournal();
  return ui;
}

function total(c: Cost): number {
  return c.sunlight + c.water + c.wood + c.essence;
}
