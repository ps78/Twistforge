// Collecting a puzzle's faces as it is turned before the camera (docs/m6-plan.md, "Automatic
// capture"): which of the faces found picture by picture are one and the same, which are new, and
// when those collected make a puzzle.
//
// A found face comes a quarter turn or more round from one time to the next, its colours a little
// other in other light. Two views are the same face when, turned the best of the four ways, hardly
// any sticker differs. A face counts only after several pictures in a row agree on it, since a
// picture taken mid-turn is blurred; its colour is then the median of its best views, which drops
// glints that wander over it as it moves.
//
// Which face is which, and whether all are right, is the engine's to say (`assembleFaces`): a wrong
// reading fits nowhere, so the camera keeps looking until what it has collected is a real state.

import type { AssembleFacesResult, CompiledPuzzle } from "@twistforge/engine";
import { overlayFor } from "./capture";
import { anchorsOf, balancedAssign, classify, labOf, type Classified, type Lab, type Rgb } from "./classify";
import type { FoundFace } from "./detect";
import type { Net } from "./net";

/** What is compared of a face: its cells' colours, and which of them show a sticker for certain. */
export interface Seen {
  cells: readonly Rgb[];
  sure: readonly boolean[];
}

/** One view of a face, turned the way the face was first seen. */
interface View {
  cells: Rgb[];
  /** Whether a sticker was clearly seen in each cell. */
  sure: boolean[];
  quality: number;
}

/** A face collected. */
export interface Collected {
  /** Its number, which stays when others are dropped. */
  id: number;
  /** Each cell's colour, row by row, as first seen. */
  cells: Rgb[];
  /** Whether each cell's sticker was clearly seen in some view. */
  sure: boolean[];
  /** In how many pictures it was seen. */
  seen: number;
  /** Its best view's quality. */
  quality: number;
}

/** What a picture brought. */
export type Sighting =
  | { kind: "nothing" }
  /** A face, but not yet steady enough to count. */
  | { kind: "unsure" }
  /** A face already collected; `better` when this is its best view so far. */
  | { kind: "known"; id: number; better: boolean }
  /** A face not seen before. */
  | { kind: "new"; id: number };

/** How many pictures in a row must agree before a face counts. */
const STEADY = 3;
/** How long, in milliseconds, those pictures may lie apart. */
const STEADY_GAP = 700;
/** How many of a face's best views its colours are taken from. */
const VIEWS = 9;
/** How far apart, in Lab with lightness counting a third, two stickers may look and be one colour in other light. */
const SAME = 22;

/** The same for faces of one colour all over, which do not tell the light: less than red and orange are apart. */
const SAME_PLAIN = 14;

/** The cells of an `n`×`n` face turned a quarter clockwise `times` times: what lies at each place then. */
export function spin<T>(cells: readonly T[], n: number, times: number): T[] {
  let out = [...cells];
  for (let k = 0; k < times; k++) out = out.map((_, i) => out[(n - 1 - (i % n)) * n + Math.floor(i / n)]!);
  return out;
}

/** How unlike two colours are in different light. */
function unlike(p: Lab, q: Lab): number {
  return Math.hypot((p[0] - q[0]) / 3, p[1] - q[1], p[2] - q[2]);
}

/** How far apart two looks' exposures may be, and how far a channel may stray from the exposure, as logarithms of linear light. */
const EXPOSURE = 1;
const TINT = 0.25;
/** An sRGB channel in linear light, roughly, and back. */
const toLight = (v: number) => (v / 255) ** 2.2;
const fromLight = (v: number) => 255 * Math.min(1, v) ** (1 / 2.2);
/** A colour in light `gain` times as strong, channel by channel. */
const inLight = (c: Rgb, gain: Rgb): Rgb => c.map((v, k) => fromLight(toLight(v) * gain[k]!)) as Rgb;

/** The middle value of some numbers. */
function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  return (sorted[(sorted.length - 1) >> 1]! + sorted[sorted.length >> 1]!) / 2;
}

/**
 * The change of light that best makes the colours `b` those of `a`: the median over the stickers,
 * so that one under a finger does not count, and no more than a camera's own settings change. A
 * tint is allowed little, or an orange face would pass for a red one.
 */
