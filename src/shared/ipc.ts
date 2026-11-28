/**
 * The only module the front end uses to talk to the native shell. Outside
 * Tauri (plain browser during development) calls degrade to no-ops so the
 * renderer can be worked on in a normal browser tab.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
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

export async function getStatus(): Promise<ShellStatus | null> {
  return inTauri() ? invoke<ShellStatus>("get_status") : null;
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
  return inTauri() ? invoke<unknown>("get_world") : null;
}

/** Called with every new world snapshot (once per simulated minute). */
export async function onWorld(cb: (w: unknown) => void): Promise<UnlistenFn> {
  return inTauri() ? listen("lw://world", (e) => cb(e.payload)) : () => {};
}

const OUTSIDE_APP: PlacementCheck = { ok: false, message: "Building works inside the Living Worlds app." };

export async function getCatalog(): Promise<CatalogEntry[] | null> {
  return inTauri() ? invoke<CatalogEntry[]>("get_catalog") : null;
}

export async function checkPlacement(kind: string, col: number, row: number, moving: number | null): Promise<PlacementCheck> {
  return inTauri() ? invoke<PlacementCheck>("check_placement", { kind, col, row, moving }) : OUTSIDE_APP;
}

export async function placeBuilding(kind: string, col: number, row: number): Promise<PlacementCheck> {
  return inTauri() ? invoke<PlacementCheck>("place_building", { kind, col, row }) : OUTSIDE_APP;
}

export async function moveBuilding(id: number, col: number, row: number): Promise<PlacementCheck> {
  return inTauri() ? invoke<PlacementCheck>("move_building", { id, col, row }) : OUTSIDE_APP;
}

export async function removeBuilding(id: number): Promise<PlacementCheck> {
  return inTauri() ? invoke<PlacementCheck>("remove_building", { id }) : OUTSIDE_APP;
}

export async function onMonitor(cb: (m: unknown) => void): Promise<UnlistenFn> {
  return inTauri() ? listen("lw://monitor", (e) => cb(e.payload)) : () => {};
}
