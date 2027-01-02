// Finding a cube's faces in a camera picture (docs/m6-plan.md, "Automatic capture"): no outline to
// fill, the puzzle held anywhere, turned any way, seen at a slant.
//
// The steps, on a small picture so that they run many times a second:
//
// 1. *Patches.* A sticker is a smooth patch with an edge all round it. Pixels where the colour
//    hardly changes are joined into patches, and a patch is kept when it is as compact as a slanted
//    square (its area against the spread of its pixels).
// 2. *Grids.* On a slanted square's own terms (its spread turned into a circle's) the next
//    sticker is one step away, and the two steps, across and down, are as long as each other and
//    square to each other. From every patch such a pair of steps is looked for and followed from
//    sticker to sticker, the step adapting to the perspective on the way.
// 3. *A face.* A grid that is exactly N wide and N high, with most of its stickers seen, is a face.
//    The perspective map that fits them best gives the place of every sticker, those missed
//    (a logo, a finger's edge, two alike that ran together) included.
//
// Which face it is and which way up is not known here and not needed: `collect.ts` gathers faces,
// and the engine puts them together (`assembleFaces`).

import { samplePatch, type Pixels } from "./capture";
import type { Rgb } from "./classify";
import type { Point } from "./net";

/** A face found in a picture. */
export interface FoundFace {
  /** Its corners in picture pixels, in the order (0,0), (N,0), (N,N), (0,N) of the cells' rows and columns. */
  corners: [Point, Point, Point, Point];
  /** Each cell's colour, row by row, seen from outside; which side is the top is arbitrary. */
  cells: Rgb[];
  /** Whether a sticker's own patch was seen in each cell. Where not, a finger, a glint or a logo may be what was read. */
  sure: boolean[];
  /** How good a view it is, 0 to 1: seen square on, large, its stickers even in colour. */
  quality: number;
}

/** A smooth patch: where it is, how big, and its spread (the covariance of its pixels). */
interface Patch {
  x: number;
  y: number;
  area: number;
  /** Covariance: xx, xy, yy. */
  xx: number;
  xy: number;
  yy: number;
}

/** How much a colour may change across a pixel inside a sticker. Tried in turn, picture by picture: a dim picture's edges are fainter, a noisy one's stickers rougher. */
export const EDGE_LEVELS = [20, 34, 12];
/** The least a patch may measure, in pixels. */
const MIN_AREA = 24;
/** The most of the picture one sticker may fill. */
const MAX_SHARE = 0.12;
/**
 * The most slanted a face may be seen: its area against that of the square on its longer side,
 * about the cosine of the angle. Just short of 45°, where two faces are seen alike and their grids
 * run on into each other.
 */
const MIN_SLANT = 0.72;
/** A slanted square's pixels spread as a circle's would when divided by this much of their side. */
const SIDE = Math.sqrt(12);

