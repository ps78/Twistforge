// The puzzle picker's icons: one small line drawing per family, so the picker fits one row.
//
// Each icon is a picture, not the puzzle: a convex solid (or two, for a cuboid with a layer
// turned), its cut lines, and one turning layer tinted, so a face-turning and a vertex-turning
// octahedron look different at a glance. They are drawn here from a few vertices and planes
// rather than from the compiled puzzle, because the picker shows every family before any is
// compiled; nothing in play reads them (see docs/decisions.md, 2026-11-08, "Puzzle icons").

import type { PuzzleSpec } from "@twistforge/engine";

/** A point or direction, `[x, y, z]`. */
type Vec = readonly [number, number, number];
/** A plane `n · p = d`, with `n` of unit length. */
interface Plane {
  n: Vec;
  d: number;
}
/** A convex solid: its corners, its outward face directions, where it is cut, and the tinted layer. */
interface Body {
  vertices: readonly Vec[];
  normals: readonly Vec[];
  cuts: readonly Plane[];
  /**
   * The layers that may be tinted, each the part of the solid with `n · p >= d`. The one facing
   * the viewer most from above is, so the icon need not say which one by hand.
   */
  tints: readonly Plane[];
}
/** How an icon is drawn: its bodies back to front, and the view (turn about y, then tilt about x). */
interface Drawing {
  bodies: readonly Body[];
  yaw: number;
  pitch: number;
}

/** `a · b`. */
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
/** `a - b`. */
const sub = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
/** `a × b`. */
const cross = (a: Vec, b: Vec): Vec => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
/** `a` scaled by `s`. */
const scale = (a: Vec, s: number): Vec => [a[0] * s, a[1] * s, a[2] * s];
/** `a` scaled to length one. */
const unit = (a: Vec) => scale(a, 1 / Math.hypot(...a));
/** The point a fraction `t` of the way from `a` to `b`. */
const mix = (a: Vec, b: Vec, t: number): Vec => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

/** Every sign choice of a point's non-zero coordinates. */
function signs(p: Vec): Vec[] {
  let out: Vec[] = [p];
  for (let i = 0; i < 3; i++) {
    if (p[i] === 0) continue;
    out = out.flatMap((q) => {
      const r = [...q] as [number, number, number];
      r[i] = -r[i]!;
      return [q, r];
    });
  }
  return out;
}
/** A point and its two cyclic shifts of coordinates, each with every sign. */
const cyclic = (p: Vec): Vec[] => [p, [p[2], p[0], p[1]] as Vec, [p[1], p[2], p[0]] as Vec].flatMap(signs);

const PHI = (1 + Math.sqrt(5)) / 2;
/** Standing on a face, a corner up and one in front, as a Pyraminx is usually shown. */
const TETRA: Vec[] = [
  [0, 3, 0],
  [0, -1, 2 * Math.SQRT2],
  [Math.sqrt(6), -1, -Math.SQRT2],
  [-Math.sqrt(6), -1, -Math.SQRT2],
];
const CUBE = signs([1, 1, 1]);
const OCTA = cyclic([1, 0, 0]);
const ICOSA = cyclic([0, 1, PHI]);
const DODECA = [...CUBE, ...cyclic([0, 1 / PHI, PHI])];

/**
 * A convex solid's outward face directions, found from its corners: every plane through three
 * corners with all the others behind it. Solids here are centred on the origin.
 */
function faceNormals(vertices: readonly Vec[]): Vec[] {
  const found: Vec[] = [];
  vertices.forEach((a, i) =>
    vertices.slice(i + 1).forEach((b, j) =>
      vertices.slice(i + j + 2).forEach((c) => {
        let n = cross(sub(b, a), sub(c, a));
        if (Math.hypot(...n) < 1e-9) return;
        n = unit(dot(n, a) < 0 ? scale(n, -1) : n);
        const d = dot(n, a);
        if (vertices.every((v) => dot(v, n) <= d + 1e-6) && !found.some((m) => dot(m, n) > 1 - 1e-6)) found.push(n);
      }),
    ),
  );
  return found;
}

const SOLIDS = {
  tetra: { vertices: TETRA, normals: faceNormals(TETRA) },
  cube: { vertices: CUBE, normals: faceNormals(CUBE) },
  octa: { vertices: OCTA, normals: faceNormals(OCTA) },
  icosa: { vertices: ICOSA, normals: faceNormals(ICOSA) },
  dodeca: { vertices: DODECA, normals: faceNormals(DODECA) },
};

