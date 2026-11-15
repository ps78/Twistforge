// Puzzle states on the TypeScript side: the same representation as the engine's (per orbit, which
// piece is where and how it is turned), changed only by the layer moves the compiled puzzle lists.
//
// This exists so the renderer knows at once which pieces a layer holds, without a round trip to
// the engine worker. It never decides anything the engine decides: names and "solved" stay there.
// The tests replay random turns through the real WASM engine and require the same state.
//
// A jamming puzzle (the cuboids, the bandaged cubes) has no orbits: its state is every piece's
// pose, a turn moves whatever pieces lie in its layers at the time, and it is blocked while a
// piece lies across one of its cuts or when it would split a group of pieces fused together (a
// hand then turns the group with it, if it can). That is the engine's rule (engine/core/src/jam.rs), mirrored here so that a
// drag or a key can be refused at once; the engine checks every move again. A drag that would
// strand pieces beyond its block carries them along instead (`makeTurn`), as the engine does.

import type { CompiledPuzzle, LayerMove, Turn } from "@twistforge/engine";

/** One orbit: `pieces[i]` is the piece (by its index in the orbit) at position `i`. */
export interface OrbitState {
  pieces: number[];
  orientations: number[];
}

/**
 * A puzzle state, one entry per orbit of the compiled puzzle; for a jamming puzzle, no
 * orbits and every piece's pose (an index into `jamming.poses`) instead.
 */
export interface PuzzleState {
  orbits: OrbitState[];
  poses?: number[];
}

/** What `jamming.compose` holds where a product of two poses is no pose: such a turn is blocked. */
export const NO_POSE = 255;

/**
 * The solved state: every piece at home, orientation zero; on a jamming puzzle, every piece in its
 * solved pose (the identity, but on a ghost puzzle solved with layers off the grid).
 */
export function solvedState(puzzle: CompiledPuzzle): PuzzleState {
  if (puzzle.jamming) return { orbits: [], poses: puzzle.jamming.solved ? [...puzzle.jamming.solved] : puzzle.pieces.map(() => 0) };
  return {
    orbits: puzzle.orbits.map((o) => ({
      pieces: o.pieces.map((_, i) => i),
      orientations: o.pieces.map(() => 0),
    })),
  };
}

/** A copy that shares nothing with `state`. */
export function cloneState(state: PuzzleState): PuzzleState {
  const copy: PuzzleState = {
    orbits: state.orbits.map((o) => ({ pieces: [...o.pieces], orientations: [...o.orientations] })),
  };
  if (state.poses) copy.poses = [...state.poses];
  return copy;
}

/** Whether two states are the same, piece for piece (not "look the same": that is the engine's call). */
export function sameState(a: PuzzleState, b: PuzzleState): boolean {
  const [p, q] = [a.poses ?? [], b.poses ?? []];
  return (
    p.length === q.length &&
    p.every((x, i) => x === q[i]) &&
    a.orbits.length === b.orbits.length &&
    a.orbits.every((o, i) => {
      const p = b.orbits[i]!;
      return o.pieces.every((x, j) => x === p.pieces[j]) && o.orientations.every((x, j) => x === p.orientations[j]);
    })
  );
}

/**
 * How close to a cut a piece may come and still count as on one side of it. The wire rounds every
 * coordinate to six decimals; the smallest step between places on a cuboid is a tenth of a unit.
 */
const CUT_TOLERANCE = 1e-4;

const reaches = new WeakMap<CompiledPuzzle, Float64Array>();

/**
 * How far each piece of a jamming puzzle reaches along each axis in each pose, as
 * `[low, high]` pairs by piece, pose and axis: its cell's vertices turned by the pose and measured
 * along the axis. Worked out once per puzzle.
 */
