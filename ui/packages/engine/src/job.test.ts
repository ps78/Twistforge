// The job helpers the pages share: folding events into a view, comparing results, and the words
// a result is shown in.

import { describe, expect, it } from "vitest";
import { approximate, describeResult, nextView, sameResult, type JobView } from "./job";
import type { EnumerateResult, JobProgress } from "./protocol";

/** A progress event at depth 1 with this many nodes. */
const progress = (nodes: number): JobProgress => ({ type: "progress", depth: 1, nodes, elapsedMs: 0 });
/** A complete enumeration with this order and these distances. */
const result = (order: number, distances: number[]): EnumerateResult => ({
  kind: "enumerate",
  order,
  distances,
  complete: true,
});

describe("nextView", () => {
  it("keeps the last progress through to the result", () => {
    let view: JobView = { status: "running" };
    view = nextView(view, progress(10));
    view = nextView(view, { type: "done", result: result(6, [1, 2, 2, 1]) });
    expect(view).toEqual({ status: "done", result: result(6, [1, 2, 2, 1]), progress: progress(10) });
  });

  it("ignores anything after a final event", () => {
    const cancelled = nextView({ status: "running" }, { type: "cancelled" });
    expect(nextView(cancelled, { type: "done", result: result(6, [1, 5]) })).toBe(cancelled);
  });
});

describe("sameResult", () => {
  it("compares the distance distribution, not only the order", () => {
    expect(sameResult(result(6, [1, 2, 2, 1]), result(6, [1, 2, 2, 1]))).toBe(true);
    expect(sameResult(result(6, [1, 2, 2, 1]), result(6, [1, 3, 2]))).toBe(false);
  });
});

describe("describeResult", () => {
  it("prefers the distinct-looking count, the published figure", () => {
    expect(describeResult({ kind: "countStates", order: "707", distinct: "7" })).toBe("7 states");
    expect(describeResult({ kind: "countStates", order: "707", distinct: null })).toBe("707 states");
  });

  it("shortens counts too long to read", () => {
    expect(approximate("3674160")).toBe("3,674,160");
    expect(approximate("43252003274489856000")).toBe("≈ 4.325 × 10¹⁹");
  });
});
