import { describe, expect, it } from "vitest";
import { compileSync } from "@twistforge/engine/node";
import { applyTurn, positions, solvedState } from "@twistforge/runtime";
import { chooseCandidate, dragAngle, dragCandidates, snapSteps, type Screen } from "./pick";
import { cross, dot, type Vec3 } from "./vec";

const p3 = compileSync({ family: "cube", size: 3 });

// Looking at F (+z) from in front, x to the right, y up; 100 pixels per unit, screen y down.
const front = (q: Vec3): Screen => [100 * q[0], -100 * q[1]];

/** The turn a drag on the F face at (x, y) picks on a solved cube. */
function pick(x: number, y: number, drag: Screen, state = solvedState(p3)) {
  const touched: Vec3 = [x, y, 1];
  const at = positions(p3, state);
  // The touched piece: the one whose current position holds the sticker at that point.
  const sticker = p3.stickers.findIndex(
    (s) => s.face === 2 && Math.abs(s.centroid[0] - x) < 0.2 && Math.abs(s.centroid[1] - y) < 0.2,
  );
  const position = p3.stickers[sticker]!.piece;
  const piece = at.indexOf(position);
  const layerOf = (axis: number) => p3.pieces[at[piece]!]!.layers[axis]!;
  const candidates = dragCandidates(p3, touched, [0, 0, 1], layerOf, front);
  const chosen = chooseCandidate(candidates, drag)!;
  return { axis: chosen.axis, layer: chosen.layer, angle: dragAngle(chosen, drag), candidates };
}

describe("drag to turn on other families", () => {
  it("offers every axis but the one pointing out of the touched face", () => {
    for (const spec of [
      { family: "pyraminx", size: 3 },
      { family: "megaminx", size: 3 },
    ] as const) {
      const p = compileSync(spec);
      for (const face of p.faces) {
        // Look straight at the face: its normal towards the viewer, any two directions across.
        const n = face.normal;
        const helper: Vec3 = Math.abs(n[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0];
        const u = cross(helper, n);
        const ul = Math.hypot(...u);
        const across: Vec3 = [u[0] / ul, u[1] / ul, u[2] / ul];
        const up = cross(n, across);
        const project = (q: Vec3): Screen => [
          100 * (q[0] * across[0] + q[1] * across[1] + q[2] * across[2]),
          -100 * (q[0] * up[0] + q[1] * up[1] + q[2] * up[2]),
        ];
        // A point near the face's middle, a little off-centre.
        const sticker = p.stickers.find((s) => p.faces[s.face] === face)!;
        const candidates = dragCandidates(p, sticker.centroid, n, () => 0, project);
        expect(candidates.length, `${p.name} ${face.name}`).toBe(p.axes.length - 1);
        for (const c of candidates) {
          expect(Math.abs(dot(p.axes[c.axis]!.direction, n))).toBeLessThan(0.8);
        }
      }
    }
  });
});

describe("drag to turn", () => {
  it("never offers the axis that points out of the touched face", () => {
    expect(pick(0.66, 0.66, [0, -50]).candidates.map((c) => c.axis)).toEqual([0, 1]);
  });

  it("turns R by dragging the right column up, and back by dragging it down", () => {
    const up = pick(0.66, 0, [0, -50]);
    expect([up.axis, up.layer]).toEqual([0, 0]);
    expect(up.angle).toBeGreaterThan(0);
    const down = pick(0.66, -0.66, [3, 60]);
    expect([down.axis, down.layer]).toEqual([0, 0]);
    expect(down.angle).toBeLessThan(0);
  });

  it("turns U by dragging the top row left, and D's layer by dragging the bottom row", () => {
    const left = pick(0, 0.66, [-80, 5]);
    expect([left.axis, left.layer]).toEqual([1, 0]);
    expect(left.angle).toBeGreaterThan(0);
    // The bottom row is layer 2 of y; dragging it right turns it anticlockwise seen from U,
    // which is D clockwise.
    const right = pick(0, -0.66, [80, 0]);
    expect([right.axis, right.layer]).toEqual([1, 2]);
    expect(right.angle).toBeLessThan(0);
  });

  it("follows the drag: a drag as long as the point travels in a quarter turn is a quarter turn", () => {
    const { angle } = pick(0.66, 0, [0, -100 * (Math.PI / 2)]);
    expect(angle).toBeCloseTo(Math.PI / 2, 2);
    expect(snapSteps(angle, 4)).toBe(1);
  });

  it("finds the layer a piece is in now, not where it started", () => {
    // After x, the piece now in the middle of F's right column came from D.
    const state = solvedState(p3);
    applyTurn(p3, state, { axis: 0, layers: [0, 2], amount: 1 });
    const middle = pick(0, 0, [80, 0], state);
    expect([middle.axis, middle.layer]).toEqual([1, 1]);
  });

  it("snaps to the nearest step, a short flick counting as one", () => {
    const q = Math.PI / 2;
    expect(snapSteps(0.1 * q, 4)).toBe(0);
    expect(snapSteps(0.3 * q, 4)).toBe(1);
    expect(snapSteps(-0.3 * q, 4)).toBe(-1);
    expect(snapSteps(1.4 * q, 4)).toBe(1);
    expect(snapSteps(1.6 * q, 4)).toBe(2);
  });
});