function gainOf(a: readonly Rgb[], b: readonly Rgb[]): Rgb {
  // The floor keeps near-black channels, all noise, from counting for much.
  const shift = [0, 1, 2].map((k) => median(a.map((c, i) => Math.log((toLight(c[k]!) + 0.03) / (toLight(b[i]![k]!) + 0.03)))));
  const exposure = Math.max(-EXPOSURE, Math.min(EXPOSURE, median(shift)));
  return shift.map((s) => Math.exp(exposure + Math.max(-TINT, Math.min(TINT, s - exposure)))) as Rgb;
}

/**
 * Whether two views show one face, and how `b` must be turned, and in what light it must be seen,
 * to be as `a`: the turn with the least difference once the light is evened out, when hardly any
 * sticker differs still. Where there is a middle sticker it must agree, since on a puzzle with
 * fixed centres no other face shares it, and then a few more others may differ. Only stickers
 * clearly seen in both are compared (a finger is no sticker), and there must be enough.
 *
 * A face of one colour all over could be any other in the right light, so its light is left as it is.
 */
function match(a: Seen, b: Seen, n: number): { turn: number; gain: Rgb } | null {
  const p = a.cells.map(labOf);
  /** Whether all the stickers seen clearly look alike. */
  const plain = (s: Seen) => {
    const labs = s.cells.filter((_, i) => s.sure[i]).map(labOf);
    return labs.every((c) => unlike(labs[0]!, c) < SAME_PLAIN);
  };
  const same = plain(a) || plain(b) ? SAME_PLAIN : SAME;
  let best: { turn: number; gain: Rgb; total: number; off: number; middle: number } | null = null;
  for (let turn = 0; turn < 4; turn++) {
    const sure = spin(b.sure, n, turn);
    const cells = spin(b.cells, n, turn);
    const clear = [...cells.keys()].filter((i) => sure[i] && a.sure[i]);
    if (clear.length < 0.45 * n * n) continue;
    const gain: Rgb = same === SAME_PLAIN ? [1, 1, 1] : gainOf(clear.map((i) => a.cells[i]!), clear.map((i) => cells[i]!));
    const gaps = cells.map((c, i) => unlike(p[i]!, labOf(inLight(c, gain))));
    const total = clear.reduce((s, i) => s + Math.min(gaps[i]!, 60), 0) / clear.length;
    if (!best || total < best.total) best = { turn, gain, total, off: clear.filter((i) => gaps[i]! > same).length, middle: n % 2 ? gaps[(n * n - 1) / 2]! : 0 };
  }
  return best && best.off <= Math.floor((n * n) / (n % 2 ? 4 : 9)) && best.middle <= same ? best : null;
}

/** Whether two views show one face, and how `b` must be turned to lie as `a`, or null. */
export const sameFace = (a: Seen, b: Seen, n: number): number | null => match(a, b, n)?.turn ?? null;

/** A view turned, and in light evened out, as `onto` says. */
const laid = (view: View, { turn, gain }: { turn: number; gain: Rgb }, n: number): View => ({
  cells: spin(view.cells, n, turn).map((c) => inLight(c, gain)),
  sure: spin(view.sure, n, turn),
  quality: view.quality,
});

/** The faces collected so far, fed one picture at a time. */
export class Collector {
  private faces: { id: number; views: View[]; seen: number }[] = [];
  /**
   * Runs of late views that agree with each other, turned alike, and when the last of each came.
   * Several, since something in the background may look like a face now and then, and must not
   * break off the puzzle's own.
   */
  private runs: { views: View[]; at: number }[] = [];
  private nextId = 1;

  constructor(private readonly n: number) {}

