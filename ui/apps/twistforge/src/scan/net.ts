// The flat net of a puzzle: every face unfolded into the plane, with each sticker's outline in it,
// for the Scan page to paint and to ring stickers on.
//
// This is drawing, not geometry: it only lays out the stickers the engine compiled, each face
// seen from outside. Faces are unfolded about the edges they share, as a paper model would be cut
// open (a cube comes out as a cross), one face at a time in the order of a walk outward from the
// first; a face that would overlap one already placed is tried on another placed neighbour, and
// failing that starts an island of its own beside the others. So any convex puzzle gets a net
// without a layout per puzzle.

import type { CompiledPuzzle, Vec3 } from "@twistforge/engine";

/** A point in the net's plane. */
export type Point = [number, number];

/** The net: per sticker its outline, per face its outline and centre, and the bounds of all. */
export interface Net {
  /** Per sticker, its outline in the plane, counter-clockwise. */
  stickers: Point[][];
  /** Per face, its outline (the hull of its stickers) in the plane. */
  faces: Point[][];
  /** Per face, the middle of its outline: where to write its name. */
  centres: Point[];
  /** The smallest box holding everything: `[minX, minY, maxX, maxY]`. */
  bounds: [number, number, number, number];
  /** The faces in the order they were laid out: each after the face it was unfolded from. */
  order: number[];
  /** Per face, the face it was unfolded from (sharing an edge in the net), or -1 for the first of an island. */
  parent: number[];
}

/** How close two points of the solid must be to count as one. */
const EPS = 1e-6;

/** `a - b`. */
const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
/** The dot product. */
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
/** The cross product. */
const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
/** `a` scaled to length one. */
function unit(a: Vec3): Vec3 {
  const l = Math.hypot(a[0], a[1], a[2]);
  return [a[0] / l, a[1] / l, a[2] / l];
}

/**
 * A basis of a face's plane seen from outside: `u` to the right and `v` up, with `u × v` the
 * outward normal, so outlines keep their counter-clockwise turn. With `up`, `v` is that direction
 * laid into the plane, where it does not stand nearly square to it.
 */