function reachTable(puzzle: CompiledPuzzle): Float64Array {
  let table = reaches.get(puzzle);
  if (table) return table;
  const { poses } = puzzle.jamming!;
  table = new Float64Array(puzzle.pieces.length * poses.length * puzzle.axes.length * 2);
  let at = 0;
  for (const piece of puzzle.pieces) {
    const vertices = piece.cell.flatMap((f) => f.vertices);
    for (const m of poses) {
      for (const { direction: d } of puzzle.axes) {
        // (M v) · d = v · (Mᵀ d), with M given row by row.
        const w0 = m[0]! * d[0] + m[3]! * d[1] + m[6]! * d[2];
        const w1 = m[1]! * d[0] + m[4]! * d[1] + m[7]! * d[2];
        const w2 = m[2]! * d[0] + m[5]! * d[1] + m[8]! * d[2];
        let low = Infinity;
        let high = -Infinity;
        for (const v of vertices) {
          const along = v[0] * w0 + v[1] * w1 + v[2] * w2;
          low = Math.min(low, along);
          high = Math.max(high, along);
        }
        table[at++] = low;
        table[at++] = high;
      }
    }
  }
  reaches.set(puzzle, table);
  return table;
}

/** `[low, high]` of a jamming puzzle's piece along an axis, in `pose`. */
function reachIn(puzzle: CompiledPuzzle, piece: number, pose: number, axis: number): [number, number] {
  const table = reachTable(puzzle);
  const poses = puzzle.jamming!.poses.length;
  const i = ((piece * poses + pose) * puzzle.axes.length + axis) * 2;
  return [table[i]!, table[i + 1]!];
}

/** `[low, high]` of a jamming puzzle's piece along an axis, in the pose it has now. */
function reach(puzzle: CompiledPuzzle, state: PuzzleState, piece: number, axis: number): [number, number] {
  return reachIn(puzzle, piece, state.poses![piece]!, axis);
}

/** The pose `amount` steps of `axis` give. */
function turnPose(puzzle: CompiledPuzzle, axis: number, amount: number): number {
  const jam = puzzle.jamming!;
  let rotation = 0;
  for (let s = 0; s < amount; s++) rotation = jam.compose[jam.steps[axis]!]![rotation]!;
  return rotation;
}

/** Two axes across `axis` and square to each other, if the puzzle has them (a cuboid's). */
function acrossAxes(puzzle: CompiledPuzzle, axis: number): [number, number] | undefined {
  // Whether two axes are at right angles.
  const square = (a: number, b: number) => {
    const [u, v] = [puzzle.axes[a]!.direction, puzzle.axes[b]!.direction];
    return Math.abs(u[0] * v[0] + u[1] * v[1] + u[2] * v[2]) < CUT_TOLERANCE;
  };
  const others = puzzle.axes.map((_, i) => i).filter((i) => i !== axis && square(i, axis));
  for (const p of others) for (const q of others) if (p < q && square(p, q)) return [p, q];
  return undefined;
}

/** A piece's outline seen along an axis: its reach along the two axes across it. */
type Outline = [[number, number], [number, number]];

/**
 * Whether the pieces `crossing` a turn's cuts make a column round its axis that the turn can leave
 * standing: seen along the axis, the turn carries their outline onto itself, and no piece of
 * `moved` overlaps it (the engine's rule, `a_column` in engine/core/src/jam.rs).
 */
