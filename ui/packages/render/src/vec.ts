// Small vector helpers on `[x, y, z]` tuples, for the mesh builder. The meshes are made before
// anything touches Three.js, so they can be tested as plain numbers.

import type { Vec3 } from "@twistforge/engine";

export type { Vec3 };

/** `a + b`. */
export const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
/** `a - b`. */
export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
/** `a` scaled by `k`. */
export const scale = (a: Vec3, k: number): Vec3 => [a[0] * k, a[1] * k, a[2] * k];
/** `a · b`. */
export const dot = (a: Vec3, b: Vec3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
/** `a × b`. */
export const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
/** The length of `a`. */
export const length = (a: Vec3): number => Math.hypot(a[0], a[1], a[2]);
/** `a` scaled to length one; the zero vector stays zero rather than becoming `NaN`. */
export const normalize = (a: Vec3): Vec3 => {
  const l = length(a);
  return l === 0 ? [0, 0, 0] : scale(a, 1 / l);
};
/** `a + (b - a) t`. */
export const lerp = (a: Vec3, b: Vec3, t: number): Vec3 => add(a, scale(sub(b, a), t));

/** The mean of some points. */
export function mean(points: readonly Vec3[]): Vec3 {
  const sum = points.reduce<Vec3>((acc, p) => add(acc, p), [0, 0, 0]);
  return scale(sum, 1 / Math.max(points.length, 1));
}

/** Some unit vector perpendicular to `n`. */
export function perpendicular(n: Vec3): Vec3 {
  const other: Vec3 = Math.abs(n[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  return normalize(cross(n, other));
}

/** A plane `normal · p = offset`; inside is `normal · p <= offset`. */
export interface Plane {
  normal: Vec3;
  offset: number;
}

/**
 * The same plane with a unit normal. Planes cross the wire rounded to six decimals, so a normal
 * such as a Megaminx's `(0.850651, 0.447214, 0.276393)` arrives about 3 × 10⁻⁷ too long; built
 * on as it is, each face of a body lands a little off its neighbours and the seams between them
 * fail to weld.
 */
export function unitPlane(plane: Plane): Plane {
  const l = length(plane.normal);
  return { normal: scale(plane.normal, 1 / l), offset: plane.offset / l };
}

/** Points closer than this are one point. Cells are about 0.2 across on a 10×10×10. */
export const EPSILON = 1e-7;

/**
 * The part of a convex polygon inside a plane (Sutherland–Hodgman), as in the engine's own
 * geometry. Here it shapes meshes only: shrinking a cell the engine made, never cutting a solid.
 */
export function clip(polygon: readonly Vec3[], plane: Plane): Vec3[] {
  const out: Vec3[] = [];
  for (let i = 0; i < polygon.length; i++) {
    const a = polygon[i]!;
    const b = polygon[(i + 1) % polygon.length]!;
    const da = dot(plane.normal, a) - plane.offset;
    const db = dot(plane.normal, b) - plane.offset;
    if (da <= EPSILON) out.push(a);
    if (da <= EPSILON !== db <= EPSILON) out.push(lerp(a, b, da / (da - db)));
  }
  // Drop points that coincide, which a clip through a vertex leaves behind.
  return out.filter((p, i) => length(sub(p, out[(i + 1) % out.length]!)) > EPSILON);
}

/** Twice the signed area vector of a polygon: its direction is the polygon's normal. */
export function areaVector(polygon: readonly Vec3[]): Vec3 {
  let sum: Vec3 = [0, 0, 0];
  for (let i = 1; i + 1 < polygon.length; i++) {
    sum = add(sum, cross(sub(polygon[i]!, polygon[0]!), sub(polygon[i + 1]!, polygon[0]!)));
  }
  return sum;
}

/**
 * The convex polytope bounded by `planes`, face by face (each counter-clockwise seen from
 * outside), skipping planes that do not touch it. `size` must exceed the polytope.
 */
export function polytope(planes: readonly Plane[], size = 16): { plane: Plane; polygon: Vec3[] }[] {
  const faces: { plane: Plane; polygon: Vec3[] }[] = [];
  planes.forEach((plane, i) => {
    const u = perpendicular(plane.normal);
    const v = cross(plane.normal, u);
    // On the plane whatever the normal's length (`normal · centre = offset`).
    const centre = scale(plane.normal, plane.offset / dot(plane.normal, plane.normal));
    let polygon: Vec3[] = [
      [1, 1],
      [-1, 1],
      [-1, -1],
      [1, -1],
    ].map(([a, b]) => add(centre, add(scale(u, a! * size), scale(v, b! * size))));
    planes.forEach((other, j) => {
      if (j !== i) polygon = clip(polygon, other);
    });
    if (polygon.length >= 3 && length(areaVector(polygon)) > 1e-10) faces.push({ plane, polygon });
  });
  return faces;
}
