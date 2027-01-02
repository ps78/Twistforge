// Pictures of a cube made in code, for the tests of automatic capture: the cube held at any angle
// in front of a cluttered background, in uneven light, with fingers over its edges, a glint,
// noise and blur. Each picture comes from a real state, so what should be read is known.
//
// It stands in for a camera, and only so far: real scans (`fixtures/`) have the last word.

import type { CompiledPuzzle } from "@twistforge/engine";
import type { Pixels } from "./capture";
import type { Rgb } from "./classify";
import type { Point } from "./net";

/** A 3×3 matrix by rows: how the cube is turned. */
export type Matrix = [number, number, number, number, number, number, number, number, number];

/** What the picture is to show. */
export interface Scene {
  /** How the cube is turned. */
  turn: Matrix;
  /** The cube's middle on the picture, as shares of its width and height. */
  at?: Point;
  /** How much of the picture's shorter side the cube's edge spans. */
  size?: number;
  /** The gap between stickers, as a share of a cell. */
  gap?: number;
  /** The colour of the cube's body. */
  body?: Rgb;
  /** What the light does to red, green and blue. */
  light?: [number, number, number];
  /** How far each pixel strays. */
  noise?: number;
  /** Where fingers hold the cube, over its edges: left and right, above and below, or nowhere. */
  fingers?: "sides" | "ends" | null;
  /** Whether a lamp glints on the middle of the picture. */
  glint?: boolean;
  seed?: number;
}

/** A small seeded random source. */
export function randomOf(seed: number) {
  let s = (seed * 2654435761) >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 2 ** 32;
  };
}

/** The turn by `yaw` about the upright axis, then `pitch` about the one across, then `roll` in the picture (degrees). */
export function turned(yaw: number, pitch: number, roll: number): Matrix {
  const [a, b, c] = [yaw, pitch, roll].map((d) => (d * Math.PI) / 180) as [number, number, number];
  const y: Matrix = [Math.cos(a), 0, Math.sin(a), 0, 1, 0, -Math.sin(a), 0, Math.cos(a)];
  const x: Matrix = [1, 0, 0, 0, Math.cos(b), -Math.sin(b), 0, Math.sin(b), Math.cos(b)];
  const z: Matrix = [Math.cos(c), -Math.sin(c), 0, Math.sin(c), Math.cos(c), 0, 0, 0, 1];
  return times(z, times(x, y));
}

/** The matrix product `a b`. */
export function times(a: Matrix, b: Matrix): Matrix {
  return [...Array(9).keys()].map((i) => {
    const [r, c] = [Math.floor(i / 3), i % 3];
    return a[3 * r]! * b[c]! + a[3 * r + 1]! * b[3 + c]! + a[3 * r + 2]! * b[6 + c]!;
  }) as Matrix;
}