/** The smooth patches of a picture that could be stickers. */
function patchesOf({ data, width, height }: Pixels, edge: number): Patch[] {
  const n = width * height;
  // 1 where the colour hardly changes, 0 on an edge and, once taken into a patch, too.
  const smooth = new Uint8Array(n);
  for (let y = 1; y < height - 1; y++)
    for (let x = 1; x < width - 1; x++) {
      const i = (y * width + x) * 4;
      const w = width * 4;
      let change = 0;
      for (let k = 0; k < 3; k++) {
        const across = Math.abs(data[i + 4 + k]! - data[i - 4 + k]!);
        const down = Math.abs(data[i + w + k]! - data[i - w + k]!);
        change = Math.max(change, across, down);
      }
      if (change < edge) smooth[y * width + x] = 1;
    }
  const out: Patch[] = [];
  const stack = new Int32Array(n);
  const most = n * MAX_SHARE;
  for (let start = 0; start < n; start++) {
    if (!smooth[start]) continue;
    let top = 0;
    stack[top++] = start;
    smooth[start] = 0;
    let [area, sx, sy, sxx, sxy, syy] = [0, 0, 0, 0, 0, 0];
    while (top > 0) {
      const p = stack[--top]!;
      const x = p % width;
      const y = (p - x) / width;
      area++;
      sx += x;
      sy += y;
      sxx += x * x;
      sxy += x * y;
      syy += y * y;
      // The picture's rim is never smooth, so no neighbour is off it.
      for (const q of [p - 1, p + 1, p - width, p + width])
        if (smooth[q]) {
          smooth[q] = 0;
          stack[top++] = q;
        }
    }
    if (area < MIN_AREA || area > most) continue;
    const [x, y] = [sx / area, sy / area];
    const patch = { x, y, area, xx: sxx / area - x * x, xy: sxy / area - x * y, yy: syy / area - y * y };
    const det = patch.xx * patch.yy - patch.xy ** 2;
    // A parallelogram's area is 12 √det, an ellipse's 4π √det; holes, arms and hollows lower it.
    if (det <= 0 || area / (12 * Math.sqrt(det)) < 0.8) continue;
    // Too thin to be a sticker that could be read.
    const half = (patch.xx + patch.yy) / 2;
    const root = Math.sqrt(Math.max(0, half * half - det));
    if ((half - root) / (half + root) < 0.09) continue;
    out.push(patch);
  }
  return out;
}

/** A step from one sticker to the next. */
type Step = [number, number];

/** The length of a step on a patch's own terms: 1 is the patch's side. */
function ownLength(p: Patch, [dx, dy]: Step): number {
  const det = p.xx * p.yy - p.xy ** 2;
  return Math.sqrt((p.yy * dx * dx - 2 * p.xy * dx * dy + p.xx * dy * dy) / det) / SIDE;
}

/** The cosine between two steps on a patch's own terms: 0 when they are square to each other. */
function ownCosine(p: Patch, a: Step, b: Step): number {
  const det = p.xx * p.yy - p.xy ** 2;
  const dot = (p.yy * a[0] * b[0] - p.xy * (a[0] * b[1] + a[1] * b[0]) + p.xx * a[1] * b[1]) / det;
  return dot / (SIDE * SIDE * ownLength(p, a) * ownLength(p, b));
}

/** A sticker on a grid: its column and row, and its patch. */
interface Cell {
  col: number;
  row: number;
  patch: number;
}

/** Stickers on a grid, by column and row. */
type Grid = Map<string, Cell>;

/**
 * Follows a pair of steps from patch `seed` as far as stickers go, at most `n` each way. The steps
 * are carried along and adapt, since perspective changes them across a face.
 */
function follow(patches: Patch[], near: (x: number, y: number) => number[], seed: number, across: Step, down: Step, n: number): Grid {
  const grid: Grid = new Map();
  const taken = new Set<number>([seed]);
  grid.set("0,0", { col: 0, row: 0, patch: seed });
  const queue = [{ col: 0, row: 0, patch: seed, across, down }];
  while (queue.length > 0) {
    const at = queue.shift()!;
    const from = patches[at.patch]!;
    for (const [dc, dr] of [[1, 0], [-1, 0], [0, 1], [0, -1]] as const) {
      const [col, row] = [at.col + dc, at.row + dr];
      const key = `${col},${row}`;
      if (grid.has(key) || Math.abs(col) > n || Math.abs(row) > n) continue;
      const step: Step = [dc * at.across[0] + dr * at.down[0], dc * at.across[1] + dr * at.down[1]];
      const reach = 0.28 * Math.hypot(step[0], step[1]);
      let best = -1;
      let gap = reach;
      for (const q of near(from.x + step[0], from.y + step[1])) {
        if (taken.has(q)) continue;
        const to = patches[q]!;
        const ratio = to.area / from.area;
        if (ratio < 0.45 || ratio > 2.2) continue;
        const d = Math.hypot(to.x - from.x - step[0], to.y - from.y - step[1]);
        if (d < gap) [best, gap] = [q, d];
      }
      if (best < 0) continue;
      const to = patches[best]!;
      const seen: Step = [(to.x - from.x) * (dc + dr), (to.y - from.y) * (dc + dr)];
      // Half the old step, half the one just seen.
      const blend = (old: Step): Step => [(old[0] + seen[0]) / 2, (old[1] + seen[1]) / 2];
      taken.add(best);
      grid.set(key, { col, row, patch: best });
      queue.push({ col, row, patch: best, across: dc ? blend(at.across) : at.across, down: dr ? blend(at.down) : at.down });
    }
  }
  return grid;
}

