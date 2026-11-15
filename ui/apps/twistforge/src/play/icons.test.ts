// The picker's icons: every family draws something sensible inside its box, and the two ways of
// turning one solid look different.

import { describe, expect, it } from "vitest";
import type { PuzzleSpec } from "@twistforge/engine";
import { iconShapes } from "./icons";

const FAMILIES: PuzzleSpec["family"][] = [
  "cube",
  "pyraminx",
  "megaminx",
  "faceOctahedron",
  "vertexOctahedron",
  "faceIcosahedron",
  "vertexIcosahedron",
  "cuboid",
  "cubeShaped",
  "bandaged",
  "skewb",
  "mirror",
  "pocket",
  "ghost",
];

/** Every number in a set of paths. */
const numbers = (paths: readonly string[]) => paths.join(" ").match(/-?[\d.]+|NaN|Infinity/g) ?? [];

describe("puzzle icons", () => {
  it.each(FAMILIES)("%s: faces, cuts and one tinted layer, all inside the box", (family) => {
    const shapes = iconShapes(family);
    const paths = shapes.flatMap((s) => [...s.faces.map((f) => f.d), ...s.layers, s.cuts, s.outlines]);
    expect(shapes.every((s) => s.faces.length >= 1)).toBe(true);
    expect(shapes.some((s) => s.layers.length > 0)).toBe(true);
    expect(shapes.some((s) => s.cuts.length > 0)).toBe(true);
    for (const n of numbers(paths)) {
      const x = Number(n);
      expect(Number.isFinite(x), n).toBe(true);
      expect(x).toBeGreaterThanOrEqual(0);
      expect(x).toBeLessThanOrEqual(32);
    }
  });

  it("a face-turning and a vertex-turning solid of one shape draw differently", () => {
    // All of a family's cut lines, as one string to compare.
    const cuts = (f: PuzzleSpec["family"]) => iconShapes(f).map((s) => s.cuts).join("");
    expect(cuts("faceOctahedron")).not.toBe(cuts("vertexOctahedron"));
    expect(cuts("faceIcosahedron")).not.toBe(cuts("vertexIcosahedron"));
  });
});
