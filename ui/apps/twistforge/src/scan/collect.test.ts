// Automatic capture from end to end, but for the camera: a scrambled cube is turned before it, its
// faces are found and collected picture by picture, and the engine puts them together into the
// very state that was drawn.

import { describe, expect, it } from "vitest";
import { compileSync, resultSync } from "@twistforge/engine/node";
import type { AssembleFacesResult, PuzzleSpec } from "@twistforge/engine";
import type { Rgb } from "./classify";
import { choices, Collector, gridSize, putTogether, sameFace, sidesOf, spin, stickersByCell, type PutTogether } from "./collect";
import { EDGE_LEVELS, findFace, type FoundFace } from "./detect";
import { layoutNet } from "./net";
import { film, REAL, scrambled } from "./testFilm";
import { draw, type Scene } from "./testScene";

/** Films a scrambled cube and scans it: what was put together, at which picture, and whether it is the cube drawn. */
async function scan(size: number, seed: number, scene: Omit<Scene, "turn" | "fingers">, held = false, frames = 82) {
  const spec: PuzzleSpec = { family: "cube", size };
  const puzzle = compileSync(spec);
  const net = layoutNet(puzzle);
  const n = gridSize(puzzle)!;
  const shown = scrambled(puzzle, spec, seed);
  const colours = shown.map((f) => REAL[puzzle.faces[f]!.name]!);
  const collector = new Collector(n);
  // The engine's answer, as the page gets it from its worker.
  const ask = (faces: number[][], scheme: number[]) => Promise.resolve(resultSync({ kind: "assembleFaces", puzzle: spec, faces, scheme }) as AssembleFacesResult);
  let found: PutTogether | null = null;
  let at = 0;
  // Twice round at most: a side whose every look was spoilt by a finger gets another.
  for (const turn of [...film(frames, seed), ...film(frames, seed)]) {
    // The hands change their grip now and then.
    const fingers = !held ? null : Math.floor(at / 11) % 2 ? "ends" : "sides";
    const picture = draw(puzzle, colours, { ...scene, turn, seed: at + 1, fingers }, 400, 300);
    const face = findFace(picture, n, EDGE_LEVELS[at % 2]);
    const sighting = collector.add(face, at * 100);
    at++;
    if (sighting.kind !== "new" && at % 6 !== 0) continue;
    if (collector.collected().length < 6) continue;
    found = await putTogether(collector.collected(), puzzle, net, n, ask);
    if (found) break;
  }
  // The look put together, up to which label stands for which colour and how the cube is held:
  // the engine reads both, and the same scramble must come out of them.
  const right =
    found?.ways.some((way) => {
      const labels = way.map((i) => found!.classified.labels[i]!);
      return holds(puzzle.moves, labels, shown);
    }) ?? false;
  return { found, at, right, collected: collector.collected().length };
}

/** Whether two looks are one cube held two ways, their colours named apart. */
function holds(moves: { axis: number; stickers: number[] }[], labels: number[], shown: number[]): boolean {
  // A whole quarter turn is every layer of an axis turned: all 24 ways to hold a cube come from two of them.
  const whole = [0, 1].map((axis) => {
    const layers = moves.filter((m) => m.axis === axis);
    return labels.map((_, s) => layers.reduce((t, m) => m.stickers[t]!, s));
  });
  const names = (look: number[]) => {
    const first = new Map<number, number>();
    return look.map((l) => first.get(l) ?? (first.set(l, first.size), first.size - 1)).join();
  };
  const want = names(shown);
  const seen = new Set<string>();
  const queue = [labels];
  while (queue.length > 0) {
    const look = queue.pop()!;
    const key = look.join();
    if (seen.has(key)) continue;
    seen.add(key);
    if (names(look) === want) return true;
    for (const w of whole) queue.push(look.map((_, s) => look[w[s]!]!));
  }
  return false;
}

const [RED, ORANGE, WHITE, BLUE] = [REAL.R!, REAL.L!, REAL.U!, REAL.B!];

