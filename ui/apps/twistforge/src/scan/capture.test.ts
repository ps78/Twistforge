// Guided capture: a face drawn into a picture in code, with dark gaps between its stickers and a
// glint on one, is read back sticker by sticker through the overlay; and the scan order and its
// directions follow the net.

import { describe, expect, it } from "vitest";
import { compileSync } from "@twistforge/engine/node";
import { direction, inside, overlayFor, sampleFace, type Pixels } from "./capture";
import type { Rgb } from "./classify";
import { layoutNet } from "./net";

/** A picture filled black, with the given outlines painted in their colours, inset by a gap. */
function paint(width: number, height: number, outlines: [number, number][][], colours: Rgb[], gap: number): Pixels {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let i = 3; i < data.length; i += 4) data[i] = 255;
  outlines.forEach((poly, k) => {
    const cx = poly.reduce((s, p) => s + p[0], 0) / poly.length;
    const cy = poly.reduce((s, p) => s + p[1], 0) / poly.length;
    const inset = poly.map(([x, y]): [number, number] => [cx + (x - cx) * (1 - gap), cy + (y - cy) * (1 - gap)]);
    for (let y = 0; y < height; y++)
      for (let x = 0; x < width; x++)
        if (inside(inset, [x + 0.5, y + 0.5])) {
          const i = (y * width + x) * 4;
          [data[i], data[i + 1], data[i + 2]] = colours[k]!;
        }
  });
  return { data, width, height };
}

describe("guided capture", () => {
  it("reads each sticker of a face filling the overlay, despite gaps and a glint", () => {
    const puzzle = compileSync({ family: "cube", size: 3 });
    const net = layoutNet(puzzle);
    const faces = puzzle.stickers.map((s) => s.face);
    const overlay = overlayFor(net, 2, faces, 320, 240);
    expect(overlay.stickers).toHaveLength(9);
    const colours: Rgb[] = overlay.stickers.map((_, k) => [20 * k, 255 - 20 * k, (97 * k) % 256]);
    const picture = paint(320, 240, overlay.outlines, colours, 0.15);
    // A glint: a small white spot off the middle of the first sticker.
    const [gx, gy] = overlay.outlines[0]!.reduce(([a, b], p) => [a + p[0] / 4, b + p[1] / 4], [0, 0]);
    for (let y = Math.round(gy) - 3; y < gy + 3; y++)
      for (let x = Math.round(gx) + 4; x < gx + 8; x++) picture.data.set([255, 255, 255], (y * 320 + x) * 4);
    const read = sampleFace(picture, overlay);
    read.forEach((c, k) => c.forEach((v, ch) => expect(Math.abs(v - colours[k]![ch]!)).toBeLessThanOrEqual(1)));
  });

  it("fills the middle of the picture with the face", () => {
    const puzzle = compileSync({ family: "cube", size: 3 });
    const overlay = overlayFor(layoutNet(puzzle), 0, puzzle.stickers.map((s) => s.face), 640, 480);
    const xs = overlay.outline.map((p) => p[0]);
    const ys = overlay.outline.map((p) => p[1]);
    expect(Math.max(...ys) - Math.min(...ys)).toBeCloseTo(0.7 * 480, 5);
    expect((Math.max(...xs) + Math.min(...xs)) / 2).toBeCloseTo(320, 5);
  });

  it("orders a cube's faces from the front, each next to one already taken", () => {
    const puzzle = compileSync({ family: "cube", size: 3 });
    const net = layoutNet(puzzle);
    expect(net.order).toHaveLength(6);
    expect(puzzle.faces[net.order[0]!]!.name).toBe("F");
    net.order.slice(1).forEach((f, i) => expect(net.order.slice(0, i + 1)).toContain(net.parent[f]));
    const up = net.order.find((f) => puzzle.faces[f]!.name === "U")!;
    expect(direction(net.centres[net.parent[up]!]!, net.centres[up]!)).toBe("above");
  });
});