  /** Takes what one picture showed at `time` (milliseconds) and says what it brought. */
  add(found: FoundFace | null, time: number): Sighting {
    if (!found) return { kind: "nothing" };
    this.runs = this.runs.filter((r) => time - r.at <= STEADY_GAP);
    let run = null;
    let view: View = { cells: found.cells, sure: found.sure, quality: found.quality };
    for (const r of this.runs) {
      const onto = match(r.views.at(-1)!, found, this.n);
      if (!onto) continue;
      view = laid(view, onto, this.n);
      run = r;
      break;
    }
    if (!run) this.runs.push((run = { views: [], at: time }));
    run.views = [...run.views.slice(-STEADY), view];
    run.at = time;
    if (run.views.length < STEADY) return { kind: "unsure" };
    for (const face of this.faces) {
      const onto = match(merged(face.views), view, this.n);
      if (!onto) continue;
      face.seen++;
      const better = view.quality > face.views[0]!.quality;
      face.views = trimmed([...face.views, laid(view, onto, this.n)]);
      this.absorb(face);
      return { kind: "known", id: face.id, better };
    }
    const id = this.nextId++;
    this.faces.push({ id, views: [...run.views].sort((a, b) => b.quality - a.quality), seen: run.views.length });
    return { kind: "new", id };
  }

  /** Takes into `face` every other one that, now that it is better known, turns out to be the same. */
  private absorb(face: { id: number; views: View[]; seen: number }) {
    for (const other of this.faces) {
      const onto = other === face ? null : match(merged(face.views), merged(other.views), this.n);
      if (!onto) continue;
      face.views = trimmed([...face.views, ...other.views.map((v) => laid(v, onto, this.n))]);
      face.seen += other.seen;
      // The one found first keeps its place and number.
      face.id = Math.min(face.id, other.id);
      this.faces = this.faces.filter((f) => f !== other).sort((a, b) => a.id - b.id);
    }
  }

  /** The faces collected, in the order they were found. */
  collected(): Collected[] {
    return this.faces.map((f) => ({ id: f.id, ...merged(f.views), seen: f.seen, quality: f.views[0]!.quality }));
  }

  /** Forgets a face, to be looked at again. */
  drop(id: number) {
    this.faces = this.faces.filter((f) => f.id !== id);
    this.runs = [];
  }
}

/**
 * A face out of its views: per cell, the median of each channel over the views that saw a sticker
 * there clearly, or over all where none did.
 */
function merged(views: View[]): { cells: Rgb[]; sure: boolean[] } {
  const clear = views[0]!.cells.map((_, i) => views.filter((v) => v.sure[i]));
  const cells = clear.map((some, i): Rgb => {
    const from = some.length > 0 ? some : views;
    // One channel's median over the views.
    const middle = (k: number) => {
      const values = from.map((v) => v.cells[i]![k]!).sort((a, b) => a - b);
      return (values[(values.length - 1) >> 1]! + values[values.length >> 1]!) / 2;
    };
    return [middle(0), middle(1), middle(2)];
  });
  return { cells, sure: clear.map((some) => some.length > 0) };
}

/**
 * The views worth keeping, best first: the best few, and any other that
 * clearly saw a sticker which those kept before it saw at most twice.
 */
function trimmed(views: View[]): View[] {
  const kept: View[] = [];
  for (const view of [...views].sort((a, b) => b.quality - a.quality))
    if (kept.length < VIEWS || view.sure.some((s, i) => s && kept.filter((k) => k.sure[i]).length < 3)) kept.push(view);
  return kept;
}

/**
 * The size of a puzzle's faces when automatic capture can find them: `n` for a cube, whose faces
 * are `n`×`n` squares, or null for anything else. Judged by the stickers, not the family.
 */
export function gridSize(puzzle: CompiledPuzzle): number | null {
  const perFace = puzzle.stickers.length / puzzle.faces.length;
  const n = Math.round(Math.sqrt(perFace));
  const square = n * n === perFace && puzzle.faces.length === 6 && puzzle.stickers.every((s) => s.vertices.length === 4);
  return square && !puzzle.jamming ? n : null;
}

/** For each cell of a face, row by row as the face lies in the net, the sticker there. */
export function stickersByCell(puzzle: CompiledPuzzle, net: Net, face: number, n: number): number[] {
  const overlay = overlayFor(net, face, puzzle.stickers.map((s) => s.face), 1000, 1000);
  const middles = overlay.outlines.map((o) => [o.reduce((s, p) => s + p[0], 0) / o.length, o.reduce((s, p) => s + p[1], 0) / o.length] as const);
  const [x0, y0] = [Math.min(...middles.map((m) => m[0])), Math.min(...middles.map((m) => m[1]))];
  const step = Math.max((Math.max(...middles.map((m) => m[0])) - x0) / (n - 1), 1);
  const out = new Array<number>(n * n).fill(-1);
  middles.forEach(([x, y], k) => (out[Math.round((y - y0) / step) * n + Math.round((x - x0) / step)] = overlay.stickers[k]!));
  return out;
}

