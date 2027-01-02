// Colour classification for a scan (docs/m6-plan.md, step 5): one sampled colour per sticker in,
// one label per sticker out, under the rule that each colour appears exactly as often as the
// puzzle has it.
//
// The steps: sRGB to CIELAB; white balance from the scan itself (the most neutral, brightest group
// of stickers is taken as white and made neutral); then clustering into the puzzle's colours with
// fixed sizes, by k-means++ seeds, a balanced assignment (greedy, then improved by swaps), and new
// centres, a few rounds. Each sticker also gets its labels ranked from likeliest, so a correction
// can step through them, and a confidence: how much nearer its colour is than the next.
//
// Nothing here knows the puzzle's colours: labels are cluster numbers, and the engine matches them
// to the puzzle's colours by the pieces (`readLook`).

import type { CompiledPuzzle } from "@twistforge/engine";

/** A colour as sampled: red, green and blue, 0 to 255. */
export type Rgb = [number, number, number];
/** A colour in CIELAB: lightness 0 to 100, then a and b. */
export type Lab = [number, number, number];

/** What classification found. */
export interface Classified {
  /** Per sticker, its label (a cluster number). */
  labels: number[];
  /** Per label, the colour its stickers show on average, white balanced, `#rrggbb`. */
  colours: string[];
  /** Per sticker, every label from likeliest to least. */
  ranked: number[][];
  /** Per sticker, how sure: the gap between its label's distance and the next label's (0 = a toss-up). */
  confidence: number[];
  /** Per sticker, how far its colour is from its label's: large for what is no sticker at all (a finger, a glint). */
  misfit: number[];
}

/** sRGB 0–255 to linear 0–1. */
const linear = (c: number) => {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};
/** Linear 0–1 to sRGB 0–255. */
const gamma = (v: number) => 255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

/** Linear RGB to CIELAB (D65). */
function labOfLinear([r, g, b]: [number, number, number]): Lab {
  const x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
  const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  const z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
  const f = (t: number) => (t > 0.008856 ? Math.cbrt(t) : 7.787 * t + 16 / 116);
  const [fx, fy, fz] = [f(x), f(y), f(z)];
  return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
}

/** sRGB 0–255 to CIELAB. */
export const labOf = (c: Rgb): Lab => labOfLinear([linear(c[0]), linear(c[1]), linear(c[2])]);

/** A linear colour as `#rrggbb`. */
function hexOfLinear(c: [number, number, number]): string {
  return `#${c.map((v) => Math.round(Math.min(255, Math.max(0, gamma(Math.min(1, Math.max(0, v)))))).toString(16).padStart(2, "0")).join("")}`;
}

/**
 * The distance two colours are apart for telling stickers apart: lightness counts less than hue,
 * since shading changes lightness across one face while red and orange differ mostly in hue.
 */
function distance(p: Lab, q: Lab): number {
  const dl = (p[0] - q[0]) * 0.6;
  return Math.hypot(dl, p[1] - q[1], p[2] - q[2]);
}

/** A small seeded random source, so a classification is the same every time. */
function random(seed: number) {
  let s = seed >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 2 ** 32;
  };
}

/**
 * Corrects the white balance by the scan itself: the stickers most likely white (bright and
 * nearly neutral), as many as one colour has, are averaged, and every channel scaled so that
 * average comes out neutral. A scan whose most neutral group is not nearly neutral (no white on
 * the puzzle, or light far off) is scaled by the grey-world average of all stickers instead.
 */
export function whiteBalance(samples: Rgb[], perColour: number): [number, number, number][] {
  const lin = samples.map((c): [number, number, number] => [linear(c[0]), linear(c[1]), linear(c[2])]);
  const scored = samples
    .map((c, i) => {
      const [l, a, b] = labOf(c);
      return { i, score: l - 2 * Math.hypot(a, b), chroma: Math.hypot(a, b) };
    })
    .sort((p, q) => q.score - p.score)
    .slice(0, Math.max(1, perColour));
  const white = scored.every((s) => s.chroma < 40) ? scored.map((s) => lin[s.i]!) : lin;
  const mean = [0, 1, 2].map((k) => white.reduce((s, c) => s + c[k]!, 0) / white.length);
  const grey = (mean[0]! + mean[1]! + mean[2]!) / 3;
  const gain = mean.map((m) => (m > 1e-6 ? grey / m : 1));
  // Bright enough that white comes out near white, not grey.
  const lift = white === lin ? 1 : 0.9 / Math.max(...mean.map((m, k) => m * gain[k]!), 1e-6);
  return lin.map((c) => [c[0] * gain[0]! * lift, c[1] * gain[1]! * lift, c[2] * gain[2]! * lift]);
}