/**
 * Planes across each direction in `axes`, at the given fractions of the way in from the solid's
 * outside along it (0 is its surface, 1 its far side).
 */
function planes(vertices: readonly Vec[], axes: readonly Vec[], at: readonly number[]): Plane[] {
  return axes.flatMap((a) => {
    const n = unit(a);
    const ds = vertices.map((v) => dot(v, n));
    const hi = Math.max(...ds);
    const lo = Math.min(...ds);
    return at.map((t) => ({ n, d: hi - t * (hi - lo) }));
  });
}

/** A solid cut across `axes` at `at`, with the layer down to `at[tint]` along one of them tinted. */
function cutBody(solid: keyof typeof SOLIDS, axes: readonly Vec[], at: readonly number[], tint = 0): Body {
  const { vertices, normals } = SOLIDS[solid];
  return { vertices, normals, cuts: planes(vertices, axes, at), tints: planes(vertices, axes, [at[tint]!]) };
}

/** `n` equal layers: cuts at 1/n, 2/n, … */
const even = (n: number) => Array.from({ length: n - 1 }, (_, k) => (k + 1) / n);

/** A box from `lo` to `hi`, cut into whole units, turned `turn` about y. */
function box(lo: Vec, hi: Vec, turn: number, tinted: boolean): Body {
  const c = Math.cos(turn);
  const s = Math.sin(turn);
  // The box's turn about y.
  const r = (p: Vec): Vec => [c * p[0] + s * p[2], p[1], -s * p[0] + c * p[2]];
  const vertices = signs([1, 1, 1]).map((p) =>
    r([p[0] < 0 ? lo[0] : hi[0], p[1] < 0 ? lo[1] : hi[1], p[2] < 0 ? lo[2] : hi[2]]),
  );
  const cuts: Plane[] = [];
  for (let i = 0; i < 3; i++) {
    const axis: [number, number, number] = [0, 0, 0];
    axis[i] = 1;
    const n = r(axis);
    for (let x = Math.floor(lo[i]!) + 1; x < hi[i]!; x++) {
      const p: [number, number, number] = [0, 0, 0];
      p[i] = x;
      cuts.push({ n, d: dot(r(p), n) });
    }
  }
  return { vertices, normals: OCTA.map(r), cuts, tints: tinted ? [{ n: [0, 1, 0], d: lo[1] - 1 }] : [] };
}

/** A block of pieces fused together: a box with no cuts inside it. */
const block = (lo: Vec, hi: Vec, tinted = false): Body => ({ ...box(lo, hi, 0, tinted), cuts: [] });

/**
 * A bandaged 3×3×3 seen from above: the two lower layers cut as usual, the top layer in fused
 * blocks of two around one free corner, which is tinted. Blocks are listed back to front.
 */
function bandagedBodies(yaw: number): Body[] {
  const top = [
    block([0, 2, 2], [1, 3, 3], true),
    block([1, 2, 2], [3, 3, 3]),
    block([0, 2, 0], [1, 3, 2]),
    block([1, 2, 0], [3, 3, 1]),
    block([1, 2, 1], [3, 3, 2]),
  ];
  // How near a block's middle is to the viewer, who looks from z after turning `yaw` about y.
  const near = (b: Body) => {
    const m = b.vertices.reduce((a, v) => [a[0] + v[0], a[1] + v[1], a[2] + v[2]] as Vec, [0, 0, 0] as Vec);
    return -Math.sin(yaw) * m[0] + Math.cos(yaw) * m[2];
  };
  return [box([0, 0, 0], [3, 2, 3], 0, false), ...top.sort((a, b) => near(a) - near(b))];
}

/**
 * Meffert's Pocket Cube seen from above: a 2×2×2 of big cubes, side 2, whose top corner nearest
 * the viewer is eight small cubes, which are tinted. The bottom half is one body cut in four;
 * the top blocks are listed back to front.
 */
function pocketBodies(yaw: number): Body[] {
  const bottom: Body = {
    ...block([0, 0, 0], [4, 2, 4]),
    cuts: [
      { n: [1, 0, 0], d: 2 },
      { n: [0, 0, 1], d: 2 },
    ],
  };
  const top = [block([0, 2, 0], [2, 4, 2]), block([2, 2, 0], [4, 4, 2]), block([2, 2, 2], [4, 4, 4]), box([0, 2, 2], [2, 4, 4], 0, true)];
  // How near a block's middle is to the viewer, who looks from z after turning `yaw` about y.
  const near = (b: Body) => {
    const m = b.vertices.reduce((a, v) => [a[0] + v[0], a[1] + v[1], a[2] + v[2]] as Vec, [0, 0, 0] as Vec);
    return -Math.sin(yaw) * m[0] + Math.cos(yaw) * m[2];
  };
  return [bottom, ...top.sort((a, b) => near(a) - near(b))];
}

