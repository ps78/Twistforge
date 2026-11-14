// Piece meshes from the engine's cells, as plain arrays (the view hands them to Three.js).
//
// A body is the cell shrunk by the gap plus a rounding radius, then grown by a ball of that
// radius: flat faces, a cylindrical strip along each edge, a spherical patch at each vertex. That
// is exact for any convex cell, so every family gets its pieces from this one function. Strips
// and patches use the same normalised interpolation between face normals, so they meet without
// cracks.
//
// A sticker is its polygon inset by a margin and rounded by the same shrink-and-grow trick in its
// plane, then extruded into a thin tile with a small bevel, standing proud of the body.

import type { CellFace } from "@twistforge/engine";
import {
  add,
  areaVector,
  clip,
  cross,
  dot,
  length,
  mean,
  normalize,
  polytope,
  scale,
  sub,
  unitPlane,
  type Plane,
  type Vec3,
} from "./vec";

/** Triangles with a position and a normal per vertex. */
export interface MeshData {
  positions: number[];
  normals: number[];
  indices: number[];
}

/** Sizes, in the puzzle's units. [`styleFor`] scales them to the puzzle. */
export interface PieceStyle {
  /** Half the gap between neighbouring pieces. */
  gap: number;
  /** The rounding radius of a body's edges. */
  radius: number;
  /** Segments across a rounded edge. */
  segments: number;
  /** The distance from a sticker's edge to the cell's edge. */
  inset: number;
  /** A sticker's corner radius. */
  corner: number;
  /** How far a sticker stands proud of the body. */
  thickness: number;
  /** The bevel on a sticker's top edge. */
  bevel: number;
  /** Segments per rounded sticker corner. */
  cornerSegments: number;
}

/**
 * A style scaled to the smallest piece: a 10×10×10 looks like a small 3×3×3, not like a 3×3×3
 * with hairline gaps. `size` is the smallest cell's width.
 */
export function styleFor(size: number, pieceCount: number): PieceStyle {
  const radius = 0.065 * size;
  const gap = 0.018 * size;
  return {
    gap,
    radius,
    segments: pieceCount > 300 ? 3 : 4,
    inset: gap + radius + 0.02 * size,
    corner: 0.1 * size,
    thickness: 0.014 * size,
    bevel: 0.007 * size,
    cornerSegments: pieceCount > 300 ? 3 : 5,
  };
}

/** The width of a cell: twice the distance from its centre to its nearest face. */
export function cellWidth(cell: readonly CellFace[]): number {
  const centre = mean(cell.flatMap((f) => f.vertices));
  return 2 * Math.min(...cell.map(unitPlane).map((f) => f.offset - dot(f.normal, centre)));
}

/** Collects vertices and triangles into one mesh as a body or tile is built. */
class Builder {
  readonly data: MeshData = { positions: [], normals: [], indices: [] };

  /** Adds a vertex with its normal and returns its index. */
  vertex(p: Vec3, n: Vec3): number {
    this.data.positions.push(p[0], p[1], p[2]);
    this.data.normals.push(n[0], n[1], n[2]);
    return this.data.positions.length / 3 - 1;
  }

  /** A triangle wound so that it faces the way its vertex normals point. */
  triangle(a: number, b: number, c: number): void {
    // Vertex `i`'s position and normal, read back from the flat arrays.
    const p = (i: number): Vec3 => [this.data.positions[3 * i]!, this.data.positions[3 * i + 1]!, this.data.positions[3 * i + 2]!];
    const n = (i: number): Vec3 => [this.data.normals[3 * i]!, this.data.normals[3 * i + 1]!, this.data.normals[3 * i + 2]!];
    const facing = cross(sub(p(b), p(a)), sub(p(c), p(a)));
    if (length(facing) < 1e-14) return;
    if (dot(facing, add(add(n(a), n(b)), n(c))) < 0) this.data.indices.push(a, c, b);
    else this.data.indices.push(a, b, c);
  }