function basis(normal: Vec3, up?: Vec3): [Vec3, Vec3] {
  if (up) {
    const along = dot(up, normal);
    const v: Vec3 = [up[0] - along * normal[0], up[1] - along * normal[1], up[2] - along * normal[2]];
    if (Math.hypot(...v) > 0.1) {
      const vu = unit(v);
      return [cross(vu, normal), vu];
    }
  }
  const helper: Vec3 = Math.abs(normal[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0];
  const u = unit(cross(helper, normal));
  return [u, cross(normal, u)];
}

/** The convex hull of points in the plane, counter-clockwise (Andrew's monotone chain). */
export function hull(points: Point[]): Point[] {
  const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  /** Whether `o → a → b` turns left. */
  const turn = (o: Point, a: Point, b: Point) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  // One chain of the hull (lower or upper), dropping points that do not turn left.
  const half = (list: Point[]) => {
    const out: Point[] = [];
    for (const p of list) {
      while (out.length >= 2 && turn(out[out.length - 2]!, out[out.length - 1]!, p) <= EPS) out.pop();
      out.push(p);
    }
    out.pop();
    return out;
  };
  return [...half(sorted), ...half([...sorted].reverse())];
}

/** A rigid motion of the plane: rotate by the angle whose cosine and sine are `c`, `s`, then move by `t`. */
interface Motion {
  c: number;
  s: number;
  t: Point;
}

/** Applies a motion to a point. */
const move = (m: Motion, p: Point): Point => [m.c * p[0] - m.s * p[1] + m.t[0], m.s * p[0] + m.c * p[1] + m.t[1]];

/** The rotation and shift that take `a` to `a2` and the direction `a → b` to the direction `a2 → b2`. */
function motionOnto(a: Point, b: Point, a2: Point, b2: Point): Motion {
  const from = Math.atan2(b[1] - a[1], b[0] - a[0]);
  const to = Math.atan2(b2[1] - a2[1], b2[0] - a2[0]);
  const c = Math.cos(to - from);
  const s = Math.sin(to - from);
  return { c, s, t: [a2[0] - (c * a[0] - s * a[1]), a2[1] - (s * a[0] + c * a[1])] };
}

/** Whether two convex outlines overlap by more than a touch (separating axis test, slightly shrunk). */
function overlap(a: Point[], b: Point[]): boolean {
  // Each outline pulled in a little toward its middle, so that touching is not overlapping.
  const shrink = (poly: Point[]) => {
    const cx = poly.reduce((s, p) => s + p[0], 0) / poly.length;
    const cy = poly.reduce((s, p) => s + p[1], 0) / poly.length;
    return poly.map(([x, y]): Point => [cx + (x - cx) * 0.98, cy + (y - cy) * 0.98]);
  };
  const [p, q] = [shrink(a), shrink(b)];
  for (const poly of [p, q]) {
    for (let i = 0; i < poly.length; i++) {
      const [x1, y1] = poly[i]!;
      const [x2, y2] = poly[(i + 1) % poly.length]!;
      const axis: Point = [y1 - y2, x2 - x1];
      // The interval an outline covers along the axis.
      const span = (pts: Point[]) => {
        const d = pts.map((pt) => pt[0] * axis[0] + pt[1] * axis[1]);
        return [Math.min(...d), Math.max(...d)] as const;
      };
      const [pMin, pMax] = span(p);
      const [qMin, qMax] = span(q);
      if (pMax <= qMin || qMax <= pMin) return false;
    }
  }
  return true;
}

/** Which side of the line `a → b` a point lies on: positive to the left. */
const side = (a: Point, b: Point, p: Point) => (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);

/** Lays out `puzzle`'s faces as a net. */
export function layoutNet(puzzle: CompiledPuzzle): Net {
  const faceCount = puzzle.faces.length;
  // The walk starts from the face that looks most toward the viewer (+z), flattened with world up
  // (+y) as its up, so the net is seen as the puzzle first is on Play.
  const front = puzzle.faces.reduce((best, f, i) => (f.normal[2] > puzzle.faces[best]!.normal[2] + EPS ? i : best), 0);
  // Each face in its own plane coordinates, with its corners in 3D to find shared edges by.
  const local = puzzle.faces.map((face, f) => {
    const [u, v] = basis(face.normal, f === front ? [0, 1, 0] : undefined);
    // A point of the solid in this face's plane coordinates.
    const flat = (p: Vec3): Point => [dot(p, u), dot(p, v)];
    const corners3: Vec3[] = [];
    const points: Point[] = [];
    puzzle.stickers.forEach((s) => {
      if (s.face !== f) return;
      for (const p of s.vertices) {
        points.push(flat(p));
        corners3.push(p);
      }
    });
    const outline = hull(points);
    // The 3D corner behind each hull point, to compare faces' corners by.
    const corners = outline.map((q) => corners3[points.findIndex((p) => Math.abs(p[0] - q[0]) < EPS && Math.abs(p[1] - q[1]) < EPS)]!);
    return { flat, outline, corners };
  });
  /** The edge two faces share, as indices into each one's outline, or null. */
  const sharedEdge = (a: number, b: number): [number, number, number, number] | null => {
    // Two corners of the solid are one when they nearly coincide.
    const same = (p: Vec3, q: Vec3) => Math.hypot(...sub(p, q)) < 1e-5;
    const pairs: [number, number][] = [];
    local[a]!.corners.forEach((p, i) => local[b]!.corners.forEach((q, j) => same(p, q) && pairs.push([i, j])));
    if (pairs.length < 2) return null;
    return [pairs[0]![0], pairs[1]![0], pairs[0]![1], pairs[1]![1]];
  };

  const placed: (Motion | null)[] = new Array(faceCount).fill(null);
  const parentOf = new Array<number>(faceCount).fill(-1);
  const laidOut: number[] = [];
  const outlines: Point[][] = new Array(faceCount).fill([]);
  /** Places face `f` by a motion, recording its outline. */
  const place = (f: number, m: Motion) => {
    placed[f] = m;
    laidOut.push(f);
    outlines[f] = local[f]!.outline.map((p) => move(m, p));
  };
  /** The motion that unfolds face `f` about the edge it shares with placed face `parent`, or null. */
  const unfold = (f: number, parent: number): Motion | null => {
    const edge = sharedEdge(parent, f);
    if (!edge) return null;
    const [pi, pj, fi, fj] = edge;
    const a2 = outlines[parent]![pi]!;
    const b2 = outlines[parent]![pj]!;
    const outline = local[f]!.outline;
    const m = motionOnto(outline[fi]!, outline[fj]!, a2, b2);
    // The child must lie across the hinge from its parent.
    // The middle of an outline.
    const centre = (poly: Point[]): Point => [poly.reduce((s, p) => s + p[0], 0) / poly.length, poly.reduce((s, p) => s + p[1], 0) / poly.length];
    const child = centre(outline.map((p) => move(m, p)));
    if (Math.sign(side(a2, b2, child)) === Math.sign(side(a2, b2, centre(outlines[parent]!)))) return null;
    return m;
  };

  // A walk outward from the front face; faces that fit nowhere start new islands to the right.
  const order = [front, ...puzzle.faces.map((_, i) => i).filter((i) => i !== front)];
  for (const start of order) {
    if (placed[start]) continue;
    const bounds = boundsOf(outlines.filter((o) => o.length > 0));
    const gap = bounds ? (bounds[3] - bounds[1]) * 0.08 : 0;
    const shift = bounds ? bounds[2] + gap - Math.min(...local[start]!.outline.map((p) => p[0])) : 0;
    place(start, { c: 1, s: 0, t: [shift, 0] });
    const queue = [start];
    while (queue.length > 0) {
      const parent = queue.shift()!;
      for (let f = 0; f < faceCount; f++) {
        if (placed[f]) continue;
        const m = unfold(f, parent);
        if (!m) continue;
        const outline = local[f]!.outline.map((p) => move(m, p));
        if (outlines.some((o, g) => placed[g] && overlap(o, outline))) continue;
        place(f, m);
        parentOf[f] = parent;
        queue.push(f);
      }
    }
  }

  const stickers = puzzle.stickers.map((s) => s.vertices.map((p) => move(placed[s.face]!, local[s.face]!.flat(p))));
  const centres = outlines.map((o): Point => [o.reduce((s, p) => s + p[0], 0) / o.length, o.reduce((s, p) => s + p[1], 0) / o.length]);
  return { stickers, faces: outlines, centres, bounds: boundsOf(outlines)!, order: laidOut, parent: parentOf };
}

/** The bounds of some outlines, or null for none. */
function boundsOf(outlines: Point[][]): [number, number, number, number] | null {
  const all = outlines.flat();
  if (all.length === 0) return null;
  return [Math.min(...all.map((p) => p[0])), Math.min(...all.map((p) => p[1])), Math.max(...all.map((p) => p[0])), Math.max(...all.map((p) => p[1]))];
}
