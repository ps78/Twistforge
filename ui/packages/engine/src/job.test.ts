import { describe, expect, it } from "vitest";
import { nextView, sameResult, type JobView } from "./job";
import type { EnumerateResult, JobProgress } from "./protocol";

const progress = (nodes: number): JobProgress => ({ type: "progress", depth: 1, nodes, elapsedMs: 0 });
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