  /** A spherical triangle of directions around `centre`, subdivided `s` times per side. */
  sphericalTriangle(centre: Vec3, radius: number, a: Vec3, b: Vec3, c: Vec3, s: number): void {
    const index: number[][] = [];
    for (let i = 0; i <= s; i++) {
      index.push([]);
      for (let j = 0; j <= s - i; j++) {
        const d = normalize(add(add(scale(a, s - i - j), scale(b, i)), scale(c, j)));
        index[i]!.push(this.vertex(add(centre, scale(d, radius)), d));
      }
    }
    for (let i = 0; i < s; i++) {
      for (let j = 0; j < s - i; j++) {
        this.triangle(index[i]![j]!, index[i + 1]![j]!, index[i]![j + 1]!);
        if (i + j < s - 1) this.triangle(index[i + 1]![j]!, index[i + 1]![j + 1]!, index[i]![j + 1]!);
      }
    }
  }
}

/**
 * Body corners closer than this are one corner. Wire rounding moves a corner by a few 10⁻⁷; the
 * shortest true edge of any body is thousands of times longer.
 */
const WELD = 1e-5;

/**
 * A rounded body for a convex cell. Falls back to a sharp-edged (but still gapped) body when the
 * rounding would swallow the cell.
 */
export function roundedCell(cell: readonly CellFace[], style: PieceStyle): MeshData {
  let radius = style.radius;
  // Offsets move by the gap and radius in true distance, and the flat faces' normals light
  // correctly, only with unit normals.
  const planes = cell.map(unitPlane);
  let faces = polytope(planes.map((f) => ({ normal: f.normal, offset: f.offset - style.gap - radius })));
  if (faces.length < 4) {
    radius = 0;
    faces = polytope(planes.map((f) => ({ normal: f.normal, offset: f.offset - style.gap })));
  }
  const s = radius > 0 ? style.segments : 0;
  const out = new Builder();

  // Corners shared by faces, so edges and vertices can be found. Where four or more faces meet
  // (a Pyraminx's octahedra), planes rounded on the wire no longer meet in one point but in a
  // few, a fraction of a micron apart: they are welded into one corner, and the face rings lose
  // the repeats and slivers that leaves.
  const corners: Vec3[] = [];
  // The index of the welded corner at `p`, added if it is new.
  const cornerOf = (p: Vec3) => {
    const found = corners.findIndex((q) => length(sub(p, q)) < WELD);
    if (found >= 0) return found;
    corners.push(p);
    return corners.length - 1;
  };
  const rings: number[][] = [];
  const normals: Vec3[] = [];
  for (const f of faces) {
    const ring = f.polygon.map(cornerOf).filter((c, k, all) => c !== all[(k + 1) % all.length]);
    if (new Set(ring).size < 3) continue;
    rings.push(ring);
    normals.push(f.plane.normal);
  }

  // Flat faces, pushed out by the radius, on the welded corners so the strips meet them exactly.
  rings.forEach((ring, i) => {
    const n = normals[i]!;
    const ids = ring.map((c) => out.vertex(add(corners[c]!, scale(n, radius)), n));
    for (let k = 1; k + 1 < ids.length; k++) out.triangle(ids[0]!, ids[k]!, ids[k + 1]!);
  });
  if (s === 0) return out.data;

  // Each directed edge a → b belongs to one face; its twin b → a to the neighbour.
  const faceOfEdge = new Map<string, number>();
  rings.forEach((ring, f) => ring.forEach((a, k) => faceOfEdge.set(`${a},${ring[(k + 1) % ring.length]}`, f)));

  // Edge strips.
  rings.forEach((ring, f) =>
    ring.forEach((a, k) => {
      const b = ring[(k + 1) % ring.length]!;
      const g = faceOfEdge.get(`${b},${a}`);
      if (g === undefined || g < f) return;
      const pa = corners[a]!;
      const pb = corners[b]!;
      let previous: [number, number] | undefined;
      for (let t = 0; t <= s; t++) {
        const d = normalize(add(scale(normals[f]!, s - t), scale(normals[g]!, t)));
        const pair: [number, number] = [out.vertex(add(pa, scale(d, radius)), d), out.vertex(add(pb, scale(d, radius)), d)];
        if (previous) {
          out.triangle(previous[0], previous[1], pair[1]);
          out.triangle(previous[0], pair[1], pair[0]);
        }
        previous = pair;
      }
    }),
  );

  // Vertex patches: the faces around each corner in order, found by walking across edges.
  corners.forEach((corner, v) => {
    const around: number[] = [];
    let f = rings.findIndex((ring) => ring.includes(v));
    while (f >= 0 && !around.includes(f)) {
      around.push(f);
      const ring = rings[f]!;
      const next = ring[(ring.indexOf(v) + 1) % ring.length]!;
      f = faceOfEdge.get(`${next},${v}`) ?? -1;
    }
    const dirs = around.map((g) => normals[g]!);
    if (dirs.length === 3) {
      out.sphericalTriangle(corner, radius, dirs[0]!, dirs[1]!, dirs[2]!, s);
    } else if (dirs.length > 3) {
      const centre = normalize(dirs.reduce<Vec3>((acc, d) => add(acc, d), [0, 0, 0]));
      dirs.forEach((d, k) => out.sphericalTriangle(corner, radius, centre, d, dirs[(k + 1) % dirs.length]!, s));
    }
  });
  return out.data;
}