/**
 * The Square-2 seen from above: three layers of a cube, the top and bottom cut like a pie into
 * twelve wedges through the centre, the middle cut once by the slice; the top layer tinted.
 */
function squareBodies(): Body[] {
  // The planes through the vertical axis that the wedges lie between, the slice's first.
  const radial: Plane[] = Array.from({ length: 6 }, (_, k) => {
    const a = (15 + 30 * k) * (Math.PI / 180);
    return { n: [Math.cos(a), 0, Math.sin(a)] as Vec, d: 0 };
  });
  // A layer of the cube from height `lo` to `hi`, cut by `cuts`.
  const layer = (lo: number, hi: number, cuts: readonly Plane[], tinted: boolean): Body => ({
    vertices: signs([1, 1, 1]).map((p) => [p[0], p[1] < 0 ? lo : hi, p[2]] as Vec),
    normals: OCTA,
    cuts,
    tints: tinted ? [{ n: [0, 1, 0], d: lo }] : [],
  });
  return [layer(-1, -1 / 3, radial, false), layer(-1 / 3, 1 / 3, radial.slice(0, 1), false), layer(1 / 3, 1, radial, true)];
}

/**
 * The Ghost Hedgehog: a cylinder as high as it is across, cut by a 3×3×3's planes, tilted and
 * rolled in it as the engine has them; the top layer of the free axis tinted.
 */
function ghostBodies(): Body[] {
  // The two end rings, sixteen corners each.
  const vertices: Vec[] = [-1, 1].flatMap((y) =>
    Array.from({ length: 16 }, (_, k) => {
      const a = (2 * Math.PI * k) / 16;
      return [Math.cos(a), y, Math.sin(a)] as Vec;
    }),
  );
  // The engine's axes: z dips to the front by GHOST_TILT (25°), then y and x are rolled about it
  // by GHOST_ROLL (48°), y to the top left and x to the top right. The free axis y first.
  const [t, r] = [(25 * Math.PI) / 180, (48 * Math.PI) / 180];
  const level: Vec = [1, 0, 0];
  const steep: Vec = [0, Math.cos(t), Math.sin(t)];
  const mix = (a: number, b: number): Vec => [
    a * level[0] + b * steep[0],
    a * level[1] + b * steep[1],
    a * level[2] + b * steep[2],
  ];
  const axes = [mix(-Math.sin(r), Math.cos(r)), mix(Math.cos(r), Math.sin(r)), [0, -Math.sin(t), Math.cos(t)] as Vec];
  return [
    {
      vertices,
      normals: faceNormals(vertices),
      cuts: axes.flatMap((n) => [-1 / 3, 1 / 3].map((d) => ({ n, d }))),
      tints: [{ n: axes[0]!, d: 1 / 3 }],
    },
  ];
}

