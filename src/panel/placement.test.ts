import { describe, expect, it } from "vitest";
import { footprintOrigin, ghostTile, IDLE, reduce, type Placement } from "./placement";

const choose = (s: Placement = IDLE): Placement => reduce(s, { type: "choose", kind: "well", footprint: [1, 1] });

describe("placement state machine", () => {
  it("choosing a building starts placement with no spot", () => {
    const s = choose();
    expect(s).toMatchObject({ mode: "placing", kind: "well", moving: null, hover: null, picked: null });
    expect(ghostTile(s)).toBeNull();
  });

  it("hover moves the ghost; a tap picks the spot but builds nothing", () => {
    let s = reduce(choose(), { type: "hover", tile: { col: 3, row: 4 } });
    expect(ghostTile(s)).toEqual({ col: 3, row: 4 });
    s = reduce(s, { type: "tap", tile: { col: 5, row: 6 }, building: null });
    expect(s).toMatchObject({ mode: "placing", picked: { col: 5, row: 6 } });
    // Hover no longer drags the picked spot around.
    s = reduce(s, { type: "hover", tile: { col: 9, row: 9 } });
    expect(ghostTile(s)).toEqual({ col: 5, row: 6 });
  });

  it("a second tap moves the picked spot", () => {
    let s = reduce(choose(), { type: "tap", tile: { col: 1, row: 1 }, building: null });
    s = reduce(s, { type: "tap", tile: { col: 2, row: 7 }, building: 4 });
    expect(ghostTile(s)).toEqual({ col: 2, row: 7 });
  });

  it("tapping off the island while placing keeps the state", () => {
    const s = choose();
    expect(reduce(s, { type: "tap", tile: null, building: null })).toBe(s);
  });

  it("cancel un-picks first, then leaves placement", () => {
    let s = reduce(choose(), { type: "tap", tile: { col: 1, row: 1 }, building: null });
    s = reduce(s, { type: "cancel" });
    expect(s).toMatchObject({ mode: "placing", picked: null });
    expect(reduce(s, { type: "cancel" })).toEqual(IDLE);
  });

  it("tapping a building selects it; tapping empty ground deselects", () => {
    let s = reduce(IDLE, { type: "tap", tile: { col: 1, row: 1 }, building: 12 });
    expect(s).toEqual({ mode: "inspecting", id: 12 });
    s = reduce(s, { type: "tap", tile: { col: 5, row: 5 }, building: null });
    expect(s).toEqual(IDLE);
  });

  it("move starts placement for an existing building", () => {
    const s = reduce({ mode: "inspecting", id: 3 }, { type: "move", id: 3, kind: "cabin", footprint: [2, 2] });
    expect(s).toMatchObject({ mode: "placing", kind: "cabin", moving: 3 });
  });

  it("done returns to idle from anywhere", () => {
    expect(reduce(choose(), { type: "done" })).toEqual(IDLE);
    expect(reduce({ mode: "inspecting", id: 1 }, { type: "done" })).toEqual(IDLE);
  });

  it("a 2x2 footprint is centred on the pointer", () => {
    expect(footprintOrigin({ col: 5, row: 5 }, [2, 2])).toEqual({ col: 5, row: 5 });
    expect(footprintOrigin({ col: 5, row: 5 }, [3, 3])).toEqual({ col: 4, row: 4 });
    const s = reduce(reduce(IDLE, { type: "choose", kind: "x", footprint: [3, 1] }), { type: "hover", tile: { col: 5, row: 5 } });
    expect(ghostTile(s)).toEqual({ col: 4, row: 5 });
  });
});
