// Colour classification: synthetic stickers in the usual six cube colours, under warm and cold
// light, shaded and noisy, come out as exactly the six groups they were made from; the counts rule
// holds even when it overrules the nearest colour; and the balanced assignment is optimal on small
// cases checked by brute force.

import { describe, expect, it } from "vitest";
import { balancedAssign, classify, labOf, type Rgb } from "./classify";

/** The six colours of a usual cube sticker set, as a camera sees them in daylight. */
const CUBE: Rgb[] = [
  [235, 235, 230], // white
  [250, 210, 30], // yellow
  [200, 20, 35], // red
  [250, 110, 20], // orange
  [20, 70, 190], // blue
  [20, 160, 70], // green
];

/** A seeded random number in [0, 1). */
function rng(seed: number) {
  let s = seed;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 2 ** 32;
  };
}

/**
 * `perColour` stickers of each colour under a light of the given tint, each shaded by up to
 * `shade` either way and with noise of up to `noise` per channel.
 */
function stickers(perColour: number, tint: Rgb, shade: number, noise: number, seed: number): { samples: Rgb[]; truth: number[] } {
  const r = rng(seed);
  const samples: Rgb[] = [];
  const truth: number[] = [];
  CUBE.forEach((c, colour) => {
    for (let i = 0; i < perColour; i++) {
      const s = 1 + (r() * 2 - 1) * shade;
      samples.push(c.map((v, k) => Math.max(0, Math.min(255, v * s * (tint[k]! / 255) + (r() * 2 - 1) * noise))) as Rgb);
      truth.push(colour);
    }
  });
  return { samples, truth };
}

/** Whether `labels` split the stickers exactly as `truth` does (whatever the numbers). */
function samePartition(labels: number[], truth: number[]): boolean {
  const map = new Map<number, number>();
  const back = new Map<number, number>();
  return labels.every((l, i) => {
    const t = truth[i]!;
    if ((map.get(l) ?? t) !== t || (back.get(t) ?? l) !== l) return false;
    map.set(l, t);
    back.set(t, l);
    return true;
  });
}

describe("classification", () => {
  it("tells red from orange when the camera's light changed from side to side", () => {
    const { samples, truth } = stickers(9, [255, 255, 255], 0.03, 4, 3);
    // Sides of nine stickers of mixed colours, each in an exposure and a tint of its own.
    const light = [[1, 1, 1], [0.62, 0.66, 0.6], [0.85, 0.78, 0.8], [0.55, 0.52, 0.58], [0.95, 0.9, 1], [0.7, 0.74, 0.68]];
    const looks = samples.map((_, i) => (Math.floor(i / 9) * 5 + i) % 6);
    const seen = samples.map((c, i) => c.map((v, k) => v * light[looks[i]!]![k]!) as Rgb);
    expect(samePartition(classify(seen, Array<number>(6).fill(9), null, looks).labels, truth)).toBe(true);
  });

  it.each([
    ["daylight", [255, 255, 255] as Rgb],
    ["a warm lamp", [255, 215, 160] as Rgb],
    ["cold light", [200, 225, 255] as Rgb],
  ])("separates a 3×3×3's colours under %s", (_, tint) => {
    for (let seed = 1; seed <= 10; seed++) {
      const { samples, truth } = stickers(9, tint, 0.2, 8, seed);
      const out = classify(samples, [9, 9, 9, 9, 9, 9]);
      expect(samePartition(out.labels, truth), `seed ${seed}`).toBe(true);
    }
  });

  it("separates a 5×5×5's 150 stickers", () => {
    const { samples, truth } = stickers(25, [255, 230, 190], 0.25, 10, 3);
    expect(samePartition(classify(samples, new Array(6).fill(25)).labels, truth)).toBe(true);
  });

  it("keeps the counts even where the nearest colour says otherwise", () => {
    // One orange sticker so dark it is nearer red: the counts still give each colour nine.
    const { samples } = stickers(9, [255, 255, 255], 0.05, 3, 4);
    samples[27] = [190, 60, 30];
    const out = classify(samples, [9, 9, 9, 9, 9, 9]);
    const counts = new Map<number, number>();
    for (const l of out.labels) counts.set(l, (counts.get(l) ?? 0) + 1);
    expect([...counts.values()]).toEqual([9, 9, 9, 9, 9, 9]);
    // And it is the least sure of all.
    expect(out.confidence.indexOf(Math.min(...out.confidence))).toBe(27);
    // Its next likeliest label is red's, so one tap fixes it if the counts chose wrong.
    expect(out.ranked[27]!.slice(0, 2).sort()).toEqual([out.labels[18]!, out.labels[27]!].sort());
  });

  it("names each colour by what its stickers show, balanced to neutral white", () => {
    const { samples } = stickers(9, [255, 215, 160], 0.1, 4, 5);
    const out = classify(samples, [9, 9, 9, 9, 9, 9]);
    const white = out.colours[out.labels[0]!]!;
    const [l, a, b] = labOf([1, 3, 5].map((i) => parseInt(white.slice(i, i + 2), 16)) as Rgb);
    expect(l).toBeGreaterThan(80);
    expect(Math.hypot(a, b)).toBeLessThan(8);
  });
});

describe("balanced assignment", () => {
  it("is optimal on small cases, against every assignment", () => {
    const r = rng(9);
    for (let t = 0; t < 30; t++) {
      const sizes = t % 2 === 0 ? [2, 2, 2] : [1, 3, 2];
      const cost = Array.from({ length: 6 }, () => sizes.map(() => Math.round(r() * 20)));
      const got = balancedAssign(cost, sizes);
      // An assignment's total cost.
      const total = (a: number[]) => a.reduce((s, c, i) => s + cost[i]![c]!, 0);
      let best = Infinity;
      /** Tries every way to fill the clusters, keeping the cheapest total. */
      const walk = (i: number, a: number[], left: number[]) => {
        if (i === cost.length) return void (best = Math.min(best, total(a)));
        for (let c = 0; c < sizes.length; c++)
          if (left[c]! > 0) {
            left[c]!--;
            walk(i + 1, [...a, c], left);
            left[c]!++;
          }
      };
      walk(0, [], [...sizes]);
      expect(sizes.map((_, c) => got.filter((g) => g === c).length)).toEqual(sizes);
      expect(total(got)).toBe(best);
    }
  });
});