/** A puzzle family, by its wire name. */
type Family = PuzzleSpec["family"];
/** The three axes of a cube, up first. */
const AXES: Vec[] = [
  [0, 1, 0],
  [1, 0, 0],
  [0, 0, 1],
];
/** Each family's icon: the solid, its cuts, the layer that may be tinted, and the view. */
const DRAWINGS: Record<Family, Drawing> = {
  // A 3×3×3.
  cube: { bodies: [cutBody("cube", AXES, even(3))], yaw: 0.62, pitch: 0.5 },
  // The tetrahedron in three layers towards each corner, the layer round one corner tinted.
  pyraminx: { bodies: [cutBody("tetra", TETRA, even(3), 1)], yaw: 0.12, pitch: 0.3 },
  // A dodecahedron with each face's layer cut shallow: the star on every face.
  megaminx: { bodies: [cutBody("dodeca", SOLIDS.dodeca.normals, [0.22])], yaw: 0.25, pitch: 0.45 },
  // The FTO: three layers between opposite faces.
  faceOctahedron: { bodies: [cutBody("octa", SOLIDS.octa.normals, even(3))], yaw: 0.35, pitch: 0.45 },
  // Trajber's: a 3×3×3's cuts on an octahedron, so its layers turn about the corners.
  vertexOctahedron: { bodies: [cutBody("octa", AXES, even(3))], yaw: 0.62, pitch: 0.5 },
  // Shallow layers under each face.
  faceIcosahedron: { bodies: [cutBody("icosa", SOLIDS.icosa.normals, [0.17])], yaw: 0.2, pitch: 0.4 },
  // A Megaminx's mechanism inside an icosahedron: a layer round each corner.
  vertexIcosahedron: { bodies: [cutBody("icosa", ICOSA, [0.22])], yaw: 0.2, pitch: 0.4 },
  // A 2×3×4 with its top layer part of the way through a turn.
  cuboid: {
    bodies: [box([-1, -2, -1.5], [1, 1, 1.5], 0, false), box([-1, 1, -1.5], [1, 2, 1.5], 0.42, true)],
    yaw: 0.62,
    pitch: 0.42,
  },
  // The 3×3×9: a cube's outline in nine thin layers from top to bottom, the top one tinted.
  cubeShaped: {
    bodies: [
      {
        ...SOLIDS.cube,
        cuts: [...planes(CUBE, AXES.slice(1), even(3)), ...planes(CUBE, AXES.slice(0, 1), even(9))],
        tints: planes(CUBE, AXES.slice(0, 1), [1 / 9]),
      },
    ],
    yaw: 0.62,
    pitch: 0.5,
  },
  // A 3×3×3 whose top layer is fused into blocks of two round one free corner.
  bandaged: { bodies: bandagedBodies(0.62), yaw: 0.62, pitch: 0.5 },
  // The Skewb: a cube cut through its centre across four of its corner axes, one half tinted.
  skewb: { bodies: [cutBody("cube", CUBE.slice(0, 4), [0.5])], yaw: 0.62, pitch: 0.5 },
  // Mirror Blocks: a 3×3×3's cuts moved off the middle by a different amount along each axis,
  // as the engine's layers put them (the thick U layer tinted).
  mirror: {
    bodies: [
      {
        ...SOLIDS.cube,
        cuts: [
          // Of 57 mm, from the thick end: U 29 then the 19 mm centre, R 26, F 21.
          ...planes(CUBE, AXES.slice(0, 1), [29 / 57, 48 / 57]),
          ...planes(CUBE, AXES.slice(1, 2), [26 / 57, 45 / 57]),
          ...planes(CUBE, AXES.slice(2, 3), [21 / 57, 40 / 57]),
        ],
        tints: planes(CUBE, AXES.slice(0, 1), [29 / 57]),
      },
    ],
    yaw: 0.62,
    pitch: 0.5,
  },
  // The Pocket Cube: a 2×2×2 of big cubes with one top corner made of eight small ones.
  pocket: { bodies: pocketBodies(0.62), yaw: 0.62, pitch: 0.5 },
  // The Square-2: twelve wedges on top and below, the middle in two halves.
  square: { bodies: squareBodies(), yaw: 0.62, pitch: 0.6 },
  // The Ghost Hedgehog: a cylinder cut by a tilted 3×3×3.
  ghost: { bodies: ghostBodies(), yaw: 0.62, pitch: 0.45 },
};

/** The corners of the face of `vertices` facing `n`, in order round it. */
function face(vertices: readonly Vec[], n: Vec): Vec[] {
  const top = Math.max(...vertices.map((v) => dot(v, n)));
  const on = vertices.filter((v) => dot(v, n) > top - 1e-6);
  const centre = scale(on.reduce((a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]], [0, 0, 0] as Vec), 1 / on.length);
  const u = unit(sub(on[0]!, centre));
  const w = cross(n, u);
  // A corner's angle round the face's centre, to sort the corners by.
  const angle = (v: Vec) => Math.atan2(dot(sub(v, centre), w), dot(sub(v, centre), u));
  return [...on].sort((a, b) => angle(a) - angle(b));
}

/** The part of a convex polygon with `n · p >= d`. */
function clip(polygon: readonly Vec[], { n, d }: Plane): Vec[] {
  const out: Vec[] = [];
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]!;
    const da = dot(a, n) - d;
    const db = dot(b, n) - d;
    if (da >= 0) out.push(a);
    if (da >= 0 !== db >= 0) out.push(mix(a, b, da / (da - db)));
  });
  return out;
}

/** Where a plane crosses a convex polygon: a segment, or nothing. */
function crossing(polygon: readonly Vec[], { n, d }: Plane): [Vec, Vec] | null {
  const points: Vec[] = [];
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]!;
    const da = dot(a, n) - d;
    const db = dot(b, n) - d;
    if (da > 1e-9 !== db > 1e-9) points.push(mix(a, b, da / (da - db)));
  });
  return points.length === 2 ? [points[0]!, points[1]!] : null;
}

