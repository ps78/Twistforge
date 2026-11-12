// Drag to turn, as pure functions (design.md, "Interaction"): no per-puzzle code.
//
// For every axis, the touched point lies in one layer, and turning that layer would move the
// point in some direction on screen. The axis whose direction best matches the drag wins. Axes
// nearly parallel to the touched surface's normal are skipped: turning them spins the surface
// under the finger, which is never what a drag across it means.

import type { CompiledPuzzle, Turn } from "@twistforge/engine";
import { cross, dot, length, scale, add, type Vec3 } from "./vec";

/** Screen coordinates in pixels, y down. */
export type Screen = [number, number];

/** One way the touched layer could turn. */
export interface DragCandidate {
  axis: number;
  /**
   * The layers the touched piece is in now, `[first, last]` from the tip: one layer, or on a
   * jamming puzzle the block a piece across cuts fills (a hand turns what it grips).
   */
  layers: [number, number];
  /** How the touched point moves on screen per radian of turn, clockwise seen from the tip. */
  screen: Screen;
}

/** How parallel an axis may be to the touched surface's normal and still be a candidate. */
export const MAX_NORMAL_ALIGNMENT = 0.8;

/** Candidates whose point moves slower than this on screen (pixels per radian) are skipped. */
export const MIN_SCREEN_SPEED = 4;

/**
 * Every candidate turn for a touch at `point` on a surface facing `normal`. `layersOf(axis)` is
 * the block of layers the touched piece is in now; `project` maps a point of the puzzle to the
 * screen.
 */
export function dragCandidates(
  puzzle: CompiledPuzzle,
  point: Vec3,
  normal: Vec3,
  layersOf: (axis: number) => [number, number],
  project: (p: Vec3) => Screen,
): DragCandidate[] {
  const here = project(point);
  const step = 1e-3;
  const candidates: DragCandidate[] = [];
  puzzle.axes.forEach((axis, a) => {
    if (Math.abs(dot(axis.direction, normal)) > MAX_NORMAL_ALIGNMENT) return;
    // Clockwise seen from the tip is a negative rotation about the direction.
    const velocity = scale(cross(axis.direction, point), -1);
    if (length(velocity) < 1e-9) return;
    const there = project(add(point, scale(velocity, step)));
    const screen: Screen = [(there[0] - here[0]) / step, (there[1] - here[1]) / step];
    if (Math.hypot(screen[0], screen[1]) < MIN_SCREEN_SPEED) return;
    candidates.push({ axis: a, layers: layersOf(a), screen });
  });
  return candidates;
}

/** The candidate that best follows `drag`: the one whose screen direction is closest to it. */
export function chooseCandidate(candidates: readonly DragCandidate[], drag: Screen): DragCandidate | undefined {
  const d = Math.hypot(drag[0], drag[1]);
  if (d === 0) return undefined;
  let best: DragCandidate | undefined;
  let bestScore = -1;
  for (const c of candidates) {
    const speed = Math.hypot(c.screen[0], c.screen[1]);
    const score = Math.abs((c.screen[0] * drag[0] + c.screen[1] * drag[1]) / (speed * d));
    if (score > bestScore) {
      bestScore = score;
      best = c;
    }
  }
  return best;
}

/** How far a drag has turned the candidate's layer, in radians clockwise from the tip. */
export function dragAngle(candidate: DragCandidate, drag: Screen): number {
  const [x, y] = candidate.screen;
  return (x * drag[0] + y * drag[1]) / (x * x + y * y);
}

/**
 * The whole steps a released drag settles on. Nearest step, but a drag past a quarter of a step
 * counts as one, since a short flick is meant as a turn.
 */
export function snapSteps(angle: number, order: number): number {
  const step = (2 * Math.PI) / order;
  const steps = Math.round(angle / step);
  if (steps === 0 && Math.abs(angle) > step / 4) return Math.sign(angle);
  return steps;
}

/** How closely an axis must point along a clicked face's normal to be that face's axis. */
export const FACE_AXIS_ALIGNMENT = 0.99;

/**
 * The turn a click on a centre makes: the outer layer of the face it shows, clockwise seen from
 * that face (`back` the other way). A centre is a piece with one sticker, wherever it sits on the
 * face; the face is the one the clicked surface lies on, facing `normal`. The axis is the one
 * along that normal: through the face itself on a cube or a Megaminx (its tip layer), and through
 * the opposite vertex on a Pyraminx (its base layer, which is the face). `undefined` for a piece
 * with several stickers, or a face no axis runs through.
 */
export function clickTurn(
  puzzle: CompiledPuzzle,
  stickersOnPiece: number,
  normal: Vec3,
  back: boolean,
): Turn | undefined {
  if (stickersOnPiece !== 1) return undefined;
  let best = -1;
  let alignment = 0;
  puzzle.axes.forEach((axis, a) => {
    const d = dot(axis.direction, normal) / length(normal);
    if (Math.abs(d) > Math.abs(alignment)) {
      alignment = d;
      best = a;
    }
  });
  if (best < 0 || Math.abs(alignment) < FACE_AXIS_ALIGNMENT) return undefined;
  const axis = puzzle.axes[best]!;
  const layers = axis.cuts.length + 1;
  // Seen from its tip, an axis turns clockwise by positive amounts. A face at the other end sees
  // that turn the other way round.
  const fromTip = alignment > 0;
  const layer = fromTip ? 0 : layers - 1;
  const clockwise = fromTip ? 1 : axis.order - 1;
  const amount = back ? axis.order - clockwise : clockwise;
  return { axis: best, layers: [layer, layer], amount };
}