function aColumn(puzzle: CompiledPuzzle, state: PuzzleState, axis: number, amount: number, crossing: number[], moved: number[]): boolean {
  const pair = acrossAxes(puzzle, axis);
  if (!pair) return false;
  const [p, q] = pair;
  const rotation = turnPose(puzzle, axis, amount);
  const compose = puzzle.jamming!.compose;
  // A piece's outline in a pose, seen along the axis.
  const outline = (piece: number, pose: number): Outline => [reachIn(puzzle, piece, pose, p), reachIn(puzzle, piece, pose, q)];
  if (crossing.some((i) => compose[rotation]![state.poses![i]!] === NO_POSE)) return false;
  const now = crossing.map((i) => outline(i, state.poses![i]!));
  const turned = crossing.map((i) => outline(i, compose[rotation]![state.poses![i]!]!));
  // Every edge of the outlines along one of the two axes across, sorted, near ones merged.
  const lines = (pick: 0 | 1) => {
    const all = [...now, ...turned].flatMap((o) => o[pick]).sort((a, b) => a - b);
    return all.filter((x, i) => i === 0 || x - all[i - 1]! >= CUT_TOLERANCE);
  };
  // Whether any outline of `set` covers the point (u, v).
  const covers = (set: Outline[], u: number, v: number) => set.some((o) => o[0][0] < u && u < o[0][1] && o[1][0] < v && v < o[1][1]);
  const [us, vs] = [lines(0), lines(1)];
  for (let i = 1; i < us.length; i++) {
    for (let j = 1; j < vs.length; j++) {
      const [u, v] = [(us[i - 1]! + us[i]!) / 2, (vs[j - 1]! + vs[j]!) / 2];
      if (covers(now, u, v) !== covers(turned, u, v)) return false;
    }
  }
  // Whether two spans meet at most at an end.
  const apart = (x: [number, number], y: [number, number]) => x[1] <= y[0] + CUT_TOLERANCE || y[1] <= x[0] + CUT_TOLERANCE;
  return moved.every((i) => {
    const mine = outline(i, state.poses![i]!);
    return now.every((column) => apart(mine[0], column[0]) || apart(mine[1], column[1]));
  });
}

/** The two cuts that bound a block of layers: above and below, open at an outer layer. */
function blockBounds(puzzle: CompiledPuzzle, axis: number, layers: [number, number]): [number, number] {
  const { cuts } = puzzle.axes[axis]!;
  return [layers[0] > 0 ? cuts[layers[0] - 1]! : Infinity, layers[1] < cuts.length ? cuts[layers[1]]! : -Infinity];
}

/**
 * The pieces a turn of `amount` steps of `layers` on `axis` moves on a jamming puzzle, or `null`
 * when a piece lies across one of the block's cuts and blocks it, or (unless `fused` is false)
 * the turn would split a group of pieces fused together. Pieces across the cuts that make a
 * column round the axis do not block; they stay, and the rest turns round them.
 */
function jammingPieces(puzzle: CompiledPuzzle, state: PuzzleState, axis: number, layers: [number, number], amount: number, fused = true): number[] | null {
  const [top, bottom] = blockBounds(puzzle, axis, layers);
  // Whether a piece reaching from `low` to `high` lies across a cut.
  const across = (low: number, high: number, cut: number) => low < cut - CUT_TOLERANCE && high > cut + CUT_TOLERANCE;
  const moved: number[] = [];
  const crossing: number[] = [];
  for (let piece = 0; piece < puzzle.pieces.length; piece++) {
    const [low, high] = reach(puzzle, state, piece, axis);
    if (across(low, high, top) || across(low, high, bottom)) crossing.push(piece);
    else if (high <= top + CUT_TOLERANCE && low >= bottom - CUT_TOLERANCE) moved.push(piece);
  }
  if (crossing.length > 0 && !aColumn(puzzle, state, axis, amount, crossing, moved)) return null;
  if (fused && splitsGroup(puzzle, moved)) return null;
  // A piece a fine axis has turned off the grid cannot take a quarter turn of another axis: it
  // lies across that turn's cuts (the engine's `NO_POSE`).
  const rotation = turnPose(puzzle, axis, amount);
  const compose = puzzle.jamming!.compose;
  return moved.some((piece) => compose[rotation]![state.poses![piece]!] === NO_POSE) ? null : moved;
}

/**
 * Whether `moved` takes only part of a group of pieces fused together (a bandaged puzzle): a
 * fused group moves as one, so such a turn is blocked (`split_group` in engine/core/src/jam.rs).
 */
