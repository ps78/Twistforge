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
//
// A curved surface arrives as many flat facets of one colour (the Ghost Hedgehog's cylinder). Those
// are one sticker: a second rounded body, the cell pulled in from its cuts and with the corners of
// its outline rounded, of which only the skin over the facets is drawn, lit as one smooth surface.

import type { CellFace, CompiledPuzzle } from "@twistforge/engine";
import {
  add,
  areaVector,
  clip,
  cross,
  dot,
  length,
  lerp,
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

/** A cell narrower than this part of the thinnest layer is a sliver ([`styleSize`]). */
const SLIVER = 1 / 3;

/**
 * The size a puzzle's style is scaled to ([`styleFor`]): the width of its smallest cell. That
 * fails where the outline cuts some pieces to slivers: the Ghost Hedgehog is a 3×3×3 in a
 * cylinder, and its smallest piece is under a quarter as wide as its layers, which would shrink
 * every gap and edge to a hairline. Where the axes are three and square to each other, so that a
 * piece is a box of its layers cut by the outline, and the smallest cell is such a sliver
 * ([`SLIVER`]), the size is the thinnest layer instead. A sliver too thin for that style's
 * rounding gets a sharp-edged body ([`roundedCell`]), and no sticker where none fits.
 */
export function styleSize(puzzle: Pick<CompiledPuzzle, "pieces" | "axes">): number {
  const thin = Math.min(...puzzle.pieces.map((p) => cellWidth(p.cell)));
  const directions = puzzle.axes.map((a) => normalize(a.direction));
  const square = directions.length === 3 && directions.every((d, i) => Math.abs(dot(d, directions[(i + 1) % 3]!)) < 1e-6);
  if (!square) return thin;
  let layer = Infinity;
  puzzle.axes.forEach((axis, a) => {
    for (let l = 0; l <= axis.cuts.length; l++) {
      const [above, below] = [axis.cuts[l - 1], axis.cuts[l]];
      if (above !== undefined && below !== undefined) {
        layer = Math.min(layer, above - below);
        continue;
      }
      // An outer layer is as thick as its pieces reach along the axis.
      const reach = puzzle.pieces
        .filter((p) => p.layers[a] === l)
        .flatMap((p) => p.cell.flatMap((f) => f.vertices.map((v) => dot(v, directions[a]!))));
      if (reach.length > 0) layer = Math.min(layer, Math.max(...reach) - Math.min(...reach));
    }
  });
  return thin < SLIVER * layer ? layer : thin;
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

  /**
   * A spherical triangle of directions around `centre`, subdivided `s` times per side. `lit`
   * gives the three corners other normals to light by (a smooth surface's), blended the same way.
   */
  sphericalTriangle(centre: Vec3, radius: number, a: Vec3, b: Vec3, c: Vec3, s: number, lit?: readonly [Vec3, Vec3, Vec3]): void {
    const index: number[][] = [];
    for (let i = 0; i <= s; i++) {
      index.push([]);
      for (let j = 0; j <= s - i; j++) {
        // The blend of three directions for this point of the triangle.
        const blend = (x: Vec3, y: Vec3, z: Vec3) => normalize(add(add(scale(x, s - i - j), scale(y, i)), scale(z, j)));
        const d = blend(a, b, c);
        index[i]!.push(this.vertex(add(centre, scale(d, radius)), lit ? blend(...lit) : d));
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
  return rounded(faces, radius, radius > 0 ? style.segments : 0);
}

/** A face of a polytope as [`polytope`] gives it. */
type PolytopeFace = { plane: Plane; polygon: Vec3[] };

/**
 * A polytope's faces as rings over shared corners, so edges and vertices can be found. Where four
 * or more faces meet (a Pyraminx's octahedra), planes rounded on the wire no longer meet in one
 * point but in a few, a fraction of a micron apart: they are welded into one corner, and the face
 * rings lose the repeats and slivers that leaves.
 */
function welded(faces: readonly PolytopeFace[]): { corners: Vec3[]; rings: number[][]; planes: Plane[] } {
  const corners: Vec3[] = [];
  // The index of the welded corner at `p`, added if it is new.
  const cornerOf = (p: Vec3) => {
    const found = corners.findIndex((q) => length(sub(p, q)) < WELD);
    if (found >= 0) return found;
    corners.push(p);
    return corners.length - 1;
  };
  const rings: number[][] = [];
  const planes: Plane[] = [];
  for (const f of faces) {
    const ring = f.polygon.map(cornerOf).filter((c, k, all) => c !== all[(k + 1) % all.length]);
    if (new Set(ring).size < 3) continue;
    rings.push(ring);
    planes.push(f.plane);
  }
  return { corners, rings, planes };
}

/**
 * Which part of a rounded polytope is drawn, and how it is lit: a curved sticker is the skin over
 * some faces of a body whose other faces lie hidden inside the piece.
 */
interface Skin {
  /** Whether a face is drawn. An edge or a corner is drawn where a drawn face meets it. */
  shown(plane: Plane): boolean;
  /** The normal to light a drawn face by at a point on it. */
  shade(plane: Plane, at: Vec3): Vec3;
  /** How far an undrawn face is drawn all the same, below the rounded edge of a drawn one. */
  skirt: number;
}

/**
 * A convex polytope grown by a ball of `radius`: its faces pushed out, a strip of `s` segments
 * along each edge, a spherical patch at each corner. With a `skin`, only that part of it.
 */
function rounded(faces: readonly PolytopeFace[], radius: number, s: number, skin?: Skin): MeshData {
  const out = new Builder();
  const { corners, rings, planes } = welded(faces);
  const normals = planes.map((p) => p.normal);
  const shown = planes.map((p) => !skin || skin.shown(p));
  // The normal that lights face `f` at corner `c`: its own, or the skin's smooth one.
  const lit = (f: number, c: number): Vec3 =>
    skin && shown[f] ? skin.shade(planes[f]!, add(corners[c]!, scale(normals[f]!, radius))) : normals[f]!;

  // Flat faces, pushed out by the radius, on the welded corners so the strips meet them exactly.
  rings.forEach((ring, i) => {
    if (!shown[i]) return;
    const n = normals[i]!;
    const ids = ring.map((c) => out.vertex(add(corners[c]!, scale(n, radius)), lit(i, c)));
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
      if (g === undefined || g < f || (!shown[f] && !shown[g])) return;
      const ends = [a, b] as const;
      const rows: [number, number][] = [];
      // A row of the skirt: the undrawn face `wall`, a little way down from the drawn face `top`.
      const skirt = (wall: number, top: number) => {
        const [nw, nt] = [normals[wall]!, normals[top]!];
        const down = normalize(sub(scale(nw, dot(nt, nw)), nt));
        // The skirt's point below corner `c`.
        const at = (c: number) => add(add(corners[c]!, scale(nw, radius)), scale(down, skin!.skirt));
        rows.push([out.vertex(at(a), nw), out.vertex(at(b), nw)]);
      };
      if (!shown[f]) skirt(f, g);
      for (let t = 0; t <= s; t++) {
        const d = normalize(add(scale(normals[f]!, s - t), scale(normals[g]!, t)));
        const row = ends.map((c) => {
          const n = skin ? normalize(add(scale(lit(f, c), s - t), scale(lit(g, c), t))) : d;
          return out.vertex(add(corners[c]!, scale(d, radius)), n);
        });
        rows.push([row[0]!, row[1]!]);
      }
      if (!shown[g]) skirt(g, f);
      for (let r = 1; r < rows.length; r++) {
        const [previous, pair] = [rows[r - 1]!, rows[r]!];
        out.triangle(previous[0], previous[1], pair[1]);
        out.triangle(previous[0], pair[1], pair[0]);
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
    if (!around.some((g) => shown[g])) return;
    const dirs = around.map((g) => normals[g]!);
    const lights = around.map((g) => lit(g, v));
    if (dirs.length === 3) {
      out.sphericalTriangle(corner, radius, dirs[0]!, dirs[1]!, dirs[2]!, s, skin && [lights[0]!, lights[1]!, lights[2]!]);
    } else if (dirs.length > 3) {
      // The middle of some directions.
      const middle = (all: Vec3[]) => normalize(all.reduce<Vec3>((acc, d) => add(acc, d), [0, 0, 0]));
      const [centre, light] = [middle(dirs), middle(lights)];
      dirs.forEach((d, k) => {
        const j = (k + 1) % dirs.length;
        out.sphericalTriangle(corner, radius, centre, d, dirs[j]!, s, skin && [light, lights[k]!, lights[j]!]);
      });
    }
  });
  return out.data;
}

/**
 * Two stickers of a cell are facets of one curved surface when they have one colour, share an
 * edge and their normals are closer than this (their dot product; about 25°). A cube's stickers
 * of one colour on one piece (Mirror Blocks) meet square, and stay apart.
 */
const SMOOTH = 0.9;

/**
 * A cell's stickers as surfaces: each a list of its faces' indices, one face for a flat sticker,
 * several for the facets of one curved surface ([`SMOOTH`]), which [`curvedTile`] draws as one
 * sticker.
 */
export function surfaces(cell: readonly CellFace[], colourOf: (sticker: number) => unknown): number[][] {
  /** Whether two points are one, at a micron. */
  const same = (a: Vec3, b: Vec3) => length(sub(a, b)) < 1e-6;
  /** Whether faces `f` and `g` are facets of one surface. */
  const joined = (f: number, g: number) => {
    const [a, b] = [cell[f]!, cell[g]!];
    if (colourOf(a.sticker!) !== colourOf(b.sticker!)) return false;
    if (dot(normalize(a.normal), normalize(b.normal)) < SMOOTH) return false;
    return a.vertices.some((p, i) => {
      const q = a.vertices[(i + 1) % a.vertices.length]!;
      return b.vertices.some((c, j) => same(c, q) && same(b.vertices[(j + 1) % b.vertices.length]!, p));
    });
  };
  const out: number[][] = [];
  const seen = new Set<number>();
  cell.forEach((face, start) => {
    if (face.sticker === undefined || seen.has(start)) return;
    const group = [start];
    seen.add(start);
    for (let k = 0; k < group.length; k++) {
      cell.forEach((other, g) => {
        if (other.sticker === undefined || seen.has(g) || !joined(group[k]!, g)) return;
        seen.add(g);
        group.push(g);
      });
    }
    out.push(group.sort((x, y) => x - y));
  });
  return out;
}

/**
 * One sticker over the facets `group` of a cell ([`surfaces`]): a curved surface. Where a flat
 * sticker is a polygon inset and rounded in its plane, this is a body: the cell with the facets
 * raised to the sticker's top and every other face pulled in by the inset, the corners of that
 * outline rounded by planes laid round them, then all of it rounded by the bevel. Only the skin
 * over the facets is drawn, with a skirt down into the piece, and it is lit as one smooth
 * surface ([`smoothShade`]). Empty when the insets swallow the surface.
 */
export function curvedTile(cell: readonly CellFace[], group: readonly number[], style: PieceStyle): MeshData {
  const planes = cell.map(unitPlane);
  const bevel = style.bevel;
  const tops = group.map((f): Plane => ({ normal: planes[f]!.normal, offset: planes[f]!.offset - style.gap + style.thickness }));
  const walls = planes
    .filter((_, f) => !group.includes(f))
    .map((p): Plane => ({ normal: p.normal, offset: p.offset - style.inset }));
  const isTop = new Set<Plane>(tops);

  // The corners of the outline: two walls that meet in an edge reaching the surface.
  const plain = welded(polytope([...tops, ...walls]));
  const onTop = new Set(plain.rings.flatMap((ring, f) => (isTop.has(plain.planes[f]!) ? ring : [])));
  const faceOfEdge = new Map<string, number>();
  plain.rings.forEach((ring, f) => ring.forEach((a, k) => faceOfEdge.set(`${a},${ring[(k + 1) % ring.length]}`, f)));
  const pairs: [Plane, Plane][] = [];
  plain.rings.forEach((ring, f) =>
    ring.forEach((a, k) => {
      const b = ring[(k + 1) % ring.length]!;
      const g = faceOfEdge.get(`${b},${a}`);
      if (g === undefined || g < f || isTop.has(plain.planes[f]!) || isTop.has(plain.planes[g]!)) return;
      if (onTop.has(a) || onTop.has(b)) pairs.push([plain.planes[f]!, plain.planes[g]!]);
    }),
  );

  // Rounded by `corner`: planes between the two walls, touching the cylinder of that radius that
  // touches both. A corner too large for a small surface is halved until some of it is left.
  const k = style.cornerSegments;
  // A plane moved in by the bevel, which the rounding grows back.
  const shrunk = (p: Plane): Plane => ({ normal: p.normal, offset: p.offset - bevel });
  for (const corner of [style.corner, style.corner / 2, style.corner / 4, 0]) {
    const round = pairs.flatMap(([p, q]) =>
      Array.from({ length: corner > 0 ? k - 1 : 0 }, (_, i): Plane => {
        const t = (i + 1) / k;
        const n = add(scale(p.normal, 1 - t), scale(q.normal, t));
        const offset = ((1 - t) * (p.offset - corner) + t * (q.offset - corner)) / length(n) + corner;
        return { normal: normalize(n), offset };
      }),
    );
    const top = tops.map(shrunk);
    const faces = polytope([...top, ...walls.map(shrunk), ...round.map(shrunk)]);
    const drawn = new Set<Plane>(top);
    if (faces.some((f) => drawn.has(f.plane))) {
      return rounded(faces, bevel, 2, { shown: (p) => drawn.has(p), shade: smoothShade(top), skirt: 2 * style.thickness });
    }
  }
  return { positions: [], normals: [], indices: [] };
}

/**
 * The normals to light the facets `tops` of one curved surface by, so that it reads as smooth
 * ([`Skin.shade`]). Two facets that meet in a fold share the mean of their normals there. Across
 * a facet between two folds the normal runs from one mean to the other; across a facet with one
 * fold (the surface ends inside it, at a cut) it runs on at the same rate, taking the facet to be
 * as wide as the others.
 */
function smoothShade(tops: readonly Plane[]): (plane: Plane, at: Vec3) => Vec3 {
  /** A fold of a facet: the mean normal there, and how far inside the facet a point is from it. */
  type Fold = { mean: Vec3; depth: (p: Vec3) => number };
  const folds = new Map<Plane, Fold[]>();
  const drawn = polytope([...tops]).filter((f) => tops.includes(f.plane));
  for (const { plane, polygon } of drawn) {
    const list: Fold[] = [];
    for (const other of tops) {
      if (other === plane || dot(other.normal, plane.normal) < SMOOTH) continue;
      // Along the fold both planes hold; a corner of the facet on the other's plane lies on it.
      const on = polygon.find((p) => Math.abs(dot(other.normal, p) - other.offset) < 1e-6);
      if (!on) continue;
      // In the facet's plane, square to the fold, pointing out across it.
      const out = normalize(sub(other.normal, scale(plane.normal, dot(other.normal, plane.normal))));
      list.push({ mean: normalize(add(plane.normal, other.normal)), depth: (p) => dot(sub(on, p), out) });
    }
    folds.set(plane, list);
  }
  // The width of a facet: the distance between the two folds of one that has two.
  let width = 0;
  for (const { plane, polygon } of drawn) {
    const list = folds.get(plane)!;
    if (list.length >= 2) width = Math.max(width, ...polygon.map((p) => list[0]!.depth(p) + list[1]!.depth(p)));
  }
  return (plane, at) => {
    const list = folds.get(plane) ?? [];
    if (list.length === 0) return plane.normal;
    if (list.length === 1) {
      const half = width > 0 ? width / 2 : Infinity;
      return normalize(lerp(list[0]!.mean, plane.normal, list[0]!.depth(at) / half));
    }
    const [a, b] = [Math.max(list[0]!.depth(at), 0), Math.max(list[1]!.depth(at), 0)];
    return normalize(lerp(list[0]!.mean, list[1]!.mean, a + b > 0 ? a / (a + b) : 0.5));
  };
}

/**
 * A sticker tile on a cell face that is a sticker. `face.offset` is the solid's surface; the
 * body's face lies `gap` below it, and the tile stands `thickness` above that. On a face too
 * small for the style's corners they are halved, twice at most, before the sticker is left out.
 */
export function stickerTile(face: CellFace, style: PieceStyle): MeshData {
  for (const corner of [style.corner, style.corner / 2, style.corner / 4]) {
    const tile = flatTile(face, { ...style, corner, bevel: Math.min(style.bevel, corner) });
    if (tile.indices.length > 0) return tile;
  }
  return { positions: [], normals: [], indices: [] };
}

/** [`stickerTile`] with the style's corner as it is: empty when the insets swallow the face. */
function flatTile(face: CellFace, style: PieceStyle): MeshData {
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