/** The colours of faces, one after another, each in the order of the stickers of the puzzle's face 0. */
export function samplesOf(faces: readonly (readonly Rgb[])[], puzzle: CompiledPuzzle, net: Net, n: number): Rgb[] {
  const cells = stickersByCell(puzzle, net, 0, n);
  const order = [...cells.keys()].sort((a, b) => cells[a]! - cells[b]!);
  return faces.flatMap((f) => order.map((c) => f[c]!));
}

/** The label that most likely stands for each face's usual colour, by how alike they look: each once. */
export function schemeOf(puzzle: CompiledPuzzle, colours: readonly string[]): number[] {
  // `#rrggbb` as Lab.
  const lab = (hex: string) => labOf([1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb);
  const cost = puzzle.faces.map((f) => colours.map((c) => unlike(lab(f.colour), lab(c))));
  return balancedAssign(cost, colours.map(() => 1));
}

/**
 * Labellings worth asking the engine about, likeliest first: the classifier's own, then each with
 * two doubtful stickers' labels traded, where each is the other's second choice (so that every
 * colour still appears as often as it must), the least sure first.
 */
export function labellings(classified: Classified, most: number): number[][] {
  const { labels, ranked, confidence } = classified;
  const out = [labels];
  const doubtful = [...labels.keys()].sort((a, b) => confidence[a]! - confidence[b]!).slice(0, 14);
  const trades = doubtful.flatMap((a, i) =>
    doubtful.slice(i + 1).flatMap((b) => (labels[a] !== labels[b] && ranked[a]![1] === labels[b] && ranked[b]![1] === labels[a] ? [{ a, b, doubt: confidence[a]! + confidence[b]! }] : [])),
  );
  trades.sort((p, q) => p.doubt - q.doubt);
  for (const { a, b } of trades.slice(0, most - 1)) {
    const next = [...labels];
    [next[a], next[b]] = [next[b]!, next[a]!];
    out.push(next);
  }
  return out;
}

/** How alike two middle stickers are, in whatever light, when they are surely one; and when they may be, if there are too many. */
const ONE_CENTRE = 11;
const MAYBE_ONE_CENTRE = 24;

/**
 * The collected faces as the puzzle's sides: several readings of one side, which differ by more
 * than light (a finger, a glint), come together, the one seen most first. On an odd cube the middle
 * stickers tell: two alike are one side, and while there are more sides than the puzzle has, so
 * are the two most alike. An even cube has none, so there each face is a side.
 *
 * It is for counting and showing them, and for what to try first. No reading is lost by it: red and
 * orange middles can be taken for one.
 */
export function sidesOf(collected: readonly Collected[], faces: number, n: number): Collected[][] {
  const sides = collected.map((c) => [c]);
  if (n % 2 === 0) return sides;
  const middle = (c: Collected) => labOf(c.cells[(n * n - 1) / 2]!);
  for (;;) {
    let best: { a: number; b: number; gap: number } | null = null;
    for (let a = 0; a < sides.length; a++)
      for (let b = a + 1; b < sides.length; b++) {
        const gap = Math.min(...sides[a]!.flatMap((p) => sides[b]!.map((q) => unlike(middle(p), middle(q)))));
        if (!best || gap < best.gap) best = { a, b, gap };
      }
    if (!best || best.gap > (sides.length > faces ? MAYBE_ONE_CENTRE : ONE_CENTRE)) return sides;
    sides[best.a] = [...sides[best.a]!, ...sides[best.b]!].sort((p, q) => q.seen - p.seen);
    sides.splice(best.b, 1);
  }
}

/**
 * Which faces to try as the puzzle's when more were collected than it has: those seen most first,
 * and choices with one reading of each side before any with two of the same.
 */
export function choices(collected: readonly Collected[], faces: number, most: number, sides: readonly Collected[][] = collected.map((c) => [c])): Collected[][] {
  const byCount = [...collected].sort((a, b) => b.seen - a.seen);
  const side = new Map(sides.flatMap((s, i) => s.map((c) => [c.id, i] as const)));
  const out: Collected[][] = [];
  let apart = true;
  /** Extends a choice by faces from `from` on. */
  const extend = (chosen: Collected[], from: number) => {
    if (out.length >= most) return;
    if (chosen.length === faces) {
      // The second time round, only those the first left out.
      if (apart || new Set(chosen.map((c) => side.get(c.id))).size < faces) out.push(chosen);
      return;
    }
    for (let i = from; i < byCount.length; i++)
      if (!apart || chosen.every((c) => side.get(c.id) !== side.get(byCount[i]!.id))) extend([...chosen, byCount[i]!], i + 1);
  };
  extend([], 0);
  apart = false;
  extend([], 0);
  return out;
}

/** Collected faces that make a puzzle. */
export interface PutTogether {
  /** The faces used, as `samples` lists them. */
  faces: Collected[];
  /** Every sticker seen, face by face, in the order the engine counts them. */
  samples: Rgb[];
  /** How `samples` were classified, with the labels that fit. */
  classified: Classified;
  /** Each way they fit: per sticker of the puzzle, which of `samples` it is. Usually one. */
  ways: number[][];
}

/**
 * How many choices of faces, and how many labellings of each, are asked about at a time. Enough
 * choices to leave out any two of eight faces: something in the background may be seen longer
 * than any of the puzzle's own.
 */
const CHOICES = 28;
const LABELLINGS = 8;
/** How far from its colour group, in Lab, no sticker lies: those of a good scan stay within about 15, a finger is at 40 and more. */
const NO_STICKER = 30;

/**
 * Tries to make the puzzle of the faces collected, asking the engine through `ask`: null while
 * there are too few, or while they fit in no way, as when one is misread.
 */
export async function putTogether(
  collected: readonly Collected[],
  puzzle: CompiledPuzzle,
  net: Net,
  n: number,
  ask: (faces: number[][], scheme: number[]) => Promise<AssembleFacesResult>,
): Promise<PutTogether | null> {
  const count = puzzle.faces.length;
  const per = n * n;
  // On an odd cube every face's middle sticker is a colour of its own.
  const middle = anchorsOf(puzzle)?.find((s) => puzzle.stickers[s]!.face === 0);
  const ofFirst = stickersByCell(puzzle, net, 0, n).sort((a, b) => a - b);
  const anchors = middle === undefined ? null : [...Array(count).keys()].map((f) => f * per + ofFirst.indexOf(middle));
  for (const faces of choices(collected, count, CHOICES, sidesOf(collected, count, n))) {
    const samples = samplesOf(faces.map((f) => f.cells), puzzle, net, n);
    const classified = classify(samples, puzzle.faces.map(() => per), anchors, samples.map((_, i) => Math.floor(i / per)));
    // Something else than stickers was read: too much of it, and what fits may fit by chance. One
    // such sticker is known from the rest, since every colour appears a fixed number of times.
    if (classified.misfit.filter((d) => d > NO_STICKER).length > 1) continue;
    const scheme = schemeOf(puzzle, classified.colours);
    for (const labels of labellings(classified, LABELLINGS)) {
      const { ways } = await ask([...Array(count).keys()].map((f) => labels.slice(f * per, (f + 1) * per)), scheme);
      if (ways.length > 0) return { faces, samples, classified: { ...classified, labels }, ways };
    }
  }
  return null;
}

/** One way a put-together puzzle fits, its stickers in the puzzle's own order. */
export function arranged({ samples, classified }: PutTogether, way: readonly number[]): { samples: Rgb[]; classified: Classified } {
  return {
    samples: way.map((i) => samples[i]!),
    classified: {
      colours: classified.colours,
      labels: way.map((i) => classified.labels[i]!),
      // A traded sticker's own label first.
      ranked: way.map((i) => [classified.labels[i]!, ...classified.ranked[i]!.filter((l) => l !== classified.labels[i])]),
      confidence: way.map((i) => classified.confidence[i]!),
      misfit: way.map((i) => classified.misfit[i]!),
    },
  };
}
