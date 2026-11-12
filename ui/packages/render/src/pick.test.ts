// Drag and click picking against the real engine: which layer a drag on a face turns, which way,
// how far, and the face a click on a centre turns, on the cube and the other families.

import { describe, expect, it } from "vitest";
import type { PuzzleSpec, Turn } from "@twistforge/engine";
import { compileSync, resultSync } from "@twistforge/engine/node";
import { applyTurn, positions, solvedState } from "@twistforge/runtime";
import { chooseCandidate, clickTurn, dragAngle, dragCandidates, snapSteps, type Screen } from "./pick";
import { cross, dot, type Vec3 } from "./vec";

/** The compiled 3×3×3 most tests drag on. */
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
  // The layer the touched piece is in now, along each axis.
  const layersOf = (axis: number): [number, number] => {
    const layer = p3.pieces[at[piece]!]!.layers[axis]!;
    return [layer, layer];
  };
  const candidates = dragCandidates(p3, touched, [0, 0, 1], layersOf, front);
  const chosen = chooseCandidate(candidates, drag)!;
  return { axis: chosen.axis, layer: chosen.layers[0], angle: dragAngle(chosen, drag), candidates };
}

describe("drag to turn on other families", () => {
  it("offers every axis but the one pointing out of the touched face", () => {
    for (const spec of [
      { family: "pyraminx", size: 3 },
      { family: "megaminx", size: 3 },
      { family: "faceOctahedron", size: 3 },
      { family: "vertexOctahedron", size: 3 },
      { family: "faceIcosahedron", size: 3 },
      { family: "vertexIcosahedron", size: 3 },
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
        // Onto the screen as seen straight at the face.
        const project = (q: Vec3): Screen => [
          100 * (q[0] * across[0] + q[1] * across[1] + q[2] * across[2]),
          -100 * (q[0] * up[0] + q[1] * up[1] + q[2] * up[2]),
        ];
        // A point near the face's middle, a little off-centre.
        const sticker = p.stickers.find((s) => p.faces[s.face] === face)!;
        const candidates = dragCandidates(p, sticker.centroid, n, () => [0, 0], project);
        // A face-turning puzzle (and a Pyraminx) has an axis along each face's normal; a
        // vertex-turning octahedron or icosahedron has none, and offers every axis.
        const along = p.axes.filter((a) => Math.abs(dot(a.direction, n)) > 0.999).length;
        expect(candidates.length, `${p.name} ${face.name}`).toBe(p.axes.length - along);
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

describe("click a centre to turn its face", () => {
  /** The engine's name for a turn. */
  const name = (puzzle: PuzzleSpec, turn: Turn) => {
    const r = resultSync({ kind: "algorithm", puzzle, turns: [turn] });
    if (r.kind !== "algorithm") throw new Error(r.kind);
    return r.moves;
  };
  /** The turn a click (or a Shift-click) on face `face` of a centre makes, by name. */
  const clicked = (puzzle: PuzzleSpec, face: string, back = false) => {
    const p = compileSync(puzzle);
    const turn = clickTurn(p, 1, p.faces.find((f) => f.name === face)!.normal, back);
    return turn && name(puzzle, turn);
  };

  it("turns a cube's face clockwise, and back with Shift", () => {
    const cube = { family: "cube", size: 3 } as const;
    expect(clicked(cube, "F")).toBe("F");
    expect(clicked(cube, "F", true)).toBe("F'");
    // A face at the far end of its axis is seen the other way round.
    expect(clicked(cube, "B")).toBe("B");
    expect(clicked(cube, "L", true)).toBe("L'");
    // On a big cube every centre of a face turns that face.
    expect(clicked({ family: "cube", size: 6 }, "U")).toBe("U");
  });

  it("turns a Megaminx's face by a fifth, from either end of its axis", () => {
    const m = { family: "megaminx", size: 5 } as const;
    expect(clicked(m, "U")).toBe("U");
    expect(clicked(m, "D")).toBe("D");
    expect(clicked(m, "D", true)).toBe("D'");
  });

  it("turns the base layer under a Pyraminx's face, clockwise seen from that face", () => {
    const spec = { family: "pyraminx", size: 5 } as const;
    const p = compileSync(spec);
    const bottom = p.faces.find((f) => f.name === "Bottom")!;
    const turn = clickTurn(p, 1, bottom.normal, false)!;
    // The bottom face lies opposite the U vertex: its layer is U's base, turned back as U sees it.
    expect(p.axes[turn.axis]!.name).toBe("u");
    expect(turn.layers).toEqual([4, 4]);
    expect(turn.amount).toBe(2);
    expect(clickTurn(p, 1, bottom.normal, true)!.amount).toBe(1);
  });

  it("does nothing for pieces with several stickers, or across a face", () => {
    const p = compileSync({ family: "cube", size: 3 });
    expect(clickTurn(p, 2, [0, 0, 1], false)).toBeUndefined();
    expect(clickTurn(p, 1, [0, 0.7, 0.7], false)).toBeUndefined();
  });
});

