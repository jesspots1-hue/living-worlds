/**
 * The only module the front end uses to talk to the native shell. Outside
 * Tauri (plain browser during development) calls degrade to no-ops so the
 * renderer can be worked on in a normal browser tab.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { MonitorInfo } from "./monitor";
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
