// The classifier against real scans (docs/m6-plan.md, step 7): every scan kept in `fixtures/`
// (colours sampled from the owner's puzzles, and the labels the engine accepted) is classified
// again, and the bar is that at least nine in ten come out right with no correction. Until the
// first scans are kept, there is nothing to measure and the test is skipped.

import { describe, expect, it } from "vitest";
import { compileSync } from "@twistforge/engine/node";
import { anchorsOf, classify } from "./classify";
import type { TestScan } from "./testSet";

/** Every kept scan, by file name. */
const scans = Object.entries(import.meta.glob<TestScan>("./fixtures/*.json", { eager: true, import: "default" }));

/** How many stickers `labels` put in another group than `truth` does, matching groups by majority. */
function misread(labels: number[], truth: number[]): number {
  const votes = new Map<number, Map<number, number>>();
  labels.forEach((l, i) => {
    const row = votes.get(l) ?? new Map<number, number>();
    row.set(truth[i]!, (row.get(truth[i]!) ?? 0) + 1);
    votes.set(l, row);
  });
  const best = new Map([...votes].map(([l, row]) => [l, [...row].sort((a, b) => b[1] - a[1])[0]![0]]));
  return labels.filter((l, i) => best.get(l) !== truth[i]).length;
}

describe("the classifier on kept scans", () => {
  it.skipIf(scans.length === 0)("reads at least nine in ten with no correction", () => {
    const report = scans.map(([file, scan]) => {
      const sizes = [...new Set(scan.truth)].map((t) => scan.truth.filter((x) => x === t).length);
      const puzzle = compileSync(scan.puzzle);
      return { file, wrong: misread(classify(scan.samples, sizes, anchorsOf(puzzle), puzzle.stickers.map((s) => s.face)).labels, scan.truth) };
    });
    for (const { file, wrong } of report) console.log(`${file}: ${wrong} stickers misread`);
    const right = report.filter((r) => r.wrong === 0).length;
    expect(right / report.length).toBeGreaterThanOrEqual(0.9);
  });
});