/** Draws the scene: `colours` is the colour of each sticker of `puzzle`, a cube. */
export function draw(puzzle: CompiledPuzzle, colours: Rgb[], scene: Scene, width: number, height: number): Pixels {
  const { turn, at = [0.5, 0.5], size = 0.5, gap = 0.1, body = [18, 18, 20], light = [1, 1, 1], noise = 4, fingers = null, glint = false, seed = 1 } = scene;
  const random = randomOf(seed);
  const half = Math.max(...puzzle.stickers.map((s) => Math.max(...s.vertices.flat().map(Math.abs))));
  const n = Math.round(Math.sqrt(puzzle.stickers.length / 6));
  // Stickers by the axis and side of their face and their cell there.
  const cellOf = (v: number) => Math.min(n - 1, Math.max(0, Math.floor(((v / half + 1) / 2) * n)));
  const index = new Map<number, number>();
  // A cell's key.
  const key = (axis: number, side: number, i: number, j: number) => ((axis * 2 + side) * 100 + i) * 100 + j;
  puzzle.stickers.forEach((s, k) => {
    const axis = s.centroid.findIndex((v) => Math.abs(v) > half * 0.999);
    const [i, j] = [s.centroid[(axis + 1) % 3]!, s.centroid[(axis + 2) % 3]!];
    index.set(key(axis, s.centroid[axis]! > 0 ? 1 : 0, cellOf(i), cellOf(j)), k);
  });
  const short = Math.min(width, height);
  // The camera: the cube's middle four cube edges away, its nearest face `size` across.
  const away = 8;
  const focal = (size * short * (away - 1)) / 2;
  const centre: [number, number, number] = [(((at[0] - 0.5) * width) / focal) * away, (-((at[1] - 0.5) * height) / focal) * away, -away];
  // The background: a tint with blocks, some of them as regular as stickers.
  const blocks = [...Array(30).keys()].map((n) => {
    // The regular ones last, so that they lie on top, whole.
    const i = n - 14;
    const regular = i >= 0;
    return {
      x: regular ? width * 0.02 + (i % 4) * short * 0.09 : random() * width,
      y: regular ? height * 0.02 + Math.floor(i / 4) * short * 0.07 : random() * height,
      w: regular ? short * 0.07 : random() * width * 0.3,
      h: regular ? short * 0.05 : random() * height * 0.3,
      colour: [60 + random() * 150, 60 + random() * 150, 60 + random() * 150] as Rgb,
    };
  });
  // Light falls from one side of the picture, and differs from face to face.
  const shade = [0.95, 1.08, 1];
  const turnT = (v: [number, number, number]): [number, number, number] => [
    turn[0] * v[0] + turn[3] * v[1] + turn[6] * v[2],
    turn[1] * v[0] + turn[4] * v[1] + turn[7] * v[2],
    turn[2] * v[0] + turn[5] * v[1] + turn[8] * v[2],
  ];
  const origin = turnT([-centre[0], -centre[1], -centre[2]]);
  const tips = fingers
    ? ([[-0.62, 0.05, 0.1], [-0.6, -0.1, 0.08], [0.64, 0, 0.12]] as const)
        .map(([x, y, r]) => (fingers === "sides" ? [x * size, y, r] : [y, x * size, r]))
        .map(([x, y, r]) => ({ x: width * at[0] + x! * short, y: height * at[1] + y! * short, r: r! * short }))
    : [];
  // The middle of the picture of the cube, and a radius the cube is surely within.
  const reach = size * short * 1.25;
  /** What a point of the picture shows, written to `hit`: a colour and how lit it is. */
  const hit: { colour: Rgb; shade: number } = { colour: body, shade: 1 };
  const ray = [0, 0, 0];
  const look = (px: number, py: number) => {
    hit.shade = 1;
    for (const f of tips)
      if (((px - f.x) / f.r) ** 2 + ((py - f.y) / (0.6 * f.r)) ** 2 < 1) {
        hit.colour = [205, 150, 120];
        return;
      }
    const [far2, rx, ry] = [Math.hypot(px - width * at[0], py - height * at[1]) > reach, (px - width / 2) / focal, -(py - height / 2) / focal];
    let [near, far, axis] = [-Infinity, far2 ? -Infinity : Infinity, 0];
    for (let k = 0; k < 3 && !far2; k++) {
      ray[k] = turn[k]! * rx + turn[3 + k]! * ry - turn[6 + k]!;
      const t1 = (-1 - origin[k]!) / ray[k]!;
      const t2 = (1 - origin[k]!) / ray[k]!;
      if (Math.min(t1, t2) > near) {
        near = Math.min(t1, t2);
        axis = k;
      }
      far = Math.min(far, Math.max(t1, t2));
    }
    if (near >= far) {
      hit.colour = [150, 140, 125];
      for (const b of blocks) if (px >= b.x && px < b.x + b.w && py >= b.y && py < b.y + b.h) hit.colour = b.colour;
      return;
    }
    const [a1, a2] = [(axis + 1) % 3, (axis + 2) % 3];
    const u = ((origin[a1]! + near * ray[a1]! + 1) / 2) * n;
    const v = ((origin[a2]! + near * ray[a2]! + 1) / 2) * n;
    const [i, j] = [Math.min(n - 1, Math.max(0, Math.floor(u))), Math.min(n - 1, Math.max(0, Math.floor(v)))];
    // Inside the sticker, its corners rounded?
    const round = 0.14;
    const dx = Math.max(0, Math.abs(u - i - 0.5) - (0.5 - gap / 2 - round));
    const dy = Math.max(0, Math.abs(v - j - 0.5) - (0.5 - gap / 2 - round));
    const side = origin[axis]! + near * ray[axis]! > 0 ? 1 : 0;
    hit.colour = Math.hypot(dx, dy) < round ? colours[index.get(key(axis, side, i, j))!]! : body;
    hit.shade = shade[axis]!;
  };
  const data = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const sum = [0, 0, 0];
      // Four rays a pixel, spread wider than it: the lens is not perfectly sharp.
      for (const [ox, oy] of [[0, 0.2], [0.8, 0], [0.2, 1], [1, 0.8]] as const) {
        look(x + ox, y + oy);
        for (let k = 0; k < 3; k++) sum[k]! += (hit.colour[k]! * hit.shade) / 4;
      }
      const uneven = 0.85 + (0.3 * x) / width;
      const shine = glint ? 200 * Math.exp(-(((x - width * 0.47) ** 2 + (y - height * 0.46) ** 2) / (short * 0.03) ** 2)) : 0;
      for (let k = 0; k < 3; k++) data[(y * width + x) * 4 + k] = sum[k]! * uneven * light[k]! + shine + (random() + random() - 1) * noise * 1.5;
      data[(y * width + x) * 4 + 3] = 255;
    }
  return { data, width, height };
}
