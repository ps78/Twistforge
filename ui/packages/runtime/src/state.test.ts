// The runtime against the real engine: the same turns must give the same state in both.

import { describe, expect, it } from "vitest";
import type { AlgorithmResult, CompiledPuzzle, PuzzleSpec, Turn } from "@twistforge/engine";
import { compileSync, resultSync, runSync } from "@twistforge/engine/node";
import {
  applyTurn,
  cloneState,
  invertTurn,
  isBlocked,
  isTurn,
  layerCount,
  isLayerStuck,
  layerOf,
  layersOf,
  makeTurn,
  piecesInLayers,
  positions,
  sameState,
  solvedState,
} from "./state";
import { emptyHistory, mapHistory, record, redo, undo } from "./history";

/** Each cube compiled once for the whole file. */
const cubes = new Map<number, CompiledPuzzle>();
/** The compiled `size`-cube. */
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

/** `count` random turns of `puzzle`: any axis, any block of layers, any amount but zero. */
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

  it("turns jamming cuboids as the engine does, and blocks the same turns", () => {
    const specs: PuzzleSpec[] = [
      { family: "cuboid", size: [2, 3, 4] },
      { family: "cuboid", size: [2, 2, 4] },
      // The owner's: random turns that would leave pieces hanging free are refused on both sides.
      { family: "cuboid", size: [2, 2, 6] },
      // The owner's: inside faces show only on the sides of pieces that stick out.
      { family: "cuboid", size: [4, 4, 6] },
      { family: "cuboid", size: [3, 3, 5] },
      { family: "cuboid", size: [5, 2, 7] },
      // The cube-shaped ones: the II's thin top layers turn round its white centre's strips.
      { family: "cubeShaped", model: "3x3x9" },
      { family: "cubeShaped", model: "3x3x9-ii" },
      { family: "cubeShaped", model: "3x3x5" },
      // The owner's bandaged cube: turns that would split a fused group are refused on both sides.
      { family: "bandaged", model: "one-free-corner" },
      // Mirror Blocks: off its centre, never jammed, bare faces showing wherever pieces stand out.
      { family: "mirror", model: "3x3x3" },
      // The Pocket Cube: faces turned with the big cubes fused across their cuts.
      { family: "pocket", model: "four-colour" },
      // The Square-2: an axis of order 12, wedges that are not boxes, so no grid at all.
      { family: "square", model: "square-2" },
      // The Ghost Hedgehog: a cylinder round a tilted 3×3×3, solved with two layers off the grid.
      { family: "ghost", model: "hedgehog" },
    ];
    for (const [n, spec] of specs.entries()) {
      const p = compileSync(spec);
      // A cube's 24 rotations; the Ghost Hedgehog's free axis turns by tenths of a quarter, and
      // its poses are those turns after the 24 (9 · 24).
      expect(p.jamming?.poses).toHaveLength(spec.family === "ghost" ? 216 : 24);
      for (const seed of [1, 2, 3]) {
        // Random turns, each made as a hand would (`makeTurn`) and kept as made, unless the
        // runtime says none can be; the engine must refuse those, make the same wider turn where
        // a block carries pieces along, and reach the same poses.
        const state = solvedState(p);
        const kept: Turn[] = [];
        let refused = 0;
        let carried = 0;
        for (const t of randomTurns(p, 120, seed * 31 + n)) {
          const made = makeTurn(p, state, t);
          if (!made) {
            refused++;
            if (refused <= 10) {
              const event = runSync({ kind: "algorithm", puzzle: spec, turns: [...kept, t] });
              expect(event.type).toBe("failed");
            }
            continue;
          }
          if (made !== t && ++carried <= 10) {
            expect(isBlocked(p, state, t)).toBe(true);
            const engine = resultSync({ kind: "algorithm", puzzle: spec, turns: [...kept, t] }) as AlgorithmResult;
            expect(engine.turns.at(-1)!.layers).toEqual(made.layers);
          }
          applyTurn(p, state, made);
          kept.push(made);
        }
        const engine = resultSync({ kind: "algorithm", puzzle: spec, turns: kept }) as AlgorithmResult;
        expect(engine.state).toEqual([]);
        expect(state.poses).toEqual(engine.poses);
        // Every piece is in a layer of each axis or lies across a cut; turned back, all are home.
        for (const t of [...kept].reverse()) applyTurn(p, state, invertTurn(p, t));
        expect(sameState(state, solvedState(p))).toBe(true);
      }
    }
  });

  it("blocks the turns of the owner's bandaged cube that would split a fused group", () => {
    const p = compileSync({ family: "bandaged", model: "one-free-corner" });
    expect(p.jamming?.bandages).toHaveLength(12);
    const state = solvedState(p);
    // At home only U, F and R turn (layer 0 of each axis); D, L, B and every slice are fused fast.
    for (let axis = 0; axis < 3; axis++) {
      expect(isBlocked(p, state, { axis, layers: [0, 0], amount: 1 })).toBe(false);
      expect(isBlocked(p, state, { axis, layers: [2, 2], amount: 1 })).toBe(true);
      expect(isBlocked(p, state, { axis, layers: [1, 1], amount: 2 })).toBe(true);
      // A hand turns the slice with what is fused to it: the slice and one face, as the engine does.
      const made = makeTurn(p, state, { axis, layers: [1, 1], amount: 1 });
      expect(made).not.toBeNull();
      expect(made!.layers[1] - made!.layers[0]).toBe(1);
      expect(isLayerStuck(p, state, axis, [1, 1])).toBe(false);
    }
  });

  it("turns a Pocket Cube face with the big cubes fused across its cut, as a hand does", () => {
    const spec: PuzzleSpec = { family: "pocket", model: "four-colour" };
    const p = compileSync(spec);
    const state = solvedState(p);
    // At home R, U and F each turn the half that holds the small cubes, as the engine names Rw, Uw, Fw.
    for (let axis = 0; axis < 3; axis++) {
      expect(isBlocked(p, state, { axis, layers: [0, 0], amount: 1 })).toBe(true);
      expect(makeTurn(p, state, { axis, layers: [0, 0], amount: 1 })!.layers).toEqual([0, 1]);
      expect(isLayerStuck(p, state, axis, [0, 0])).toBe(false);
    }
    // After L B', R would take in big cubes that reach every layer: refused, by the engine too.
    const lb: Turn[] = [
      { axis: 0, layers: [2, 2], amount: 3 },
      { axis: 2, layers: [2, 2], amount: 1 },
    ];
    const engine = resultSync({ kind: "algorithm", puzzle: spec, moves: "L B'" }) as AlgorithmResult;
    expect(engine.turns.map((t) => t.layers)).toEqual(lb.map((t) => t.layers));
    for (const t of engine.turns) applyTurn(p, state, t);
    expect(makeTurn(p, state, { axis: 0, layers: [0, 0], amount: 1 })).toBeNull();
    expect(isLayerStuck(p, state, 0, [0, 0])).toBe(true);
    expect(makeTurn(p, state, { axis: 2, layers: [0, 0], amount: 1 })!.layers).toEqual([0, 1]);
  });

  it("turns the 3×3×9 II's thin top layer round its white centre, and blocks it after R", () => {
    const p = compileSync({ family: "cubeShaped", model: "3x3x9-ii" });
    const state = solvedState(p);
    const u: Turn = { axis: 1, layers: [0, 0], amount: 1 };
    // The white centre: three strips, each a piece with one sticker on U.
    const strips = p.pieces
      .map((piece, i) => ({ piece, i }))
      .filter(({ piece }) => piece.stickers.length === 1 && p.faces[p.stickers[piece.stickers[0]!]!.face]!.name === "U")
      .map(({ i }) => i);
    expect(strips).toHaveLength(3);
    expect(isBlocked(p, state, u)).toBe(false);
    const moved = piecesInLayers(p, state, 1, [0, 0], 1);
    expect(moved).toHaveLength(8);
    expect(moved.some((i) => strips.includes(i))).toBe(false);
    applyTurn(p, state, { axis: 0, layers: [0, 0], amount: 1 });
    expect(isBlocked(p, state, u)).toBe(true);
    expect(isBlocked(p, state, { axis: 1, layers: [0, 2], amount: 1 })).toBe(false);
  });

  it("shows inside faces only on the sides of pieces that stick out", () => {
    // The owner's 4×4×6: R stands a 4×6 layer up, and the front layer then has a column missing;
    // turned by any amount, it would leave a face of the core bare, facing out.
    const p = compileSync({ family: "cuboid", size: [4, 4, 6] });
    const state = solvedState(p);
    const r: Turn = { axis: 0, layers: [0, 0], amount: 1 };
    expect(isBlocked(p, state, r)).toBe(false);
    applyTurn(p, state, r);
    expect(isBlocked(p, state, { axis: 2, layers: [0, 0], amount: 1 })).toBe(true);
    expect(isBlocked(p, state, { axis: 2, layers: [0, 0], amount: 2 })).toBe(true);
    // A 2×2×10 keeps its shape like a real tower: its long sides turn only by halves.
    const tower = compileSync({ family: "cuboid", size: [2, 2, 10] });
    const solved = solvedState(tower);
    expect(isBlocked(tower, solved, { axis: 0, layers: [0, 0], amount: 1 })).toBe(true);
    expect(isBlocked(tower, solved, { axis: 0, layers: [0, 0], amount: 2 })).toBe(false);
    expect(isBlocked(tower, solved, { axis: 2, layers: [0, 0], amount: 1 })).toBe(false);
  });

  it("never refuses a turn of Mirror Blocks, though its bare faces show", () => {
    const p = compileSync({ family: "mirror", model: "3x3x3" });
    expect(p.jamming?.bareFacesAnywhere).toBe(true);
    const state = solvedState(p);
    for (const t of randomTurns(p, 200, 5)) {
      expect(isBlocked(p, state, t)).toBe(false);
      applyTurn(p, state, t);
    }
  });

  it("carries the cube left in F along with the plane behind it, as the engine does", () => {
    // The owner's 2×2×4 after R U: one cube is left in F. The plane behind F alone would bare its
    // foot; in the hand it rides along, so the turn made is F and that plane together, Fw.
    const spec: PuzzleSpec = { family: "cuboid", size: [2, 2, 4] };
    const p = compileSync(spec);
    const state = solvedState(p);
    applyTurn(p, state, { axis: 0, layers: [0, 0], amount: 1 });
    applyTurn(p, state, { axis: 1, layers: [0, 0], amount: 1 });
    expect(piecesInLayers(p, state, 2, [0, 0], 2)).toHaveLength(1);
    const slice: Turn = { axis: 2, layers: [1, 1], amount: 1 };
    expect(isBlocked(p, state, slice)).toBe(true);
    const made = makeTurn(p, state, slice);
    expect(made).toEqual({ axis: 2, layers: [0, 1], amount: 1 });
    const engine = resultSync({ kind: "algorithm", puzzle: spec, moves: "R U 2F" }) as AlgorithmResult;
    expect(engine.moves).toBe("R U Fw");
    applyTurn(p, state, made!);
    expect(state.poses).toEqual(engine.poses);
    // An outer layer is never widened: F after U stays refused.
    const u = solvedState(p);
    applyTurn(p, u, { axis: 1, layers: [0, 0], amount: 1 });
    expect(makeTurn(p, u, { axis: 2, layers: [0, 0], amount: 1 })).toBeNull();
  });

  it("says which layer a cuboid's piece lies in, and none once it is off the grid", () => {
    const p = compileSync({ family: "cuboid", size: [2, 3, 4] });
    const state = solvedState(p);
    // Piece 0 has stickers on U, so it starts in U's layer, layer 0 of y.
    const home = layerOf(p, state, 0, 1);
    expect(home).toBe(0);
    // R stands its 3×4 layer up 4 high and 3 deep: half a cube off the grid in y and z. Its top
    // and bottom rows (3 pieces each) stick out past U's and D's cuts; the middle two rows lie
    // across them.
    const r: Turn = { axis: 0, layers: [0, 0], amount: 1 };
    applyTurn(p, state, r);
    const moved = piecesInLayers(p, solvedState(p), 0, [0, 0]);
    expect(moved).toHaveLength(12);
    const y = moved.map((piece) => layerOf(p, state, piece, 1));
    expect(y.filter((l) => l === 0)).toHaveLength(3);
    expect(y.filter((l) => l === 2)).toHaveLength(3);
    expect(y.filter((l) => l === undefined)).toHaveLength(6);
    for (const piece of moved) expect(layerOf(p, state, piece, 0)).toBe(0);
    expect(isBlocked(p, state, { axis: 1, layers: [0, 0], amount: 1 })).toBe(true);
    expect(isBlocked(p, state, { axis: 0, layers: [1, 1], amount: 1 })).toBe(false);
    expect(piecesInLayers(p, state, 1, [0, 0])).toEqual([]);
  });

  it("grips the whole third of a 3×3×5 cube whose thin piece stands upright", () => {
    // The owner's scramble: its last quarter turns of the sides leave thin pieces upright, so
    // the thin U is blocked, but a drag on such a piece must still turn the regular top third.
    const spec: PuzzleSpec = { family: "cubeShaped", model: "3x3x5" };
    const p = compileSync(spec);
    const scramble =
      "Uw F2 L2 D2 L2 B2 U' F2 Uw2 F2 Dw2 F2 R2 B2 Uw' L2 Uw2 L2 U F2 D M2 2U M' F2 Uw2 B2 D2 L2 Dw F' L Dw F Uw";
    const engine = resultSync({ kind: "algorithm", puzzle: spec, moves: scramble }) as AlgorithmResult;
    const state = { ...solvedState(p), poses: engine.poses };
    expect(isBlocked(p, state, { axis: 1, layers: [0, 0], amount: 1 })).toBe(true);
    let upright = 0;
    for (let piece = 0; piece < p.pieces.length; piece++) {
      for (let axis = 0; axis < 3; axis++) {
        const layers = layersOf(p, state, piece, axis);
        // Every piece lies in one layer or one third: never across a regular cut.
        expect([[0, 1], [3, 4]].some(([a, b]) => layers[0] >= a! && layers[1] <= b!) || layers[0] === layers[1]).toBe(true);
        if (layers[0] === layers[1]) continue;
        // An upright thin piece: no single layer holds it, and the third it fills turns.
        upright++;
        expect(layerOf(p, state, piece, axis)).toBeUndefined();
        expect(isLayerStuck(p, state, axis, layers)).toBe(false);
      }
    }
    expect(upright).toBeGreaterThan(0);
  });

  it("grips every layer a cuboid's piece off the grid reaches into", () => {
    const p = compileSync({ family: "cuboid", size: [2, 3, 4] });
    const state = solvedState(p);
    applyTurn(p, state, { axis: 0, layers: [0, 0], amount: 1 });
    const across = piecesInLayers(p, solvedState(p), 0, [0, 0]).filter((q) => layerOf(p, state, q, 1) === undefined);
    expect(across).toHaveLength(6);
    for (const piece of across) {
      const [first, last] = layersOf(p, state, piece, 1);
      expect(last - first).toBe(1);
    }
    expect(layersOf(p, state, across[0]!, 0)).toEqual([0, 0]);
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
