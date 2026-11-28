/**
 * The only module the front end uses to talk to the native shell. Outside
 * Tauri (plain browser during development) calls degrade to no-ops so the
 * renderer can be worked on in a normal browser tab, or, when the page is
 * opened with `?sim=http://127.0.0.1:8787`, go to the development bridge
 * (crates/sim-core/src/bin/sim_devserver.rs), which runs the same simulation
 * code as the app.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { MonitorInfo } from "./monitor";
import type { CatalogEntry, PlacementCheck } from "../world/types";
import type { WallpaperSettings } from "./settings";

export interface WindowStatus {
  label: string;
  monitor: string;
  rect_in_parent: MonitorInfo["rect"] | null;
  health: string;
}

export interface ShellStatus {
  platform: string;
  windows_build: number | null;
  windows_ubr: number | null;
  layout: string | null;
  attached: boolean;
  last_error: string | null;
  resyncs: number;
  monitors: MonitorInfo[];
  windows: WindowStatus[];
  log: string[];
}

export const inTauri = (): boolean => isTauri();

/** URL of the development simulation bridge, if the page was opened with one. */
export function devSimUrl(): string | null {
  if (inTauri() || typeof location === "undefined") return null;
  const u = new URLSearchParams(location.search).get("sim");
  return u && /^http:\/\/(127\.0\.0\.1|localhost):\d+$/.test(u) ? u : null;
}

/** True when game commands reach a real simulation (the app or the dev bridge). */
export const hasSimulation = (): boolean => inTauri() || devSimUrl() !== null;

async function devInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const res = await fetch(`${devSimUrl()}/invoke/${cmd}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(args),
  });
  const body: unknown = await res.json();
  if (!res.ok) throw new Error(String(body));
  return body as T;
}

/** A game command: the app's simulation, or the dev bridge in a browser. */
async function simInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T | null> {
  if (inTauri()) return invoke<T>(cmd, args);
  if (devSimUrl()) return devInvoke<T>(cmd, args);
  return null;
}

export async function getStatus(): Promise<ShellStatus | null> {
  return inTauri() ? invoke<ShellStatus>("get_status") : null;
}

export interface ViewReport {
  monitor: string | null;
  devicePixelRatio: number;
  cssWidth: number;
  cssHeight: number;
  canvasWidth: number;
  canvasHeight: number;
  resolution: number;
  worldScale: number;
  /** False while the page draws no frames (paused, covered, locked). */
  running: boolean;
  maxFps: number;
}

/** Wallpaper pages report how they render (used by the automated DPI tests). */
export async function reportView(view: ViewReport): Promise<void> {
  if (inTauri()) await invoke("report_view", { view });
}

export async function resync(): Promise<void> {
  if (inTauri()) await invoke("resync");
}

export async function setAttached(attached: boolean): Promise<void> {
  if (inTauri()) await invoke("set_attached", { attached });
}

export async function broadcastSettings(settings: WallpaperSettings): Promise<void> {
  if (inTauri()) await invoke("broadcast_settings", { settings });
}

export async function quitApp(): Promise<void> {
  if (inTauri()) await invoke("quit");
}

export async function onSettings(cb: (s: unknown) => void): Promise<UnlistenFn> {
  return inTauri() ? listen("lw://settings", (e) => cb(e.payload)) : () => {};
}

/** The current world from the simulation in the shell (null outside the app). */
export async function getWorld(): Promise<unknown> {
  return simInvoke<unknown>("get_world");
}

const worldListeners = new Set<(w: unknown) => void>();

/** Called with every new world snapshot (once per simulated minute, and after each action). */
export async function onWorld(cb: (w: unknown) => void): Promise<UnlistenFn> {
  if (inTauri()) return listen("lw://world", (e) => cb(e.payload));
  if (!devSimUrl()) return () => {};
  worldListeners.add(cb);
  const timer = setInterval(() => void getWorld().then((w) => cb(w)).catch(() => {}), 1000);
  return () => {
    clearInterval(timer);
    worldListeners.delete(cb);
  };
}

/** The dev bridge has no events: after an action, push the new world to listeners ourselves. */
async function afterAction(r: PlacementCheck): Promise<PlacementCheck> {
  if (!inTauri() && devSimUrl() && worldListeners.size) {
    const w = await getWorld();
    for (const cb of worldListeners) cb(w);
  }
  return r;
}

const OUTSIDE_APP: PlacementCheck = { ok: false, message: "Building works inside the Living Worlds app." };

export async function getCatalog(): Promise<CatalogEntry[] | null> {
  return simInvoke<CatalogEntry[]>("get_catalog");
}

export async function checkPlacement(kind: string, col: number, row: number, moving: number | null): Promise<PlacementCheck> {
  return (await simInvoke<PlacementCheck>("check_placement", { kind, col, row, moving })) ?? OUTSIDE_APP;
}

export async function placeBuilding(kind: string, col: number, row: number): Promise<PlacementCheck> {
  const r = await simInvoke<PlacementCheck>("place_building", { kind, col, row });
  return r ? afterAction(r) : OUTSIDE_APP;
}

export async function moveBuilding(id: number, col: number, row: number): Promise<PlacementCheck> {
  const r = await simInvoke<PlacementCheck>("move_building", { id, col, row });
  return r ? afterAction(r) : OUTSIDE_APP;
}

export async function removeBuilding(id: number): Promise<PlacementCheck> {
  const r = await simInvoke<PlacementCheck>("remove_building", { id });
  return r ? afterAction(r) : OUTSIDE_APP;
}

/**
 * This window's monitor changed. Listens on the current window only: the
 * global `listen` would also receive the events sent to the other monitors'
 * windows, and a window would take on another monitor's size.
 */
export async function onMonitor(cb: (m: unknown) => void): Promise<UnlistenFn> {
  return inTauri() ? getCurrentWebviewWindow().listen("lw://monitor", (e) => cb(e.payload)) : () => {};
}

/** Whether this wallpaper can be seen (decided by the shell every 2 s). */
export interface Activity {
  coveredBy: string | null;
  locked: boolean;
  onBattery: boolean;
}

export async function getActivity(): Promise<Activity | null> {
  return inTauri() ? invoke<Activity>("get_activity") : null;
}

export async function onActivity(cb: (a: Activity) => void): Promise<UnlistenFn> {
  return inTauri() ? getCurrentWebviewWindow().listen<Activity>("lw://activity", (e) => cb(e.payload)) : () => {};
}

/** The monitor this wallpaper window covers now, as the shell sees it. */
export async function getMonitor(): Promise<unknown> {
  return inTauri() ? invoke<unknown>("get_monitor") : null;
}