function splitsGroup(puzzle: CompiledPuzzle, moved: number[]): boolean {
  const groups = puzzle.jamming!.bandages;
  if (!groups || groups.length === 0) return false;
  const inside = new Set(moved);
  return groups.some((group) => {
    const count = group.filter((piece) => inside.has(piece)).length;
    return count !== 0 && count !== group.length;
  });
}

/** The steps of a turn, `0 .. order - 1`. */
function stepsOf(puzzle: CompiledPuzzle, turn: Turn): number {
  const order = puzzle.axes[turn.axis]!.order;
  return ((turn.amount % order) + order) % order;
}

/**
 * A grid fine enough that every piece covers whole cells of it in every pose, along three axes
 * square to each other: what tells whether pieces still hold together (`Grid` in
 * engine/core/src/jam.rs). `null` for a puzzle without three square axes, which is not checked.
 */
interface Grid {
  axes: [number, number, number];
  low: [number, number, number];
  step: number;
  size: [number, number, number];
}

/** Each puzzle's grid, found once; dropped with the puzzle. */
const grids = new WeakMap<CompiledPuzzle, Grid | null>();

/**
 * The puzzle's grid: along three axes square to each other, the finest step that every piece's
 * reach in every pose lies on. `null` when there are no such axes or no such step.
 */
function gridOf(puzzle: CompiledPuzzle): Grid | null {
  const known = grids.get(puzzle);
  if (known !== undefined) return known;
  let grid: Grid | null = null;
  const n = puzzle.axes.length;
  // Whether two axes are at right angles.
  const square = (a: number, b: number) => {
    const [u, v] = [puzzle.axes[a]!.direction, puzzle.axes[b]!.direction];
    return Math.abs(u[0] * v[0] + u[1] * v[1] + u[2] * v[2]) < CUT_TOLERANCE;
  };
  let trio: [number, number, number] | undefined;
  for (let a = 0; a < n && !trio; a++)
    for (let b = a + 1; b < n && !trio; b++)
      for (let c = b + 1; c < n && !trio; c++) if (square(a, b) && square(a, c) && square(b, c)) trio = [a, b, c];
  if (trio) {
    const table = reachTable(puzzle);
    const poses = puzzle.jamming!.poses.length;
    const low: [number, number, number] = [Infinity, Infinity, Infinity];
    const high: [number, number, number] = [-Infinity, -Infinity, -Infinity];
    const values: number[] = [];
    for (let piece = 0; piece < puzzle.pieces.length; piece++)
      for (let pose = 0; pose < poses; pose++)
        trio.forEach((axis, k) => {
          const i = ((piece * poses + pose) * n + axis) * 2;
          const [l, h] = [table[i]!, table[i + 1]!];
          values.push(l, h);
          low[k] = Math.min(low[k]!, l);
          high[k] = Math.max(high[k]!, h);
        });
    values.sort((a, b) => a - b);
    const distinct = values.filter((v, i) => i === 0 || v - values[i - 1]! >= CUT_TOLERANCE);
    let step = Infinity;
    for (let i = 1; i < distinct.length; i++) step = Math.min(step, distinct[i]! - distinct[i - 1]!);
    // Whether a distance is a whole number of steps.
    const whole = (x: number) => Math.abs(x / step - Math.round(x / step)) < 1e-3;
    if (Number.isFinite(step) && distinct.every((v) => whole(v - distinct[0]!))) {
      grid = { axes: trio, low, step, size: [0, 1, 2].map((k) => Math.round((high[k]! - low[k]!) / step)) as [number, number, number] };
    }
  }
  grids.set(puzzle, grid);
  return grid;
}