/**
 * Assigns every point to a cluster so that cluster `c` gets exactly `sizes[c]` points, at the
 * least total cost: the transportation problem, solved exactly by successive shortest paths.
 *
 * Points are added one at a time, each by the cheapest way to make room for it: straight into a
 * cluster with space, or into a full one whose cheapest-to-move point moves on, and so on, to a
 * cluster with space. Those chains are shortest paths on a graph of the clusters alone (few, at
 * most twenty), whose edge `a → b` costs the least extra any point in `a` pays to move to `b`;
 * Bellman–Ford finds them, since moving a point can cost less than nothing. Each step keeps the
 * assignment of the points so far optimal, so the last one is.
 */
export function balancedAssign(cost: number[][], sizes: number[]): number[] {
  const n = cost.length;
  const k = sizes.length;
  const out = new Array<number>(n).fill(-1);
  const filled = new Array<number>(k).fill(0);
  for (let p = 0; p < n; p++) {
    // Edges between clusters: the cheapest point of `a` to move to `b`, and what it costs.
    const edge: number[][] = Array.from({ length: k }, () => new Array<number>(k).fill(Infinity));
    const mover: number[][] = Array.from({ length: k }, () => new Array<number>(k).fill(-1));
    for (let q = 0; q < p; q++) {
      const a = out[q]!;
      for (let b = 0; b < k; b++) {
        if (b === a) continue;
        const d = cost[q]![b]! - cost[q]![a]!;
        if (d < edge[a]![b]!) {
          edge[a]![b] = d;
          mover[a]![b] = q;
        }
      }
    }
    // Bellman–Ford from the new point into every cluster.
    const dist = cost[p]!.slice();
    const from = new Array<number>(k).fill(-1);
    for (let round = 0; round < k; round++) {
      let changed = false;
      for (let a = 0; a < k; a++)
        for (let b = 0; b < k; b++) {
          const d = dist[a]! + edge[a]![b]!;
          if (d < dist[b]! - 1e-12) {
            dist[b] = d;
            from[b] = a;
            changed = true;
          }
        }
      if (!changed) break;
    }
    // The cheapest cluster with room ends the chain; walk it back, moving each point on.
    let end = -1;
    for (let c = 0; c < k; c++) if (filled[c]! < sizes[c]! && (end === -1 || dist[c]! < dist[end]!)) end = c;
    if (end === -1) throw new Error("more points than the sizes hold");
    filled[end]!++;
    let at = end;
    while (from[at] !== -1) {
      const a = from[at]!;
      out[mover[a]![at]!] = at;
      at = a;
    }
    out[p] = at;
  }
  return out;
}

/**
 * Classifies sampled sticker colours into `sizes.length` colours, colour `k` on `sizes[k]` stickers.
 *
 * `anchors`, when known, are one sticker of each colour (an odd cube's fixed centres,
 * `anchorsOf`): the groups start from them and each keeps its own, which tells red from orange
 * where their stickers alone would run together.
 *
 * `looks`, when given, says for each sticker which look of the camera it was seen in. A camera sets
 * its exposure and white balance anew for every face, so that one red comes out as two: the looks
 * are evened out against each other before the last word.
 */
export function classify(samples: Rgb[], sizes: number[], anchors: readonly number[] | null = null, looks: readonly number[] | null = null, seed = 1): Classified {
  const k = sizes.length;
  const perColour = Math.round(samples.length / k);
  let balanced = whiteBalance(samples, perColour);
  let labs = balanced.map(labOfLinear);
  // A few starts from different seeds; the one whose stickers sit closest to their colours wins.
  let best: { labels: number[]; centres: Lab[]; total: number } | null = null;
  for (let start = 0; start < (anchors ? 1 : RESTARTS); start++) {
    const run = cluster(labs, sizes, seed + start * 7919, anchors);
    if (!best || run.total < best.total) best = run;
  }
  for (let round = 0; looks && round < LEVELLINGS; round++) {
    balanced = levelled(balanced, best!.labels, looks);
    labs = balanced.map(labOfLinear);
    best = cluster(labs, sizes, seed, anchors, best!.labels);
  }
  const { labels, centres } = best!;

  const cost = labs.map((p) => centres.map((c) => distance(p, c)));
  const ranked = cost.map((row) => [...row.keys()].sort((a, b) => row[a]! - row[b]!));
  // The assigned label first, then the rest by distance.
  const rankedFromLabel = ranked.map((r, i) => [labels[i]!, ...r.filter((l) => l !== labels[i])]);
  const confidence = cost.map((row, i) => {
    const own = row[labels[i]!]!;
    const other = Math.min(...row.filter((_, c) => c !== labels[i]));
    return Math.max(0, other - own);
  });
  const misfit = cost.map((row, i) => row[labels[i]!]!);
  const colours = [...Array(k).keys()].map((c) => {
    const members = balanced.filter((_, i) => labels[i] === c);
    const mean = [0, 1, 2].map((d) => members.reduce((s, m) => s + m[d]!, 0) / Math.max(1, members.length)) as [number, number, number];
    return hexOfLinear(mean);
  });
  return { labels, colours, ranked: rankedFromLabel, confidence, misfit };
}