/** The perspective map of the plane, as the nine numbers of its matrix (the last 1). */
type Homography = number[];

/** Where a perspective map takes a point. */
function project(h: Homography, x: number, y: number): Point {
  const w = h[6]! * x + h[7]! * y + 1;
  return [(h[0]! * x + h[1]! * y + h[2]!) / w, (h[3]! * x + h[4]! * y + h[5]!) / w];
}

/** The perspective map that takes `from` nearest to `to` (four points or more), or null where they do not fix one. */
export function fitHomography(from: Point[], to: Point[]): Homography | null {
  // Least squares on the eight unknowns: the normal equations, solved by elimination. The picture
  // points are scaled to about one, so that the sums keep their precision.
  const scale = Math.max(...to.flat().map(Math.abs), 1);
  const m = Array.from({ length: 8 }, () => new Array<number>(9).fill(0));
  // Adds one equation `row · h = value` to the normal equations.
  const add = (row: number[], value: number) => {
    for (let i = 0; i < 8; i++) {
      for (let j = 0; j < 8; j++) m[i]![j]! += row[i]! * row[j]!;
      m[i]![8]! += row[i]! * value;
    }
  };
  from.forEach(([x, y], k) => {
    const [u, v] = [to[k]![0] / scale, to[k]![1] / scale];
    add([x, y, 1, 0, 0, 0, -u * x, -u * y], u);
    add([0, 0, 0, x, y, 1, -v * x, -v * y], v);
  });
  for (let c = 0; c < 8; c++) {
    let pivot = c;
    for (let r = c + 1; r < 8; r++) if (Math.abs(m[r]![c]!) > Math.abs(m[pivot]![c]!)) pivot = r;
    if (Math.abs(m[pivot]![c]!) < 1e-10) return null;
    [m[c], m[pivot]] = [m[pivot]!, m[c]!];
    for (let r = 0; r < 8; r++) {
      if (r === c) continue;
      const f = m[r]![c]! / m[c]![c]!;
      for (let k = c; k < 9; k++) m[r]![k]! -= f * m[c]![k]!;
    }
  }
  const h = m.map((row, i) => row[8]! / row[i]!);
  return [...h.slice(0, 6).map((v) => v * scale), h[6]!, h[7]!, 1];
}

/**
 * The windows of a grid that could be a face: `n` wide and high, a sticker seen on each side, at
 * least `enough` in all. A grid wider than the face met something in the background, and only some
 * of its windows are a face; where it runs on by half a row or more it is a bigger grid (tiles, keys, a
 * bigger cube) and no window of it is one. A grid narrower has a side hidden, and where it
 * lies on the face cannot be told.
 */
function windowsOf(grid: Grid, n: number, enough: number): Cell[][] {
  const all = [...grid.values()];
  const cols = all.map((c) => c.col);
  const rows = all.map((c) => c.row);
  const out: Cell[][] = [];
  for (let col = Math.min(...cols); col <= Math.max(...cols) - n + 1; col++)
    for (let row = Math.min(...rows); row <= Math.max(...rows) - n + 1; row++) {
      const cells = all.filter((c) => c.col >= col && c.col < col + n && c.row >= row && c.row < row + n);
      const sides = [cells.some((c) => c.col === col), cells.some((c) => c.col === col + n - 1), cells.some((c) => c.row === row), cells.some((c) => c.row === row + n - 1)];
      if (cells.length < enough || !sides.every(Boolean)) continue;
      // The stickers beside the window, on each of its four sides.
      const inCols = all.filter((c) => c.col >= col && c.col < col + n);
      const inRows = all.filter((c) => c.row >= row && c.row < row + n);
      const beside = [inRows.filter((c) => c.col === col - 1), inRows.filter((c) => c.col === col + n), inCols.filter((c) => c.row === row - 1), inCols.filter((c) => c.row === row + n)];
      if (beside.every((b) => b.length < Math.max(2, Math.ceil(n / 2)))) out.push(cells);
    }
  return out;
}