/** Every cell of the grid: the piece in it, or -1. */
function fill(puzzle: CompiledPuzzle, grid: Grid, poses: readonly number[]): Int32Array {
  const [, sy, sz] = grid.size;
  const cells = new Int32Array(grid.size[0] * sy * sz).fill(-1);
  poses.forEach((pose, piece) => {
    const [[x0, x1], [y0, y1], [z0, z1]] = cellsOf(puzzle, grid, piece, pose);
    for (let x = x0; x < x1; x++) for (let y = y0; y < y1; y++) for (let z = z0; z < z1; z++) cells[(x * sy + y) * sz + z] = piece;
  });
  return cells;
}

const shownTables = new WeakMap<CompiledPuzzle, Uint8Array>();

/**
 * Per piece and pose (`piece * poses + pose`), the grid directions its stickers face: bit `2k`
 * along grid axis `k`, bit `2k + 1` against it (`shown` in engine/core/src/jam.rs).
 */
function shownTable(puzzle: CompiledPuzzle, grid: Grid): Uint8Array {
  let table = shownTables.get(puzzle);
  if (table) return table;
  const poses = puzzle.jamming!.poses;
  table = new Uint8Array(puzzle.pieces.length * poses.length);
  puzzle.pieces.forEach((piece, i) => {
    poses.forEach((m, pose) => {
      let bits = 0;
      for (const sticker of piece.stickers) {
        const n = puzzle.faces[puzzle.stickers[sticker]!.face]!.normal;
        const v = [0, 1, 2].map((r) => m[3 * r]! * n[0] + m[3 * r + 1]! * n[1] + m[3 * r + 2]! * n[2]);
        grid.axes.forEach((axis, k) => {
          const d = puzzle.axes[axis]!.direction;
          const along = v[0]! * d[0] + v[1]! * d[1] + v[2]! * d[2];
          if (along > 0.5) bits |= 1 << (2 * k);
          else if (along < -0.5) bits |= 1 << (2 * k + 1);
        });
      }
      table[i * poses.length + pose] = bits;
    });
  });
  shownTables.set(puzzle, table);
  return table;
}

/**
 * Whether some piece, in `poses`, shows a face without a sticker where real puzzles never do
 * (`shows_inside` in the engine): a bare face may show only on a piece that reaches the edge of
 * the grid (the smallest cube round the puzzle), facing across the axes along which it reaches
 * it, as the side of a piece sticking out from a face. Never on a puzzle whose bare faces may show
 * anywhere (`bareFacesAnywhere`, Mirror Blocks).
 */
function showsInside(puzzle: CompiledPuzzle, poses: readonly number[]): boolean {
  if (puzzle.jamming!.bareFacesAnywhere) return false;
  const grid = gridOf(puzzle);
  if (!grid) return false;
  const [, sy, sz] = grid.size;
  const cells = fill(puzzle, grid, poses);
  const table = shownTable(puzzle, grid);
  const count = puzzle.jamming!.poses.length;
  for (let piece = 0; piece < poses.length; piece++) {
    const shown = table[piece * count + poses[piece]!]!;
    const ranges = cellsOf(puzzle, grid, piece, poses[piece]!);
    const edges = [0, 1, 2].filter((k) => ranges[k]![0] === 0 || ranges[k]![1] === grid.size[k]);
    for (let k = 0; k < 3; k++) {
      for (const side of [0, 1]) {
        if (shown & (1 << (2 * k + side))) continue;
        const next = side === 0 ? ranges[k]![1] : ranges[k]![0] - 1;
        let bare = next < 0 || next >= grid.size[k]!;
        if (!bare) {
          const layer = ranges.map((r, j): [number, number] => (j === k ? [next, next + 1] : r));
          const [[x0, x1], [y0, y1], [z0, z1]] = [layer[0]!, layer[1]!, layer[2]!];
          for (let x = x0; x < x1 && !bare; x++)
            for (let y = y0; y < y1 && !bare; y++)
              for (let z = z0; z < z1 && !bare; z++) if (cells[(x * sy + y) * sz + z]! < 0) bare = true;
        }
        if (bare && (edges.length === 0 || edges.includes(k))) return true;
      }
    }
  }
  return false;
}

