// Guided capture's geometry and sampling (docs/m6-plan.md, step 4), kept apart from the camera so
// it can be tested on pictures made in code.
//
// The overlay is one face of the net, scaled into the middle of the camera picture: the user
// fills it with the real face, and each sticker's colour is read from a patch inside its outline,
// shrunk away from its edges so the plastic between stickers and their rounded corners do not
// count, as the per-channel median of the pixels there (robust to a glint).

import type { Rgb } from "./classify";
import type { Net, Point } from "./net";

/** A picture's pixels, as `ImageData` has them: RGBA, row by row. */
export interface Pixels {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}

/** One face laid over the camera picture: its stickers' outlines in picture pixels. */
export interface Overlay {
  face: number;
  /** The face's stickers (ids into the compiled puzzle), in the order of `outlines`. */
  stickers: number[];
  /** Each sticker's outline in picture pixels (y down). */
  outlines: Point[][];
  /** The face's outline in picture pixels. */
  outline: Point[];
}

/** How much of the picture's shorter side the face fills. */
export const FACE_SPAN = 0.7;
/** How far toward its middle a sticker's outline is shrunk before sampling. */
export const PATCH = 0.5;

/** Lays face `face` of the net over a `width` × `height` picture, centred, filling `FACE_SPAN` of it. */
export function overlayFor(net: Net, face: number, faceOfSticker: readonly number[], width: number, height: number): Overlay {
  const outline = net.faces[face]!;
  const xs = outline.map((p) => p[0]);
  const ys = outline.map((p) => p[1]);
  const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const scale = (FACE_SPAN * Math.min(width, height)) / Math.max(maxX - minX, maxY - minY);
  const [cx, cy] = [(minX + maxX) / 2, (minY + maxY) / 2];
  // The net's y points up, a picture's down.
  // A point of the net in picture pixels.
  const toPicture = ([x, y]: Point): Point => [width / 2 + (x - cx) * scale, height / 2 - (y - cy) * scale];
  const stickers = faceOfSticker.flatMap((f, s) => (f === face ? [s] : []));
  return {
    face,
    stickers,
    outlines: stickers.map((s) => net.stickers[s]!.map(toPicture)),
    outline: outline.map(toPicture),
  };
}

/** An outline shrunk toward its middle by `factor` (0.5: half size). */
export function shrink(poly: Point[], factor: number): Point[] {
  const cx = poly.reduce((s, p) => s + p[0], 0) / poly.length;
  const cy = poly.reduce((s, p) => s + p[1], 0) / poly.length;
  return poly.map(([x, y]): Point => [cx + (x - cx) * factor, cy + (y - cy) * factor]);
}

/** Whether a point lies inside an outline (even–odd rule, any winding). */
export function inside(poly: Point[], [x, y]: Point): boolean {
  let hit = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i]!;
    const [xj, yj] = poly[j]!;
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
}

/** The median of some numbers. */
function median(values: number[]): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid]! : (sorted[mid - 1]! + sorted[mid]!) / 2;
}

/**
 * The colour inside one sticker's outline: the per-channel median of the pixels of its shrunk
 * patch, and how much they spread (the median distance from that colour), which says how far the
 * reading can be trusted. A patch thinner than a pixel is read at its middle.
 */
export function samplePatch(pixels: Pixels, outline: Point[]): { colour: Rgb; spread: number } {
  const patch = shrink(outline, PATCH);
  const xs = patch.map((p) => p[0]);
  const ys = patch.map((p) => p[1]);
  const x0 = Math.max(0, Math.floor(Math.min(...xs)));
  const x1 = Math.min(pixels.width - 1, Math.ceil(Math.max(...xs)));
  const y0 = Math.max(0, Math.floor(Math.min(...ys)));
  const y1 = Math.min(pixels.height - 1, Math.ceil(Math.max(...ys)));
  // At most about 400 pixels per patch: enough for a median, cheap on a 10×10×10.
  const step = Math.max(1, Math.floor(Math.sqrt(((x1 - x0 + 1) * (y1 - y0 + 1)) / 400)));
  const r: number[] = [];
  const g: number[] = [];
  const b: number[] = [];
  for (let y = y0; y <= y1; y += step)
    for (let x = x0; x <= x1; x += step) {
      if (!inside(patch, [x + 0.5, y + 0.5])) continue;
      const i = (y * pixels.width + x) * 4;
      r.push(pixels.data[i]!);
      g.push(pixels.data[i + 1]!);
      b.push(pixels.data[i + 2]!);
    }
  if (r.length === 0) {
    const cx = Math.round(xs.reduce((s, v) => s + v, 0) / xs.length);
    const cy = Math.round(ys.reduce((s, v) => s + v, 0) / ys.length);
    const i = (Math.min(pixels.height - 1, Math.max(0, cy)) * pixels.width + Math.min(pixels.width - 1, Math.max(0, cx))) * 4;
    return { colour: [pixels.data[i]!, pixels.data[i + 1]!, pixels.data[i + 2]!], spread: 255 };
  }
  const colour: Rgb = [median(r), median(g), median(b)];
  const spread = median(r.map((_, k) => Math.hypot(r[k]! - colour[0], g[k]! - colour[1], b[k]! - colour[2])));
  return { colour, spread };
}

/** Reads every sticker of an overlay off a picture. */
export function sampleFace(pixels: Pixels, overlay: Overlay): Rgb[] {
  return overlay.outlines.map((o) => samplePatch(pixels, o).colour);
}

/** The direction from one point of the net to another, in words: "above", "to the right of", … */
export function direction(from: Point, to: Point): string {
  const angle = (Math.atan2(to[1] - from[1], to[0] - from[0]) * 180) / Math.PI;
  const names = ["to the right of", "above and to the right of", "above", "above and to the left of", "to the left of", "below and to the left of", "below", "below and to the right of"];
  return names[((Math.round(angle / 45) % 8) + 8) % 8]!;
}
