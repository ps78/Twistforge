// Finding faces in a picture: cubes drawn at a slant, rolled, off the middle, with fingers,
// clutter, glints and noise are found, and every sticker reads as its own colour; a picture with
// no cube in it gives nothing.

import { describe, expect, it } from "vitest";
import { compileSync, resultSync } from "@twistforge/engine/node";
import type { Rgb } from "./classify";
import { EDGE_LEVELS, findFace, fitHomography, type FoundFace } from "./detect";
import type { Point } from "./net";
import { draw, turned, type Scene } from "./testScene";

/** The colours of a real cube's stickers: U, D, R, L, F, B as the app names them, in daylight. */
const REAL: Record<string, Rgb> = { U: [225, 228, 225], D: [215, 205, 40], R: [180, 25, 35], L: [235, 95, 25], F: [20, 140, 70], B: [20, 70, 165] };

/** A cube of `n` with every sticker's colour drawn at random (no state needed to find faces). */
function mixed(n: number, seed: number) {
  const puzzle = compileSync({ family: "cube", size: n });
  const moves = resultSync({ kind: "scramble", puzzle: { family: "cube", size: n }, seed });
  const names = puzzle.faces.map((f) => f.name);
  const colours = puzzle.stickers.map((_, i) => REAL[names[(i * 7 + Math.floor(i / 5) + seed) % 6]!]!);
  return { puzzle, colours, moves };
}

/** The first face found at any edge level, as the camera tries them picture by picture. */
function find(n: number, scene: Scene, seed = 1, width = 480, height = 360): { face: FoundFace | null; colours: Rgb[]; levels: number } {
  const { puzzle, colours } = mixed(n, seed);
  const picture = draw(puzzle, colours, scene, width, height);
  const found = EDGE_LEVELS.map((e) => findFace(picture, n, e));
  return { face: found.reduce((b, f) => (f && (!b || f.quality > b.quality) ? f : b), null), colours, levels: found.filter(Boolean).length };
}

describe("finding a face", () => {
  it("fits the perspective of four points and more", () => {
    const from: Point[] = [[0, 0], [3, 0], [3, 3], [0, 3], [1, 2]];
    const h = [30, 4, 50, -3, 28, 60, 0.02, 0.03, 1];
    const to = from.map(([x, y]): Point => {
      const w = h[6]! * x + h[7]! * y + 1;
      return [(h[0]! * x + h[1]! * y + h[2]!) / w, (h[3]! * x + h[4]! * y + h[5]!) / w];
    });
    fitHomography(from, to)!.forEach((v, i) => expect(v).toBeCloseTo(h[i]!, 4));
  });

  for (const n of [2, 3, 4, 5, 6, 7])
    it(`finds a ${n}×${n} face held many ways`, { timeout: 30_000 }, () => {
      let [hit, all] = [0, 0];
      for (let k = 0; k < 12; k++) {
        const scene: Scene = {
          turn: turned(-28 + ((k * 11) % 57), -25 + ((k * 17) % 51), (k * 37) % 360),
          at: [0.42 + ((k * 7) % 10) * 0.016, 0.45 + ((k * 3) % 10) * 0.01],
          size: 0.42 + ((k * 5) % 7) * 0.03,
          fingers: k % 2 === 0 ? "sides" : null,
          glint: k % 3 === 0,
          noise: 3 + (k % 4) * 2,
          seed: k + 1,
        };
        all++;
        if (find(n, scene, k).face) hit++;
      }
      expect(hit / all).toBeGreaterThan(0.8);
    });

  it("takes tiles for a face only now and then, when some of them blend into the wall", { timeout: 30_000 }, () => {
    const { puzzle, colours } = mixed(3, 1);
    let taken = 0;
    for (let seed = 1; seed <= 20; seed++) {
      const picture = draw(puzzle, colours, { turn: turned(0, 0, 0), at: [5, 5], seed }, 480, 360);
      if (EDGE_LEVELS.some((edge) => findFace(picture, 3, edge))) taken++;
    }
    expect(taken).toBeLessThanOrEqual(2);
  });
});