/** The cells a piece covers in `pose`, along each grid axis: `[from, to)`. */
function cellsOf(puzzle: CompiledPuzzle, grid: Grid, piece: number, pose: number): [[number, number], [number, number], [number, number]] {
  // The cells the piece covers along grid axis `k`.
  const along = (k: 0 | 1 | 2): [number, number] => {
    const [l, h] = reachIn(puzzle, piece, pose, grid.axes[k]);
    return [Math.round((l - grid.low[k]) / grid.step), Math.round((h - grid.low[k]) / grid.step)];
  };
  return [along(0), along(1), along(2)];
}

/**
 * Whether every piece, in `poses`, is joined to every other through pieces touching face to face:
 * whether the puzzle is still one thing (`holds_together` in the engine).
 */
function holdsTogether(puzzle: CompiledPuzzle, poses: readonly number[]): boolean {
  const grid = gridOf(puzzle);
  if (!grid) return true;
  const [sx, sy, sz] = grid.size;
  const cells = fill(puzzle, grid, poses);
  // A cell's index in the filled grid.
  const at = (x: number, y: number, z: number) => (x * sy + y) * sz + z;
  const parent = poses.map((_, i) => i);
  // Union–find lookup with path halving: the representative of piece `i`'s group.
  const root = (i: number): number => {
    while (parent[i] !== i) i = parent[i] = parent[parent[i]!]!;
    return i;
  };
  let groups = poses.length;
  // Joins the groups of the pieces in two neighbouring cells (-1 is an empty cell).
  const join = (a: number, b: number) => {
    if (a < 0 || b < 0 || a === b) return;
    const [p, q] = [root(a), root(b)];
    if (p !== q) {
      parent[p] = q;
      groups--;
    }
  };
  for (let x = 0; x < sx; x++)
    for (let y = 0; y < sy; y++)
      for (let z = 0; z < sz; z++) {
        const here = cells[at(x, y, z)]!;
        if (here < 0) continue;
        if (x + 1 < sx) join(here, cells[at(x + 1, y, z)]!);
        if (y + 1 < sy) join(here, cells[at(x, y + 1, z)]!);
        if (z + 1 < sz) join(here, cells[at(x, y, z + 1)]!);
      }
  return groups <= 1;
}

/** Whether the pieces `moved` fill, in `after`, exactly the cells they filled in `before`. */
function fillsTheSame(puzzle: CompiledPuzzle, moved: number[], before: readonly number[], after: readonly number[]): boolean {
  const grid = gridOf(puzzle);
  if (!grid) return true;
  // The cells a piece covers in a pose, as one comparable string.
  const key = (piece: number, pose: number) => cellsOf(puzzle, grid, piece, pose).flat().join(",");
  const was = new Set(moved.map((i) => key(i, before[i]!)));
  return moved.every((i) => was.has(key(i, after[i]!)));
}

/**
 * Every piece's pose after a turn of a jamming puzzle, or `null` when it is blocked: by a piece
 * across one of its cuts, because it would leave pieces hanging free, or because it would turn an
 * inside face outward. Every state a turn reaches holds together, so only a turn whose pieces fill
 * other cells than before is checked for that; the faces it shows always are.
 */
function turnedPoses(puzzle: CompiledPuzzle, state: PuzzleState, turn: Turn): number[] | null {
  const jam = puzzle.jamming!;
  const steps = stepsOf(puzzle, turn);
  const moved = jammingPieces(puzzle, state, turn.axis, turn.layers, steps);
  if (!moved) return null;
  const rotation = turnPose(puzzle, turn.axis, steps);
  const poses = [...state.poses!];
  for (const piece of moved) poses[piece] = jam.compose[rotation]![poses[piece]!]!;
  if (!fillsTheSame(puzzle, moved, state.poses!, poses) && !holdsTogether(puzzle, poses)) return null;
  if (showsInside(puzzle, poses)) return null;
  return poses;
}

