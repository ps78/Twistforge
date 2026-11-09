// Sample jobs for the bridge check. The symmetric groups (M0) are brute-force enumerations, big
// enough to show progress and to be worth cancelling. The cube counts (M1) run Schreier–Sims on
// the compiled cube; both bridges must arrive at the published number of states. The solves (M3)
// search by node budget, not by time, so both bridges must find the very same solution.

import type { EnumerateRequest, JobRequest, PuzzleSpec } from "@twistforge/engine";

/** The symmetric group on `n` points, as the group a full n-cycle and one swap generate. */
export function symmetricGroup(n: number): EnumerateRequest {
  const cycle = Array.from({ length: n }, (_, i) => (i + 1) % n);
  const swap = Array.from({ length: n }, (_, i) => (i === 0 ? 1 : i === 1 ? 0 : i));
  return { kind: "enumerate", generators: [cycle, swap], maxStates: 5_000_000 };
}

/** Count the states of the n×n×n cube. */
function cubeCount(size: number): JobRequest {
  return { kind: "countStates", puzzle: { family: "cube", size } };
}

/** Count the states of a puzzle of another family. */
function countOf(puzzle: PuzzleSpec): JobRequest {
  return { kind: "countStates", puzzle };
}

/** Solve a fixed scramble of the n×n×n. */
function cubeSolve(size: number, moves: string): JobRequest {
  return { kind: "solve", puzzle: { family: "cube", size }, moves };
}

/** A job offered in the bridge check: a stable id, the label in the picker, and the request. */
export interface Sample {
  id: string;
  label: string;
  request: JobRequest;
}

/** The sample a fresh page starts with: done in well under a second through either bridge. */
export const DEFAULT_SAMPLE: Sample = { id: "s9", label: "S₉ · enumerate 362 880 states", request: symmetricGroup(9) };

/** Every job the bridge check offers, from quick enumerations to big counts and solves. */
export const SAMPLES: readonly Sample[] = [
  { id: "s8", label: "S₈ · enumerate 40 320 states", request: symmetricGroup(8) },
  DEFAULT_SAMPLE,
  { id: "s10", label: "S₁₀ · enumerate 3 628 800 states", request: symmetricGroup(10) },
  { id: "cube3", label: "3×3×3 · count its states", request: cubeCount(3) },
  { id: "cube7", label: "7×7×7 · count its states", request: cubeCount(7) },
  { id: "cube10", label: "10×10×10 · count its states", request: cubeCount(10) },
  { id: "pyraminx", label: "Pyraminx · count its states", request: countOf({ family: "pyraminx", size: 3 }) },
  { id: "megaminx", label: "Megaminx · count its states", request: countOf({ family: "megaminx", size: 3 }) },
  { id: "petaminx", label: "Petaminx · count its states", request: countOf({ family: "megaminx", size: 9 }) },
  { id: "fto", label: "FTO · count its states", request: countOf({ family: "faceOctahedron", size: 3 }) },
  { id: "trajber", label: "Trajber's Octahedron · count its states", request: countOf({ family: "vertexOctahedron", size: 3 }) },
  { id: "icosahedron", label: "Face-turning icosahedron 3 · count its states", request: countOf({ family: "faceIcosahedron", size: 3 }) },
  { id: "vertexIcosahedron", label: "Vertex-turning icosahedron 9 · count its states", request: countOf({ family: "vertexIcosahedron", size: 9 }) },
  {
    // A shape-shifting puzzle is not a group and has no count; its scramble tests every turn it
    // draws for blocking, the heaviest work it has.
    id: "cuboid",
    label: "10×10×9 shape-shifting cuboid · scramble",
    request: { kind: "scramble", puzzle: { family: "cuboid", size: [10, 10, 9] }, seed: 1 },
  },
  {
    id: "solve2",
    label: "2×2×2 · solve optimally",
    request: cubeSolve(2, "R U2 F' R2 U' F U2 R' F2 U"),
  },
  {
    id: "solve3",
    label: "3×3×3 · solve by two-phase",
    request: cubeSolve(3, "D2 F' L2 U R2 B L' D' F2 R U2 L D B2 R' F U' L2 B D' R2 F2 U L'"),
  },
  {
    id: "solvePyraminx",
    label: "Pyraminx · solve optimally",
    request: { kind: "solve", puzzle: { family: "pyraminx", size: 3 }, moves: "U L' R B' u l' r b R' U" },
  },
  {
    id: "solveMasterPyraminx",
    label: "Master Pyraminx · solve by commutators",
    request: { kind: "solve", puzzle: { family: "pyraminx", size: 4 }, moves: "U 2R' b 3L u' 2B R" },
  },
  {
    id: "solve7",
    label: "7×7×7 · solve in stages",
    request: cubeSolve(7, "3Rw U2 2F' L 3Uw' B2 2R D' 3Fw2 R' 2U L2 3Bw D F' 2L2 U' 3Rw2 B 2D"),
  },
];
