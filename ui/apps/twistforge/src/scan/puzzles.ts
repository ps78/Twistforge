// The puzzles the Scan page offers: the group puzzles, whose look is their state. Jamming puzzles
// (cuboids, bandaged cubes and the like) are left out: their shape is part of their state, and a
// face-by-face scan does not see it (docs/m6-plan.md, "Not in M6").

import type { PuzzleSpec } from "@twistforge/engine";

/** A family on offer, with its sizes (or models) as specs and how to name each. */
export interface ScanFamily {
  family: PuzzleSpec["family"];
  label: string;
  specs: PuzzleSpec[];
}

/** One spec per size. */
const sized = (family: "cube" | "pyraminx" | "megaminx" | "faceOctahedron" | "vertexOctahedron" | "faceIcosahedron" | "vertexIcosahedron", sizes: number[]) =>
  sizes.map((size): PuzzleSpec => ({ family, size }));

/** Every puzzle the page can read, cubes first (they are what M6 is tuned on). */
export const SCANNABLE: readonly ScanFamily[] = [
  { family: "cube", label: "Cube", specs: sized("cube", [2, 3, 4, 5, 6, 7, 8, 9, 10]) },
  { family: "pyraminx", label: "Pyraminx", specs: sized("pyraminx", [3, 4, 5, 6, 7]) },
  { family: "megaminx", label: "Megaminx", specs: sized("megaminx", [3, 5]) },
  { family: "skewb", label: "Skewb", specs: [{ family: "skewb", model: "skewb" }] },
  { family: "faceOctahedron", label: "Octahedron · faces", specs: sized("faceOctahedron", [2, 3, 4]) },
  { family: "vertexOctahedron", label: "Octahedron · vertices", specs: sized("vertexOctahedron", [3, 5]) },
  { family: "faceIcosahedron", label: "Icosahedron · faces", specs: sized("faceIcosahedron", [2, 3]) },
  { family: "vertexIcosahedron", label: "Icosahedron · vertices", specs: sized("vertexIcosahedron", [2, 3]) },
];

/** A spec's size or model as the picker shows it. */
export const sizeLabel = (spec: PuzzleSpec): string =>
  "model" in spec ? spec.model : Array.isArray(spec.size) ? spec.size.join("×") : String(spec.size);

/** `cube:3`: how two specs are compared and a choice is remembered. */
export const scanKey = (spec: PuzzleSpec): string => `${spec.family}:${sizeLabel(spec)}`;