/**
 * Whether a turn cannot be made now: only ever on a jamming puzzle, with a piece across one of its
 * cuts, or when the turn would split pieces fused together, leave pieces hanging free or turn an
 * inside face outward.
 */
export function isBlocked(puzzle: CompiledPuzzle, state: PuzzleState, turn: Turn): boolean {
  return puzzle.jamming !== undefined && turnedPoses(puzzle, state, turn) === null;
}

/**
 * The turn a hand makes for `turn` now, or `null` when none can be made (`PoseState::make` in
 * engine/core/src/jam.rs). Usually `turn` itself. On a jamming puzzle, a turn refused because it
 * would leave pieces hanging free or turn an inside face outward strands pieces beyond its block
 * that are held only through it, and in the hand they ride along: the block is widened to the end
 * of its axis on one side or the other, short of the whole axis, and if exactly one of the two
 * can be made, that is the turn. A turn that would split a fused group is widened the other way:
 * a hand turns what is fused to the layer with it (`wholeGroups`). A piece across a cut still
 * blocks outright.
 */
export function makeTurn(puzzle: CompiledPuzzle, state: PuzzleState, turn: Turn): Turn | null {
  if (!puzzle.jamming || turnedPoses(puzzle, state, turn)) return turn;
  const steps = stepsOf(puzzle, turn);
  if (!jammingPieces(puzzle, state, turn.axis, turn.layers, steps, false)) return null;
  if (!jammingPieces(puzzle, state, turn.axis, turn.layers, steps)) {
    const wider = wholeGroups(puzzle, state, turn);
    return wider && turnedPoses(puzzle, state, wider) ? wider : null;
  }
  const last = layerCount(puzzle, turn.axis) - 1;
  const [low, high] = turn.layers;
  if (low === 0 || high === last) return null;
  const made = ([[0, high], [low, last]] as [number, number][])
    .map((layers): Turn => ({ axis: turn.axis, layers, amount: turn.amount }))
    .filter((wider) => turnedPoses(puzzle, state, wider) !== null);
  return made.length === 1 ? made[0]! : null;
}

/**
 * The smallest block round `turn`'s that takes every fused group it touches whole, short of the
 * whole axis, or `null` (`PoseState::whole_groups` in engine/core/src/jam.rs): the turn a hand
 * makes when it turns a layer a fused group reaches out of. On Meffert's Pocket Cube, `R` at home
 * turns the half that holds every small cube. Grown until nothing more joins.
 */
function wholeGroups(puzzle: CompiledPuzzle, state: PuzzleState, turn: Turn): Turn | null {
  const groups = puzzle.jamming!.bandages ?? [];
  const last = layerCount(puzzle, turn.axis) - 1;
  const spans = puzzle.pieces.map((_, piece) => layersOf(puzzle, state, piece, turn.axis));
  let [low, high] = turn.layers;
  for (;;) {
    let [l, h] = [low, high];
    for (const group of groups) {
      if (!group.some((p) => spans[p]![0] <= high && spans[p]![1] >= low)) continue;
      for (const p of group) [l, h] = [Math.min(l, spans[p]![0]), Math.max(h, spans[p]![1])];
    }
    if (l === low && h === high) break;
    [low, high] = [l, h];
  }
  if ((low === turn.layers[0] && high === turn.layers[1]) || (low === 0 && high === last)) return null;
  const wider: Turn = { axis: turn.axis, layers: [low, high], amount: turn.amount };
  return jammingPieces(puzzle, state, wider.axis, wider.layers, stepsOf(puzzle, wider)) ? wider : null;
}