/**
 * A sticker tile on a cell face that is a sticker. `face.offset` is the solid's surface; the
 * body's face lies `gap` below it, and the tile stands `thickness` above that.
 */
export function stickerTile(face: CellFace, style: PieceStyle): MeshData {
  const out = new Builder();
  const n = normalize(face.normal);
  const origin = mean(face.vertices);
  const u = normalize(sub(face.vertices[0]!, origin));
  const w = cross(n, u);
  const flat = face.vertices.map((p): Vec3 => [dot(sub(p, origin), u), dot(sub(p, origin), w), 0]);

  // Shrink by inset + corner radius: clip by each edge moved inwards.
  let core: Vec3[] = flat;
  const margin = style.inset + style.corner;
  flat.forEach((p, i) => {
    const q = flat[(i + 1) % flat.length]!;
    const outward = normalize([q[1] - p[1], p[0] - q[0], 0]);
    core = clip(core, { normal: outward, offset: dot(outward, p) - margin } satisfies Plane);
  });
  if (core.length < 3 || length(areaVector(core)) < 1e-12) return out.data;

  // A rounded outline at radius r: an arc at each corner of the core, from the outward normal
  // of the edge before to that of the edge after. Every radius gives the same number of points,
  // so the rings of the tile line up.
  const k = style.cornerSegments;
  const directions: Vec3[] = [];
  core.forEach((p, i) => {
    const before = core[(i + core.length - 1) % core.length]!;
    const after = core[(i + 1) % core.length]!;
    const a0 = Math.atan2(-(p[0] - before[0]), p[1] - before[1]);
    let a1 = Math.atan2(-(after[0] - p[0]), after[1] - p[1]);
    if (a1 < a0) a1 += 2 * Math.PI;
    for (let t = 0; t <= k; t++) {
      const a = a0 + ((a1 - a0) * t) / k;
      directions.push([Math.cos(a), Math.sin(a), 0]);
    }
  });
  const cornerOfPoint = core.flatMap((p) => Array.from({ length: k + 1 }, () => p));
  // The rounded outline at radius `r`, lifted `height` along the face normal, in body space.
  const ring = (r: number, height: number) =>
    directions.map((d, i) => {
      const flatPoint = add(cornerOfPoint[i]!, scale(d, r));
      return add(add(origin, add(scale(u, flatPoint[0]), scale(w, flatPoint[1]))), scale(n, height));
    });
  const inPlane = directions.map((d) => normalize(add(scale(u, d[0]), scale(w, d[1]))));

  const top = -style.gap + style.thickness;
  const bottom = -style.gap - style.thickness;
  const lower = ring(style.corner, bottom);
  const upper = ring(style.corner, top - style.bevel);
  const crest = ring(Math.max(style.corner - style.bevel, 0), top);

  // A strip of triangles joining two rings point by point, each ring with its own normals.
  const band = (from: Vec3[], to: Vec3[], normalFrom: (i: number) => Vec3, normalTo: (i: number) => Vec3) => {
    const a = from.map((p, i) => out.vertex(p, normalFrom(i)));
    const b = to.map((p, i) => out.vertex(p, normalTo(i)));
    for (let i = 0; i < a.length; i++) {
      const j = (i + 1) % a.length;
      out.triangle(a[i]!, a[j]!, b[j]!);
      out.triangle(a[i]!, b[j]!, b[i]!);
    }
  };
  band(lower, upper, (i) => inPlane[i]!, (i) => inPlane[i]!);
  band(
    upper,
    crest,
    (i) => normalize(add(scale(inPlane[i]!, 0.8), scale(n, 0.6))),
    (i) => normalize(add(scale(inPlane[i]!, 0.3), scale(n, 0.95))),
  );
  const centre = out.vertex(add(origin, scale(n, top)), n);
  const cap = crest.map((p) => out.vertex(p, n));
  cap.forEach((c, i) => out.triangle(centre, c, cap[(i + 1) % cap.length]!));
  return out.data;
}

