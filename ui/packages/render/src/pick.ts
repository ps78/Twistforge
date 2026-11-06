// Drag to turn, as pure functions (design.md, "Interaction"): no per-puzzle code.
//
// For every axis, the touched point lies in one layer, and turning that layer would move the
// point in some direction on screen. The axis whose direction best matches the drag wins. Axes
// nearly parallel to the touched surface's normal are skipped: turning them spins the surface
// under the finger, which is never what a drag across it means.

import type { CompiledPuzzle } from "@twistforge/engine";
import { cross, dot, length, scale, add, type Vec3 } from "./vec";

/** Screen coordinates in pixels, y down. */
export type Screen = [number, number];

/** One way the touched layer could turn. */
export interface DragCandidate {
  axis: number;
  /** The layer the touched piece is in, from the tip. */
  layer: number;
  /** How the touched point moves on screen per radian of turn, clockwise seen from the tip. */
  screen: Screen;
}

/** How parallel an axis may be to the touched surface's normal and still be a candidate. */
export const MAX_NORMAL_ALIGNMENT = 0.8;

/** Candidates whose point moves slower than this on screen (pixels per radian) are skipped. */
export const MIN_SCREEN_SPEED = 4;

/**
 * Every candidate turn for a touch at `point` on a surface facing `normal`. `layerOf(axis)` is
 * the layer the touched piece is in now; `project` maps a point of the puzzle to the screen.
 */
export function dragCandidates(
  puzzle: CompiledPuzzle,
  point: Vec3,
  normal: Vec3,
  layerOf: (axis: number) => number,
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
    candidates.push({ axis: a, layer: layerOf(a), screen });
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
