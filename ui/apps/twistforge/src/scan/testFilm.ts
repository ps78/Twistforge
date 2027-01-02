// A film of a cube being turned before the camera, for the tests: a real scrambled cube drawn
// frame by frame, all of its faces shown in turn.

import { resultSync } from "@twistforge/engine/node";
import type { CompiledPuzzle, PuzzleSpec } from "@twistforge/engine";
import type { Rgb } from "./classify";
import { times, turned, type Matrix } from "./testScene";

/** The colours of a real cube's stickers in daylight, by the app's name of the face. */
export const REAL: Record<string, Rgb> = { U: [225, 228, 225], D: [215, 205, 40], R: [180, 25, 35], L: [235, 95, 25], F: [20, 140, 70], B: [20, 70, 165] };

/** Per sticker of a scrambled cube, the face whose colour it shows. */
export function scrambled(puzzle: CompiledPuzzle, spec: PuzzleSpec, seed: number): number[] {
  const scramble = resultSync({ kind: "scramble", puzzle: spec, seed });
  if (scramble.kind !== "scramble") throw new Error(scramble.kind);
  const shown = puzzle.stickers.map((s) => s.face);
  // Each turn is carried out on the stickers by the compiled layer moves, a quarter at a time.

  for (const turn of scramble.turns)
    for (let k = 0; k < turn.amount; k++)
      for (let layer = turn.layers[0]; layer <= turn.layers[1]; layer++) {
        const move = puzzle.moves.find((m) => m.axis === turn.axis && m.layer === layer)!;
        const before = [...shown];
        move.stickers.forEach((to, from) => (shown[to] = before[from]!));
      }
  return shown;
}

/** How the cube is held in each of `frames` pictures: once round, then the top and the underside, never quite straight, from a start of its own by `seed`. */
export function film(frames: number, seed: number): Matrix[] {
  const start = turned(seed * 90, (seed % 3) * 90, 0);
  return [...Array(frames).keys()].map((k) => {
    const t = (k / frames) * 720;
    const wobble = [7 * Math.sin(k * 0.7 + seed), 9 * Math.cos(k * 0.45 + seed)] as const;
    // Once round the upright axis, then the top tipped to the front, then back and on to the underside.
    const pose = t < 360 ? turned(t, 0, 0) : turned(0, t < 450 ? t - 360 : Math.max(-90, 540 - t), 0);
    return times(turned(wobble[0], wobble[1], seed * 13), times(pose, start));
  });
}