/** A face fitted to stickers, its colours not read yet. */
interface Fit {
  h: Homography;
  corners: FoundFace["corners"];
  /** The cells a sticker was seen in. */
  sure: boolean[];
  /** How good a view it is, as far as its shape tells. */
  quality: number;
}

/** Fits a face to the stickers of an `n`×`n` window of a grid, or null when they are none. */
function fitFace({ width, height }: Pixels, patches: Patch[], cells: Cell[], n: number): Fit | null {
  const col0 = Math.min(...cells.map((c) => c.col));
  const row0 = Math.min(...cells.map((c) => c.row));
  const from = cells.map((c): Point => [c.col - col0 + 0.5, c.row - row0 + 0.5]);
  const to = cells.map((c): Point => [patches[c.patch]!.x, patches[c.patch]!.y]);
  const h = fitHomography(from, to);
  if (!h) return null;
  const corners = [[0, 0], [n, 0], [n, n], [0, n]].map(([x, y]) => project(h, x!, y!)) as FoundFace["corners"];
  // Partly outside the picture: its rim is cut off.
  if (corners.some(([x, y]) => !(x >= 0 && y >= 0 && x < width && y < height))) return null;
  // The sides of the face: how slanted it is, and how big.
  const sides = corners.map((p, i) => Math.hypot(p[0] - corners[(i + 1) % 4]![0], p[1] - corners[(i + 1) % 4]![1]));
  const [wide, high] = [(sides[0]! + sides[2]!) / 2, (sides[1]! + sides[3]!) / 2];
  const area = Math.abs(corners.reduce((s, p, i) => s + p[0] * corners[(i + 1) % 4]![1] - p[1] * corners[(i + 1) % 4]![0], 0)) / 2;
  const slant = area / Math.max(wide, high) ** 2;
  if (slant < MIN_SLANT) return null;
  // Every sticker seen must be where the map says.
  const step = Math.min(wide, high) / n;
  const strays = from.map((p, i) => {
    const q = project(h, p[0], p[1]);
    return Math.hypot(q[0] - to[i]![0], q[1] - to[i]![1]);
  });
  const miss = Math.max(...strays) / step;
  if (miss > 0.2) return null;
  // And as big as a cell, less the gap between stickers: this drops a grid of something else.
  const areas = cells.map((c) => patches[c.patch]!.area).sort((a, b) => a - b);
  const typical = areas[areas.length >> 1]!;
  const filled = typical / (area / (n * n));
  if (filled < 0.3) return null;
  const size = Math.min(1, Math.sqrt(area) / (0.5 * Math.min(width, height)));
  const sure = new Array<boolean>(n * n).fill(false);
  // A patch that misses most of its cell is a sticker half covered, or something else.
  for (const c of cells) sure[(c.row - row0) * n + c.col - col0] = patches[c.patch]!.area > 0.75 * typical;
  return { h, corners, sure, quality: slant * (0.5 + 0.5 * size) * (cells.length / (n * n)) * (1 - miss) };
}

/** Reads a fitted face's colours. */
function readFace(pixels: Pixels, { h, corners, sure, quality }: Fit, n: number): FoundFace {
  const read = [...Array(n * n).keys()].map((i) => {
    const [x, y] = [i % n, Math.floor(i / n)];
    return samplePatch(pixels, [project(h, x, y), project(h, x + 1, y), project(h, x + 1, y + 1), project(h, x, y + 1)]);
  });
  const rough = read.reduce((s, r) => s + Math.min(r.spread, 40), 0) / read.length / 40;
  return { corners, cells: read.map((r) => r.colour), sure, quality: quality * (1 - rough) };
}

