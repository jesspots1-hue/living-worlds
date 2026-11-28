/**
 * What the player is doing with buildings, as a small pure state machine so it
 * can be unit tested without a renderer or the shell.
 *
 *   idle ──choose──▶ placing ──tap tile──▶ placing (spot picked, waits for confirm)
 *     ▲  ◀──cancel──┘   ▲                       │ confirm → the caller sends the action
 *     │                 └──────move─────── inspecting ◀──tap building── idle
 *     └────────────────tap empty / cancel / removed───┘
 *
 * Nothing is built or moved by a tap alone: a spot is picked first and only an
 * explicit confirm sends the action.
 */
export interface Tile {
  col: number;
  row: number;
}

export type Placement =
  | { mode: "idle" }
  | {
      mode: "placing";
      kind: string;
      /** Id of the building being moved, or null for a new one. */
      moving: number | null;
      footprint: [number, number];
      /** Tile under the pointer (top-left of the footprint). */
      hover: Tile | null;
      /** Spot the player picked, waiting for confirm. */
      picked: Tile | null;
    }
  | { mode: "inspecting"; id: number };

export type PlacementEvent =
  | { type: "choose"; kind: string; footprint: [number, number] }
  | { type: "move"; id: number; kind: string; footprint: [number, number] }
  | { type: "hover"; tile: Tile | null }
  | { type: "tap"; tile: Tile | null; building: number | null }
  | { type: "cancel" }
  | { type: "done" };

export const IDLE: Placement = { mode: "idle" };

/** Keep a footprint's top-left so the whole footprint stays near the pointer: the pointer is its centre. */
export function footprintOrigin(tile: Tile, footprint: [number, number]): Tile {
  return { col: tile.col - Math.floor((footprint[0] - 1) / 2), row: tile.row - Math.floor((footprint[1] - 1) / 2) };
}

export function reduce(s: Placement, e: PlacementEvent): Placement {
  switch (e.type) {
    case "choose":
      return { mode: "placing", kind: e.kind, moving: null, footprint: e.footprint, hover: null, picked: null };
    case "move":
      return { mode: "placing", kind: e.kind, moving: e.id, footprint: e.footprint, hover: null, picked: null };
    case "hover":
      if (s.mode !== "placing" || s.picked) return s;
      return { ...s, hover: e.tile ? footprintOrigin(e.tile, s.footprint) : null };
    case "tap":
      if (s.mode === "placing") {
        if (!e.tile) return s;
        const spot = footprintOrigin(e.tile, s.footprint);
        return { ...s, hover: spot, picked: spot };
      }
      if (e.building !== null) return { mode: "inspecting", id: e.building };
      return IDLE;
    case "cancel":
      // While a spot is picked, cancel first un-picks it; a second cancel leaves placement.
      if (s.mode === "placing" && s.picked) return { ...s, picked: null };
      return IDLE;
    case "done":
      return IDLE;
  }
}

/** The tile the ghost should be drawn at, if any. */
export function ghostTile(s: Placement): Tile | null {
  return s.mode === "placing" ? (s.picked ?? s.hover) : null;
}
