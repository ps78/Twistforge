// Puzzle states on the TypeScript side: the same representation as the engine's (per orbit, which
// piece is where and how it is turned), changed only by the layer moves the compiled puzzle lists.
//
// This exists so the renderer knows at once which pieces a layer holds, without a round trip to
// the engine worker. It never decides anything the engine decides: names, legality and "solved"
// stay there. The tests replay random turns through the real WASM engine and require the same
// state.

import type { CompiledPuzzle, LayerMove, Turn } from "@twistforge/engine";

/** One orbit: `pieces[i]` is the piece (by its index in the orbit) at position `i`. */
export interface OrbitState {
  pieces: number[];
  orientations: number[];
}

/** A puzzle state, one entry per orbit of the compiled puzzle. */
export interface PuzzleState {
  orbits: OrbitState[];
}

/** The solved state: every piece at home, orientation zero. */
export function solvedState(puzzle: CompiledPuzzle): PuzzleState {
  return {
    orbits: puzzle.orbits.map((o) => ({
      pieces: o.pieces.map((_, i) => i),
      orientations: o.pieces.map(() => 0),
    })),
  };
}

/** A copy that shares nothing with `state`. */
export function cloneState(state: PuzzleState): PuzzleState {
  return { orbits: state.orbits.map((o) => ({ pieces: [...o.pieces], orientations: [...o.orientations] })) };
}

/** Whether two states are the same, piece for piece (not "look the same": that is the engine's call). */
export function sameState(a: PuzzleState, b: PuzzleState): boolean {
  return (
    a.orbits.length === b.orbits.length &&
    a.orbits.every((o, i) => {
      const p = b.orbits[i]!;
      return o.pieces.every((x, j) => x === p.pieces[j]) && o.orientations.every((x, j) => x === p.orientations[j]);
    })
  );
}

const layerTables = new WeakMap<CompiledPuzzle, LayerMove[][]>();

/** The layer moves by axis and layer. The compiled list is axis by axis, layers from the tip. */
function layerTable(puzzle: CompiledPuzzle): LayerMove[][] {
  let table = layerTables.get(puzzle);
  if (!table) {
    table = puzzle.axes.map(() => []);
    for (const m of puzzle.moves) table[m.axis]![m.layer] = m;
    layerTables.set(puzzle, table);
  }
  return table;
}

/** The number of layers on an axis. */
export function layerCount(puzzle: CompiledPuzzle, axis: number): number {
  return puzzle.axes[axis]!.cuts.length + 1;
}

/** Applies one step of one layer, in place. */
export function applyLayer(puzzle: CompiledPuzzle, state: PuzzleState, axis: number, layer: number): void {
  const move = layerTable(puzzle)[axis]?.[layer];
  if (!move) throw new Error(`no layer ${layer} on axis ${axis}`);
  for (const { orbit, targets, twists } of move.orbits) {
    const k = puzzle.orbits[orbit]!.orientations;
    const current = state.orbits[orbit]!;
    const pieces = [...current.pieces];
    const orientations = [...current.orientations];
    for (let i = 0; i < targets.length; i++) {
      const to = targets[i]!;
      pieces[to] = current.pieces[i]!;
      orientations[to] = (current.orientations[i]! + twists[i]!) % k;
    }
    state.orbits[orbit] = { pieces, orientations };
  }
}

/** Applies a turn, in place. */
export function applyTurn(puzzle: CompiledPuzzle, state: PuzzleState, turn: Turn): void {
  const order = puzzle.axes[turn.axis]!.order;
  const steps = ((turn.amount % order) + order) % order;
  for (let layer = turn.layers[0]; layer <= turn.layers[1]; layer++) {
    for (let s = 0; s < steps; s++) applyLayer(puzzle, state, turn.axis, layer);
  }
}

/** The turn that undoes `turn`. */
export function invertTurn(puzzle: CompiledPuzzle, turn: Turn): Turn {
  const order = puzzle.axes[turn.axis]!.order;
  return { axis: turn.axis, layers: [turn.layers[0], turn.layers[1]], amount: (order - (turn.amount % order)) % order };
}

/** Whether a turn exists on the puzzle and does something. */
export function isTurn(puzzle: CompiledPuzzle, turn: Turn): boolean {
  const axis = puzzle.axes[turn.axis];
  if (!axis) return false;
  const [low, high] = turn.layers;
  return (
    Number.isInteger(low) &&
    Number.isInteger(high) &&
    low >= 0 &&
    low <= high &&
    high < layerCount(puzzle, turn.axis) &&
    Number.isInteger(turn.amount) &&
    turn.amount % axis.order !== 0
  );
}

/**
 * The pieces (by piece id: the piece that started there) that `layers` of `axis` hold now. A
 * position's layers never change, so this reads them from the piece whose home it is.
 */
export function piecesInLayers(puzzle: CompiledPuzzle, state: PuzzleState, axis: number, layers: [number, number]): number[] {
  const held: number[] = [];
  puzzle.orbits.forEach((orbit, o) => {
    const current = state.orbits[o]!;
    orbit.pieces.forEach((position, i) => {
      const layer = puzzle.pieces[position]!.layers[axis]!;
      if (layer >= layers[0] && layer <= layers[1]) held.push(orbit.pieces[current.pieces[i]!]!);
    });
  });
  return held;
}

/** Where each piece is now: `positionOf[piece]` is the position (a piece id) it occupies. */
export function positions(puzzle: CompiledPuzzle, state: PuzzleState): number[] {
  const at = new Array<number>(puzzle.pieces.length);
  puzzle.orbits.forEach((orbit, o) => {
    const current = state.orbits[o]!;
    orbit.pieces.forEach((position, i) => {
      at[orbit.pieces[current.pieces[i]!]!] = position;
    });
  });
  return at;
}