describe("collecting faces", () => {
  it("turns a face a quarter clockwise", () => {
    expect(spin(["a", "b", "c", "d"], 2, 1)).toEqual(["c", "a", "d", "b"]);
    expect(spin(["a", "b", "c", "d"], 2, 4)).toEqual(["a", "b", "c", "d"]);
  });

  it("knows a face again turned round and in dimmer, warmer light, and not for another", () => {
    const face: Rgb[] = [RED, WHITE, BLUE, ORANGE, WHITE, RED, BLUE, BLUE, ORANGE];
    const later = spin(face, 3, 1).map(([r, g, b]): Rgb => [r * 0.88, g * 0.84, b * 0.78]);
    // A view with every sticker clear but those covered.
    const seen = (cells: Rgb[], covered: number[] = []) => ({ cells, sure: cells.map((_, i) => !covered.includes(i)) });
    expect(sameFace(seen(face), seen(later), 3)).toBe(3);
    const other = face.map((c, i): Rgb => (i === 4 ? BLUE : c));
    expect(sameFace(seen(face), seen(other), 3)).toBeNull();
    // The camera's exposure and white balance have changed.
    const brighter = face.map(([r, g, b]): Rgb => [r * 0.72, g * 0.68, b * 0.8]);
    expect(sameFace(seen(face), seen(brighter), 3)).toBe(0);
    // A plain red side is not a plain orange one.
    expect(sameFace(seen(face.map(() => RED)), seen(face.map(() => ORANGE)), 3)).toBeNull();
    // Three stickers under a finger.
    const held = face.map((c, i): Rgb => (i % 3 === 0 ? [205, 150, 120] : c));
    expect(sameFace(seen(face), seen(held), 3)).toBeNull();
    expect(sameFace(seen(face), seen(held, [0, 3, 6]), 3)).toBe(0);
  });

  it("keeps counting a face while something else is seen in between", () => {
    const collector = new Collector(3);
    const corners: FoundFace["corners"] = [[0, 0], [1, 0], [1, 1], [0, 1]];
    // A face found, all of it clear.
    const view = (cells: Rgb[]): FoundFace => ({ corners, cells, sure: cells.map(() => true), quality: 0.8 });
    const face: Rgb[] = [RED, WHITE, BLUE, ORANGE, WHITE, RED, BLUE, BLUE, ORANGE];
    const wall: Rgb[] = face.map(() => [150, 140, 125]);
    const kinds = [face, wall, face, wall, face, wall, face].map((cells, i) => collector.add(view(cells), i * 100).kind);
    expect(kinds).toEqual(["unsure", "unsure", "unsure", "unsure", "new", "new", "known"]);
  });

  it("counts two readings of a side with one centre once, and tries them apart first", () => {
    // A face of a 3×3×3 by its centre, the rest of it `rest`, seen so many times.
    const reading = (id: number, centre: Rgb, rest: Rgb, seen: number) => ({ id, cells: [...Array(9).keys()].map((i) => (i === 4 ? centre : rest)), sure: Array<boolean>(9).fill(true), seen, quality: 0.8 });
    const all = Object.values(REAL).map((c, i) => reading(i + 1, c, BLUE, 5));
    const again = reading(7, REAL.F!.map((v) => v * 0.9) as Rgb, RED, 9);
    const sides = sidesOf([...all, again], 6, 3);
    expect(sides.map((s) => s.map((c) => c.id)).sort()).toEqual([[1], [2], [3], [4], [6], [7, 5]].sort());
    const [first, second] = choices([...all, again], 6, 28, sides);
    expect(first!.map((c) => c.id).sort()).toEqual([1, 2, 3, 4, 6, 7]);
    expect(second!.map((c) => c.id).sort()).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it("orders a face's cells as the net shows them", () => {
    const puzzle = compileSync({ family: "cube", size: 3 });
    const net = layoutNet(puzzle);
    for (let f = 0; f < 6; f++) {
      const cells = stickersByCell(puzzle, net, f, 3);
      expect([...cells].sort((a, b) => a - b)).toEqual(puzzle.stickers.flatMap((s, i) => (s.face === f ? [i] : [])));
    }
  });

  it("is for cubes only", () => {
    expect(gridSize(compileSync({ family: "cube", size: 4 }))).toBe(4);
    expect(gridSize(compileSync({ family: "megaminx", size: 3 }))).toBeNull();
    expect(gridSize(compileSync({ family: "pyraminx", size: 3 }))).toBeNull();
  });

  it("scans a scrambled 3×3×3 turned in the hand", { timeout: 60_000 }, async () => {
    const { found, right } = await scan(3, 1, { glint: true, noise: 5, light: [1.05, 0.95, 0.8] }, true);
    expect(found).not.toBeNull();
    expect(right).toBe(true);
  });

  it("scans a scrambled 4×4×4", { timeout: 60_000 }, async () => {
    const { right } = await scan(4, 2, { noise: 4 });
    expect(right).toBe(true);
  });
});