/**
 * The best view of a face of an `n`×`n`×`n` cube in a picture, or null when there is none. `edge`
 * is one of `EDGE_LEVELS`.
 */
export function findFace(pixels: Pixels, n: number, edge = EDGE_LEVELS[0]!): FoundFace | null {
  const patches = patchesOf(pixels, edge);
  if (patches.length < n * n * 0.5) return null;
  // Patches by a coarse raster, to find those near a point quickly.
  const cell = Math.max(8, Math.sqrt(pixels.width * pixels.height) / 16);
  const raster = new Map<number, number[]>();
  // A raster square's key.
  const keyOf = (cx: number, cy: number) => cx * 1024 + cy;
  patches.forEach((p, i) => {
    const key = keyOf(Math.floor(p.x / cell), Math.floor(p.y / cell));
    const list = raster.get(key);
    if (list) list.push(i);
    else raster.set(key, [i]);
  });
  // The patches in the squares within `reach` of a point.
  const within = (x: number, y: number, reach: number) => {
    const out: number[] = [];
    for (let cx = Math.floor((x - reach) / cell); cx <= Math.floor((x + reach) / cell); cx++)
      for (let cy = Math.floor((y - reach) / cell); cy <= Math.floor((y + reach) / cell); cy++) out.push(...(raster.get(keyOf(cx, cy)) ?? []));
    return out;
  };

  /** The fewest stickers of a face that must be seen: all four of a 2×2, six of a 3×3, fewer of more. */
  const enough = n === 2 ? 4 : Math.ceil(n * n * (n === 3 ? 0.66 : 0.55));
  let best: Fit | null = null;
  const explained = new Set<number>();
  for (let seed = 0; seed < patches.length; seed++) {
    if (explained.has(seed)) continue;
    const p = patches[seed]!;
    // A patch is its sticker less the edge all round it, so on a small one the next is further off
    // for its size. Any further still is the sticker across the corner (√2 steps).
    const longest = 1.38 + 4 / Math.sqrt(p.area);
    const reach = 2 * SIDE * Math.sqrt(Math.max(p.xx, p.yy));
    const steps = within(p.x, p.y, reach).flatMap((q): { step: Step; length: number }[] => {
      const to = patches[q]!;
      const ratio = to.area / p.area;
      if (q === seed || ratio < 0.45 || ratio > 2.2) return [];
      const step: Step = [to.x - p.x, to.y - p.y];
      const length = ownLength(p, step);
      return length > 0.95 && length < longest ? [{ step, length }] : [];
    });
    // Every pair of steps is tried: the one that reaches most stickers may have run on into the
    // background where another stops at the face's rim.
    let here: Fit | null = null;
    let members: number[] = [];
    for (const a of steps)
      for (const d of steps) {
        // `down` is a quarter turn clockwise from `across` on the picture (y down), so that the
        // face is read as seen from outside, never mirrored.
        if (a.step[0] * d.step[1] - a.step[1] * d.step[0] <= 0) continue;
        if (Math.max(a.length, d.length) > 1.3 * Math.min(a.length, d.length)) continue;
        if (Math.abs(ownCosine(p, a.step, d.step)) > 0.35) continue;
        // The same pair a quarter turn on finds the same grid.
        if (a.step[0] < 0 || (a.step[0] === 0 && a.step[1] < 0)) if (here) continue;
        const grid = follow(patches, (x, y) => within(x, y, 0.3 * reach), seed, a.step, d.step, n);
        for (const cells of windowsOf(grid, n, enough)) {
          const face = fitFace(pixels, patches, cells, n);
          if (!face || (here && here.quality >= face.quality)) continue;
          here = face;
          members = cells.map((c) => c.patch);
        }
      }
    for (const m of members) explained.add(m);
    if (here && (!best || here.quality > best.quality)) best = here;
  }
  return best && readFace(pixels, best, n);
}