/** Appends `b` to `a`. */
export function merge(a: MeshData, b: MeshData): MeshData {
  const base = a.positions.length / 3;
  return {
    positions: [...a.positions, ...b.positions],
    normals: [...a.normals, ...b.normals],
    indices: [...a.indices, ...b.indices.map((i) => i + base)],
  };
}

/**
 * The cell that bridges two fused neighbours (a bandaged puzzle): from the middle of `a` to the
 * middle of `b`, across the cut they share, as wide as both. Meshed like any cell, its body
 * fills the gap between theirs and its stickers join theirs where both have one on the same face,
 * so a fused group looks like one piece. A face of it carries `a`'s sticker where `a` and `b`
 * both have a sticker in that plane. `null` when the two cells share no face.
 */
export function fusedBridge(a: readonly CellFace[], b: readonly CellFace[]): CellFace[] | null {
  const same = (p: Plane, q: Plane) => dot(p.normal, q.normal) > 1 - 1e-6 && Math.abs(p.offset - q.offset) < 1e-6;
  const opposite = (p: Plane, q: Plane) => dot(p.normal, q.normal) < -1 + 1e-6 && Math.abs(p.offset + q.offset) < 1e-6;
  const units = (cell: readonly CellFace[]) => cell.map((f) => ({ face: f, plane: unitPlane(f) }));
  const [ua, ub] = [units(a), units(b)];
  const centre = (cell: readonly CellFace[]) => mean(cell.flatMap((f) => f.vertices));
  // A face whose plane the other cell's touches back, across from it: two centres of a cube
  // fused through an edge touch along a line in such a plane, but are not across it.
  const apart = sub(centre(b), centre(a));
  const shared = ua.find(
    (f) => ub.some((g) => opposite(f.plane, g.plane)) && length(cross(apart, f.plane.normal)) < 1e-6 * length(apart),
  );
  if (!shared) return null;
  const towards = shared.plane.normal;
  const planes: Plane[] = [];
  for (const { plane } of [...ua, ...ub]) {
    // The shared cut, and the two far ends along it, give way to the planes through the middles.
    if (Math.abs(Math.abs(dot(plane.normal, towards)) - 1) < 1e-6) continue;
    if (!planes.some((p) => same(p, plane))) planes.push(plane);
  }
  planes.push({ normal: towards, offset: dot(towards, centre(b)) });
  planes.push({ normal: scale(towards, -1), offset: -dot(towards, centre(a)) });
  return polytope(planes).map(({ plane, polygon }) => {
    const mine = ua.find((f) => f.face.sticker !== undefined && same(f.plane, plane));
    const theirs = ub.find((f) => f.face.sticker !== undefined && same(f.plane, plane));
    const face: CellFace = { normal: plane.normal, offset: plane.offset, vertices: polygon };
    if (mine && theirs) face.sticker = mine.face.sticker;
    return face;
  });
}

/**
 * Every bridge a fused group needs ([`fusedBridge`]), given its pieces' cells: one between each
 * two pieces that share a face, then one between each two of those bridges that face each other.
 * Four pieces fused in a square (a Pocket Cube's big cube) have four bridges that meet round the
 * middle, and their stickers' insets would leave a hole there; the second round fills it. Bridges
 * found twice (the square's middle, from either pair of opposite bridges) are kept once.
 */
export function fusedBridges(cells: readonly (readonly CellFace[])[]): CellFace[][] {
  /** The bridges between each two of `among` that share a face. */
  const between = (among: readonly (readonly CellFace[])[]) =>
    among.flatMap((a, i) =>
      among.slice(i + 1).flatMap((b) => {
        const bridge = fusedBridge(a, b);
        return bridge ? [bridge] : [];
      }),
    );
  const first = between(cells);
  const out = [...first];
  const centre = (cell: readonly CellFace[]) => mean(cell.flatMap((f) => f.vertices));
  for (const bridge of between(first)) {
    const c = centre(bridge);
    if (!out.some((other) => length(sub(centre(other), c)) < 1e-9)) out.push(bridge);
  }
  return out;
}
