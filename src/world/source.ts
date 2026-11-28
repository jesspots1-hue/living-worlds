/**
 * Where a window gets its world from: the simulation in the shell when running
 * inside the app (or the dev bridge with `?sim=`), otherwise (plain browser) a
 * snapshot file given with `?snapshot=<url>` or the static demo world.
 */
import { getWorld, hasSimulation, onWorld } from "../shared/ipc";
import { demoWorld } from "./demo";
import { isWorldView, type WorldView } from "./types";

export async function initialWorld(): Promise<WorldView> {
  if (hasSimulation()) {
    const w = await getWorld();
    if (isWorldView(w)) return w;
    throw new Error("the simulation sent an invalid world");
  }
  const url = new URLSearchParams(location.search).get("snapshot");
  if (url) {
    const w: unknown = await (await fetch(url)).json();
    if (isWorldView(w)) return w;
  }
  return demoWorld();
}

export async function subscribeWorld(cb: (w: WorldView) => void): Promise<void> {
  await onWorld((w) => {
    if (isWorldView(w)) cb(w);
  });
}
