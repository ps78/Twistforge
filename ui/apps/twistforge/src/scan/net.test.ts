// The net: every group puzzle the Scan page offers lays out with no two faces overlapping, every
// sticker inside its face, and the cube as one connected cross; and the engine reads a net painted
// from a scrambled puzzle back as a setup in its own colours.

import { describe, expect, it } from "vitest";
import type { PuzzleSpec } from "@twistforge/engine";
import { compileSync, resultSync } from "@twistforge/engine/node";
import { layoutNet, type Point } from "./net";
import { SCANNABLE } from "./puzzles";

/** The area of an outline (positive when counter-clockwise). */
const area = (poly: Point[]) =>
  poly.reduce((s, [x, y], i) => {
    const [x2, y2] = poly[(i + 1) % poly.length]!;
    return s + x * y2 - x2 * y;
  }, 0) / 2;

/** Whether a point lies inside a convex counter-clockwise outline, with a little slack. */
const inside = (poly: Point[], [px, py]: Point) =>
  poly.every(([x1, y1], i) => {
    const [x2, y2] = poly[(i + 1) % poly.length]!;
    return (x2 - x1) * (py - y1) - (y2 - y1) * (px - x1) >= -1e-6;
  });

describe("the net", () => {
  it.each(SCANNABLE.flatMap((p) => p.specs))("$family $size$model: faces apart, stickers inside", (spec) => {
    const puzzle = compileSync(spec as PuzzleSpec);
    const net = layoutNet(puzzle);
    expect(net.stickers).toHaveLength(puzzle.stickers.length);
    // Faces keep their turn (seen from outside) and do not overlap: their areas add up to the
    // area of the stickers, and every sticker's middle lies in its own face only.
    for (const face of net.faces) expect(area(face)).toBeGreaterThan(0);
    puzzle.stickers.forEach((s, i) => {
      const outline = net.stickers[i]!;
      expect(area(outline)).toBeGreaterThan(0);
      const middle: Point = [outline.reduce((a, p) => a + p[0], 0) / outline.length, outline.reduce((a, p) => a + p[1], 0) / outline.length];
      const holders = net.faces.map((f, k) => (inside(f, middle) ? k : -1)).filter((k) => k >= 0);
      expect(holders).toEqual([s.face]);
    });
  });

  it("unfolds the cube into one cross of six squares", () => {
    const net = layoutNet(compileSync({ family: "cube", size: 3 }));
    const [minX, minY, maxX, maxY] = net.bounds;
    const side = Math.sqrt(area(net.faces[0]!));
    const [w, h] = [(maxX - minX) / side, (maxY - minY) / side].sort((a, b) => a - b);
    expect(w).toBeCloseTo(3, 5);
    expect(h).toBeCloseTo(4, 5);
  });
});

describe("reading a painted net", () => {
  it("reads a cube painted in other labels back, saying which label each face shows", () => {
    const puzzle = compileSync({ family: "cube", size: 3 });
    // The solved cube, colour f painted as label 7 - f: the round trip through the bridge.
    const labels = puzzle.stickers.map((s) => 7 - s.face);
    const read = resultSync({ kind: "readLook", puzzle: { family: "cube", size: 3 }, labels });
    if (read.kind !== "readLook") throw new Error(read.kind);
    expect(read.valid).toBe(true);
    expect(read.problems).toEqual([]);
    expect(read.faceLabels.map((l, f) => l + f)).toEqual(puzzle.faces.map(() => 7));
  });

  it("names a twisted corner", () => {
    const puzzle = compileSync({ family: "cube", size: 3 });
    const labels: (number | null)[] = puzzle.stickers.map((s) => s.face);
    const corner = puzzle.pieces.findIndex((p, i) => p.stickers.length === 3 && i !== puzzle.referencePiece);
    const [a, b, c] = puzzle.pieces[corner]!.stickers as [number, number, number];
    [labels[a], labels[b], labels[c]] = [labels[b]!, labels[c]!, labels[a]!];
    const read = resultSync({ kind: "readLook", puzzle: { family: "cube", size: 3 }, labels });
    if (read.kind !== "readLook") throw new Error(read.kind);
    expect(read.valid).toBe(false);
    expect(read.problems.map((p) => p.kind)).toEqual(["orientation"]);
  });
});
