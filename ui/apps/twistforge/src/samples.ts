// Sample jobs for the bridge check. The symmetric groups (M0) are brute-force enumerations, big
// enough to show progress and to be worth cancelling. The cube counts (M1) run Schreier–Sims on
// the compiled cube; both bridges must arrive at the published number of states.

import type { EnumerateRequest, JobRequest } from "@twistforge/engine";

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

export interface Sample {
  id: string;
  label: string;
  request: JobRequest;
}

/** The sample a fresh page starts with: done in well under a second through either bridge. */
export const DEFAULT_SAMPLE: Sample = { id: "s9", label: "S₉ · enumerate 362 880 states", request: symmetricGroup(9) };

export const SAMPLES: readonly Sample[] = [
  { id: "s8", label: "S₈ · enumerate 40 320 states", request: symmetricGroup(8) },
  DEFAULT_SAMPLE,
  { id: "s10", label: "S₁₀ · enumerate 3 628 800 states", request: symmetricGroup(10) },
  { id: "cube3", label: "3×3×3 · count its states", request: cubeCount(3) },
  { id: "cube7", label: "7×7×7 · count its states", request: cubeCount(7) },
  { id: "cube10", label: "10×10×10 · count its states", request: cubeCount(10) },
];
