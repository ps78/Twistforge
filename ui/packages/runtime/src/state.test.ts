// The runtime against the real engine: the same turns must give the same state in both.

import { describe, expect, it } from "vitest";
import type { AlgorithmResult, CompiledPuzzle, PuzzleSpec, Turn } from "@twistforge/engine";
import { compileSync, resultSync } from "@twistforge/engine/node";
import {
  applyTurn,
  cloneState,
  invertTurn,
  isTurn,
  layerCount,
  piecesInLayers,
  positions,
  sameState,
  solvedState,
} from "./state";
import { emptyHistory, mapHistory, record, redo, undo } from "./history";

const cubes = new Map<number, CompiledPuzzle>();
const cube = (size: number) => {
  let p = cubes.get(size);
  if (!p) cubes.set(size, (p = compileSync({ family: "cube", size })));
  return p;
};

/** A small seeded generator (mulberry32), so a failure can be replayed. */
function random(seed: number) {
  let a = seed >>> 0;
  return (bound: number) => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return Math.floor((((t ^ (t >>> 14)) >>> 0) / 4294967296) * bound);
  };
}

function randomTurns(puzzle: CompiledPuzzle, count: number, seed: number): Turn[] {
  const next = random(seed);
  return Array.from({ length: count }, () => {
    const axis = next(puzzle.axes.length);
    const n = layerCount(puzzle, axis);
    const a = next(n);
    const b = next(n);
    return { axis, layers: [Math.min(a, b), Math.max(a, b)], amount: 1 + next(puzzle.axes[axis]!.order - 1) };
  });
}

describe("the runtime state", () => {
  it("matches the engine after random turns on the Pyraminx, the Megaminx, the octahedra and the icosahedra", () => {
    const specs: PuzzleSpec[] = [
      { family: "pyraminx", size: 3 },
      { family: "megaminx", size: 3 },
      { family: "faceOctahedron", size: 4 },
      { family: "vertexOctahedron", size: 3 },
      { family: "faceIcosahedron", size: 3 },
      { family: "vertexIcosahedron", size: 4 },
    ];
    for (const spec of specs) {
      const p = compileSync(spec);
      for (const seed of [1, 2, 3]) {
        const turns = randomTurns(p, 40, seed);
        const state = solvedState(p);
        for (const t of turns) applyTurn(p, state, t);
        const engine = resultSync({ kind: "algorithm", puzzle: spec, turns }) as AlgorithmResult;
        expect(state.orbits).toEqual(engine.state);
      }
    }
  });

  it("matches the engine after random turns, for every size", () => {
    for (const size of [2, 3, 4, 5, 7]) {
      const p = cube(size);
      for (const seed of [1, 2, 3]) {
        const turns = randomTurns(p, 40, seed * 100 + size);
        const state = solvedState(p);
        for (const t of turns) applyTurn(p, state, t);
        const engine = resultSync({ kind: "algorithm", puzzle: { family: "cube", size }, turns }) as AlgorithmResult;
        expect(state.orbits).toEqual(engine.state);
      }
    }
  });

  it("is undone by the inverse turns, and four quarter turns are nothing", () => {
    const p = cube(4);
    const turns = randomTurns(p, 30, 9);
    const state = solvedState(p);
    for (const t of turns) applyTurn(p, state, t);
    expect(sameState(state, solvedState(p))).toBe(false);
    for (const t of [...turns].reverse()) applyTurn(p, state, invertTurn(p, t));
    expect(sameState(state, solvedState(p))).toBe(true);

    const r: Turn = { axis: 0, layers: [0, 0], amount: 1 };
    const s = solvedState(p);
    for (let i = 0; i < 4; i++) applyTurn(p, s, r);
    expect(sameState(s, solvedState(p))).toBe(true);
  });

  it("knows which pieces a layer holds", () => {
    const p = cube(3);
    const state = solvedState(p);
    expect(piecesInLayers(p, state, 0, [0, 0])).toHaveLength(9);
    // The middle slice of a 3×3×3: four edges and four centres (the core is not a piece).
    expect(piecesInLayers(p, state, 0, [1, 1])).toHaveLength(8);
    expect(piecesInLayers(p, state, 0, [0, 2])).toHaveLength(26);
    // R lifts the front-right column into U: the edge FR and the corner DFR are new there
    // (UFR was in U already).
    const before = new Set(piecesInLayers(p, state, 1, [0, 0]));
    applyTurn(p, state, { axis: 0, layers: [0, 0], amount: 1 });
    const after = piecesInLayers(p, state, 1, [0, 0]);
    expect(after).toHaveLength(9);
    expect(after.filter((x) => !before.has(x))).toHaveLength(2);
    // Every piece is somewhere, and no two in one place.
    expect(new Set(positions(p, state)).size).toBe(p.pieces.length);
  });

  it("says which turns exist", () => {
    const p = cube(3);
    expect(isTurn(p, { axis: 0, layers: [0, 2], amount: 1 })).toBe(true);
    expect(isTurn(p, { axis: 3, layers: [0, 0], amount: 1 })).toBe(false);
    expect(isTurn(p, { axis: 0, layers: [1, 0], amount: 1 })).toBe(false);
    expect(isTurn(p, { axis: 0, layers: [0, 3], amount: 1 })).toBe(false);
    expect(isTurn(p, { axis: 0, layers: [0, 0], amount: 4 })).toBe(false);
  });

  it("copies without sharing", () => {
    const p = cube(2);
    const a = solvedState(p);
    const b = cloneState(a);
    applyTurn(p, b, { axis: 1, layers: [0, 0], amount: 1 });
    expect(sameState(a, solvedState(p))).toBe(true);
  });
});

describe("the history", () => {
  it("undoes, redoes, and forgets the redo list on a new move", () => {
    let h = record(record(emptyHistory<string>(), "R"), "U");
    const [afterUndo, undone] = undo(h)!;
    expect(undone).toBe("U");
    expect(afterUndo).toEqual({ done: ["R"], undone: ["U"] });
    const [afterRedo, redone] = redo(afterUndo)!;
    expect(redone).toBe("U");
    expect(afterRedo).toEqual(h);
    h = record(afterUndo, "F");
    expect(h).toEqual({ done: ["R", "F"], undone: [] });
    expect(undo(emptyHistory())).toBeUndefined();
    expect(redo(h)).toBeUndefined();
    expect(mapHistory(h, (m) => m.toLowerCase())).toEqual({ done: ["r", "f"], undone: [] });
  });
});
