// A running job, the same shape whichever bridge runs it.
//
// The browser worker and the solver service both start a job, report progress and end with one
// final event. Code above them (the UI) sees only this, so a solve can move between the device
// and the server without the page noticing.

import type { FinalJobEvent, JobEvent, JobProgress, JobRequest, JobResult, SolveResult } from "./protocol";

/** A job that has been started. */
export interface JobHandle {
  /** Resolves with the final event. Never rejects: failures are `failed` events. */
  done: Promise<FinalJobEvent>;
  /** Asks the job to stop; `done` then resolves with `cancelled` (or the result, if it won the race). */
  cancel(): void;
}

/** Starts a job somewhere. One per bridge. */
export type JobRunner = (request: JobRequest, onProgress: (progress: JobProgress) => void) => JobHandle;

/** What a page shows about one job. */
export type JobView =
  | { status: "idle" }
  | { status: "running"; progress?: JobProgress }
  | { status: "done"; result: JobResult; progress?: JobProgress }
  | { status: "failed"; message: string }
  | { status: "cancelled"; progress?: JobProgress };

/** The view after `event`. A final event fixes the view; nothing changes it afterwards. */
export function nextView(view: JobView, event: JobEvent): JobView {
  if (view.status !== "running") {
    return view;
  }
  switch (event.type) {
    case "progress":
      return { status: "running", progress: event };
    case "done":
      return { status: "done", result: event.result, progress: view.progress };
    case "failed":
      return { status: "failed", message: event.message };
    case "cancelled":
      return { status: "cancelled", progress: view.progress };
  }
}

/**
 * Whether two results are the same answer: the cross-bridge check. Both bridges serialise with
 * the same engine code, so equal answers have equal JSON, key order included.
 */
export function sameResult(a: JobResult, b: JobResult): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** A one-line summary of a result, for a page that shows any job. */
export function describeResult(result: JobResult): string {
  switch (result.kind) {
    case "enumerate":
      return `order ${result.order.toLocaleString()}${result.complete ? "" : " (cut short)"} · ${result.distances.length - 1} deep`;
    case "countStates":
      return `${approximate(result.distinct ?? result.order)} states`;
    case "compile":
      return `${result.name}: ${result.pieces.length} pieces, ${result.stickers.length} stickers, ${result.moves.length} layer moves`;
    case "algorithm":
      return `${result.simplified || "nothing"} (${result.simplifiedMetrics.htm} HTM)${result.solved ? " · solved" : ""}`;
    case "scramble":
      return `${result.turns.length} moves${result.randomState ? " (random state)" : ""}: ${result.moves}`;
    case "solve":
      return `${result.metrics.htm} HTM, ${METHOD_NAMES[result.method]}${result.optimal ? " (optimal)" : ""}: ${result.moves || "already solved"}`;
    case "readLook":
      return result.valid
        ? `a real state, setup ${result.turns.length} moves`
        : `not a state: ${result.problems.map((p) => p.kind).join(", ")}`;
    case "assembleFaces":
      return `${result.ways.length} ${result.ways.length === 1 ? "way" : "ways"} to put the faces together`;
  }
}

/** How each solver is named to a person. */
export const METHOD_NAMES: Record<SolveResult["method"], string> = {
  optimal: "optimal search",
  twoPhase: "two-phase",
  staged: "corners first, then commutators",
  reduction: "reduction: centres, edges, then two-phase",
  commutator: "commutators",
  shape: "shape first, then colours",
};

const SUPERSCRIPTS = "⁰¹²³⁴⁵⁶⁷⁸⁹";

/**
 * A decimal integer string, short enough to read: exact up to 15 digits, otherwise four
 * significant figures and a power of ten (`≈ 8.298 × 10³⁴⁷`).
 */
export function approximate(digits: string): string {
  if (digits.length <= 15) {
    return BigInt(digits).toLocaleString("en-US");
  }
  const exponent = [...String(digits.length - 1)].map((d) => SUPERSCRIPTS[Number(d)]).join("");
  return `≈ ${digits[0]}.${digits.slice(1, 4)} × 10${exponent}`;
}