/**
 * Whether a piece lies across a cut of a block of layers, so that no turn of it is possible
 * whatever the amount (a jamming puzzle), or a fused group reaches out of it and no wider block
 * takes the group whole. A drag asks this before it knows how far it will turn.
 */
export function isLayerStuck(puzzle: CompiledPuzzle, state: PuzzleState, axis: number, layers: [number, number]): boolean {
  if (puzzle.jamming === undefined) return false;
  // A half turn needs the least of a column round the axis: any outline a quarter turn keeps, it keeps.
  const order = puzzle.axes[axis]!.order;
  const steps = order % 2 === 0 ? order / 2 : 1;
  if (jammingPieces(puzzle, state, axis, layers, steps)) return false;
  // A layer a fused group reaches out of turns with the group, if that wider block can.
  if (!jammingPieces(puzzle, state, axis, layers, steps, false)) return true;
  const wider = wholeGroups(puzzle, state, { axis, layers, amount: steps });
  return !wider;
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

/** Applies a turn, in place. Throws if it is blocked (`isBlocked` says so beforehand). */
export function applyTurn(puzzle: CompiledPuzzle, state: PuzzleState, turn: Turn): void {
  const order = puzzle.axes[turn.axis]!.order;
  const steps = ((turn.amount % order) + order) % order;
  if (puzzle.jamming) {
    const poses = turnedPoses(puzzle, state, turn);
    if (!poses) throw new Error("the turn is blocked: a piece lies across its cut, it would split pieces that are fused together, leave pieces hanging free, or turn an inside face outward");
    state.poses = poses;
    return;
  }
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
 * position's layers never change, so this reads them from the piece whose home it is. On a
 * jamming puzzle it is where the pieces are now that counts (for a turn of `amount` steps, which
 * decides whether pieces across its cuts may stay), and a blocked turn holds none.
 */
export function piecesInLayers(puzzle: CompiledPuzzle, state: PuzzleState, axis: number, layers: [number, number], amount = 1): number[] {
  if (puzzle.jamming) return jammingPieces(puzzle, state, axis, layers, amount) ?? [];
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

/**
 * The layer of `axis` that `piece` lies in now, or `undefined` when it lies across a cut (only
 * ever on a jamming puzzle).
 */
export function layerOf(puzzle: CompiledPuzzle, state: PuzzleState, piece: number, axis: number): number | undefined {
  if (!puzzle.jamming) return puzzle.pieces[positions(puzzle, state)[piece]!]!.layers[axis];
  const [low, high] = reach(puzzle, state, piece, axis);
  for (let layer = 0; layer < layerCount(puzzle, axis); layer++) {
    const [top, bottom] = blockBounds(puzzle, axis, [layer, layer]);
    if (high <= top + CUT_TOLERANCE && low >= bottom - CUT_TOLERANCE) return layer;
  }
  return undefined;
}

/**
 * The fewest whole layers of `axis` that hold `piece` now, as `[first, last]` from the tip: the
 * block a hand gripping that piece turns. One layer, unless the piece lies across cuts of a jamming
 * puzzle (a 3×3×5 cube's thin piece stood upright spans both thin layers of its third), where the
 * block reaches every layer the piece reaches into. Whether that block can turn is the turn's own
 * question (`isLayerStuck`, `makeTurn`).
 */
export function layersOf(puzzle: CompiledPuzzle, state: PuzzleState, piece: number, axis: number): [number, number] {
  const one = layerOf(puzzle, state, piece, axis);
  if (one !== undefined) return [one, one];
  const [low, high] = reach(puzzle, state, piece, axis);
  let first = -1;
  let last = -1;
  for (let layer = 0; layer < layerCount(puzzle, axis); layer++) {
    const [top, bottom] = blockBounds(puzzle, axis, [layer, layer]);
    if (Math.min(high, top) - Math.max(low, bottom) <= CUT_TOLERANCE) continue;
    if (first < 0) first = layer;
    last = layer;
  }
  return [first, last];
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