/** How many k-means starts a classification tries. */
const RESTARTS = 4;
/** How many times the looks are evened out and the stickers grouped again. */
const LEVELLINGS = 6;
/** How many stickers' worth of doubt there is that a look's light differed at all: a few odd stickers should not move it. */
const LEVEL_DOUBT = 1;

/**
 * The stickers' linear colours with each look's light evened out: every channel of a look is scaled
 * so that its stickers come, on average, to the mean colours of the groups they are in.
 */
function levelled(colours: [number, number, number][], labels: readonly number[], looks: readonly number[]): [number, number, number][] {
  // Logarithms, in which a change of light is a shift; the floor keeps near-black channels from counting for much.
  const logs = colours.map((c) => c.map((v) => Math.log(Math.max(v, 0) + 0.02)));
  /** The mean of some stickers' logarithms, channel by channel. */
  const mean = (of: number[]) => [0, 1, 2].map((d) => of.reduce((s, i) => s + logs[i]![d]!, 0) / Math.max(1, of.length));
  const all = [...labels.keys()];
  const groups = [...Array(Math.max(...labels) + 1).keys()].map((g) => mean(all.filter((i) => labels[i] === g)));
  const shifts = new Map(
    [...new Set(looks)].map((look) => {
      const of = all.filter((i) => looks[i] === look);
      return [look, [0, 1, 2].map((d) => of.reduce((s, i) => s + groups[labels[i]!]![d]! - logs[i]![d]!, 0) / (of.length + LEVEL_DOUBT))] as const;
    }),
  );
  return colours.map((c, i) => c.map((v, d) => v * Math.exp(shifts.get(looks[i]!)![d]!)) as [number, number, number]);
}

/**
 * One sticker of each colour, where the puzzle has them for certain: the stickers of pieces no turn
 * moves from their face against the others (an odd cube's or a Megaminx's centres), or null.
 */
export function anchorsOf(puzzle: CompiledPuzzle): number[] | null {
  for (const orbit of puzzle.orbits) {
    const stickers = orbit.pieces.flatMap((p) => puzzle.pieces[p]!.stickers);
    if (stickers.length === puzzle.faces.length && orbit.pieces.length === stickers.length && new Set(stickers.map((s) => puzzle.stickers[s]!.face)).size === stickers.length) return stickers;
  }
  return null;
}

/** What it costs to part an anchor from its group: more than any assignment could save. */
const PINNED = 1e6;

/**
 * One k-means run under the counts, from an earlier grouping, the anchors or else k-means++ seeds:
 * the labels, the centres, and the total distance of the stickers from their centres.
 */
function cluster(labs: Lab[], sizes: number[], seed: number, anchors: readonly number[] | null, from: readonly number[] | null = null): { labels: number[]; centres: Lab[]; total: number } {
  const k = sizes.length;
  const next = random(seed);

  // k-means++ seeds.
  const centres: Lab[] = from
    ? sizes.map((_, c) => {
        const members = labs.filter((_, i) => from[i] === c);
        return [0, 1, 2].map((d) => members.reduce((s, m) => s + m[d]!, 0) / Math.max(1, members.length)) as Lab;
      })
    : anchors ? anchors.map((a) => labs[a]!) : [labs[Math.floor(next() * labs.length)]!];
  while (centres.length < k) {
    const d = labs.map((p) => Math.min(...centres.map((c) => distance(p, c))) ** 2);
    const total = d.reduce((s, v) => s + v, 0);
    let r = next() * total;
    let pick = 0;
    while (pick < d.length - 1 && r > d[pick]!) r -= d[pick++]!;
    centres.push(labs[pick]!);
  }

  // Balanced rounds: assign under the counts, then move each centre to its stickers' mean. The
  // cluster sizes are matched to the counts by giving the largest count to the cluster that would
  // take most stickers freely (all counts are equal on most puzzles).
  const order = sizes.map((s, i) => [s, i] as const).sort((p, q) => q[0] - p[0]);
  let labels: number[] = [];
  for (let round = 0; round < 8; round++) {
    const cost = labs.map((p) => centres.map((c) => distance(p, c)));
    anchors?.forEach((a, c) => (cost[a] = cost[a]!.map((d, other) => (other === c ? d : PINNED))));
    const free = new Array<number>(k).fill(0);
    for (const row of cost) free[row.indexOf(Math.min(...row))]!++;
    const byFree = [...centres.keys()].sort((p, q) => free[q]! - free[p]!);
    const capacity = new Array<number>(k).fill(0);
    byFree.forEach((cluster, rank) => (capacity[cluster] = order[rank]![0]));
    const now = balancedAssign(cost, capacity);
    const settled = now.every((c, i) => c === labels[i]);
    labels = now;
    for (let c = 0; c < k; c++) {
      const members = labs.filter((_, i) => labels[i] === c);
      if (members.length > 0) centres[c] = [0, 1, 2].map((d) => members.reduce((s, m) => s + m[d]!, 0) / members.length) as Lab;
    }
    if (settled) break;
  }
  const total = labs.reduce((s, p, i) => s + distance(p, centres[labels[i]!]!), 0);
  return { labels, centres, total };
}