/** Where the light comes from, in view space: above, left, in front. */
const LIGHT = unit([-0.45, 0.8, 0.55]);
const VIEW_BOX = 32;
const MARGIN = 1.5;

/** One solid of an icon as SVG path data, ready to draw. */
export interface Shape {
  /** Filled faces with their shade, the tinted layer, the cut lines and the outlines. */
  faces: { d: string; shade: number }[];
  layers: string[];
  cuts: string;
  outlines: string;
}

/** An icon's paths, in the 32×32 box. */
function draw({ bodies, yaw, pitch }: Drawing): Shape[] {
  // Into view space: turned `yaw` about y, then tilted `pitch` about x; z points at the viewer.
  const view = (p: Vec): Vec => {
    const x = Math.cos(yaw) * p[0] + Math.sin(yaw) * p[2];
    const z = -Math.sin(yaw) * p[0] + Math.cos(yaw) * p[2];
    return [x, Math.cos(pitch) * p[1] - Math.sin(pitch) * z, Math.sin(pitch) * p[1] + Math.cos(pitch) * z];
  };
  const seen = bodies.map((b) =>
    b.normals
      .filter((n) => view(n)[2] > 1e-6)
      .map((n) => ({ n, polygon: face(b.vertices, n) })),
  );
  // Fit what is seen into the box, centred.
  const points = seen.flat().flatMap((f) => f.polygon.map(view));
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => -p[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const k = (VIEW_BOX - 2 * MARGIN) / Math.max(x1 - x0, y1 - y0);
  const ox = VIEW_BOX / 2 - ((x0 + x1) / 2) * k;
  const oy = VIEW_BOX / 2 - ((y0 + y1) / 2) * k;
  // A point's coordinates in the box, as path data.
  const at = (p: Vec) => {
    const q = view(p);
    return `${(ox + q[0] * k).toFixed(2)} ${(oy - q[1] * k).toFixed(2)}`;
  };
  // A closed polygon as path data.
  const path = (polygon: readonly Vec[]) => `M${polygon.map(at).join("L")}Z`;

  // The tinted layer faces the viewer, from a little above.
  const towards: Vec = [0, 0.55, 0.83];
  return bodies.map((b, i) => {
    const faces = seen[i]!;
    const layer = b.tints.reduce<Plane | undefined>(
      (best, p) => (!best || dot(view(p.n), towards) > dot(view(best.n), towards) + 1e-9 ? p : best),
      undefined,
    );
    return {
      faces: faces.map((f) => ({ d: path(f.polygon), shade: Math.max(0, dot(view(f.n), LIGHT)) })),
      layers: layer ? faces.map((f) => clip(f.polygon, layer)).filter((p) => p.length >= 3).map(path) : [],
      cuts: faces
        .flatMap((f) => b.cuts.map((c) => crossing(f.polygon, c)))
        .filter((s) => s !== null)
        .map(([a, c]) => `M${at(a)}L${at(c)}`)
        .join(""),
      outlines: faces.map((f) => path(f.polygon)).join(""),
    };
  });
}

/** The icons drawn so far, by family. */
const drawn = new Map<Family, Shape[]>();

/** A family's icon as paths, each solid back to front; drawn once, then kept. */
export function iconShapes(family: Family): readonly Shape[] {
  let shapes = drawn.get(family);
  if (!shapes) {
    shapes = draw(DRAWINGS[family]);
    drawn.set(family, shapes);
  }
  return shapes;
}

/** A family's icon. It takes the text colour; the tinted layer takes `--icon-layer`. */
export function PuzzleIcon({ family }: { family: Family }) {
  const shapes = iconShapes(family);
  return (
    <svg className="puzzle-icon" viewBox={`0 0 ${VIEW_BOX} ${VIEW_BOX}`} aria-hidden="true" focusable="false">
      {shapes.map((s, i) => (
        <g key={i}>
          {s.faces.map((f, j) => (
            <path key={j} d={f.d} fill="currentColor" fillOpacity={0.1 + 0.3 * f.shade} />
          ))}
          {s.layers.map((d, j) => (
            <path key={j} d={d} className="layer" />
          ))}
          <path d={s.cuts} className="cut" />
          <path d={s.outlines} className="outline" />
        </g>
      ))}
    </svg>
  );
}
