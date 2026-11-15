// The mesh builder on cells the real engine compiled: bodies and tiles must be closed, wound
// outward and the size the style asks for.

import { describe, expect, it } from "vitest";
import type { CompiledPuzzle } from "@twistforge/engine";
import { compileSync } from "@twistforge/engine/node";
import {
  cellWidth,
  curvedTile,
  fusedBridge,
  fusedBridges,
  roundedCell,
  stickerTile,
  styleFor,
  styleSize,
  surfaces,
  type MeshData,
} from "./mesh";
import { cross, dot, length, mean, sub, type Vec3 } from "./vec";

/** The compiled `size`-cube. */
const cube = (size: number): CompiledPuzzle => compileSync({ family: "cube", size });

/** Vertex `i`'s position. */
const point = (m: MeshData, i: number): Vec3 => [m.positions[3 * i]!, m.positions[3 * i + 1]!, m.positions[3 * i + 2]!];
/** Vertex `i`'s normal. */
const normal = (m: MeshData, i: number): Vec3 => [m.normals[3 * i]!, m.normals[3 * i + 1]!, m.normals[3 * i + 2]!];

/** The enclosed volume (divergence theorem): only right for a closed, outward-wound surface. */
function volume(m: MeshData): number {
  let v = 0;
  for (let t = 0; t < m.indices.length; t += 3) {
    const [a, b, c] = [point(m, m.indices[t]!), point(m, m.indices[t + 1]!), point(m, m.indices[t + 2]!)];
    v += dot(a, cross(b, c)) / 6;
  }
  return v;
}

/**
 * Edges used by one triangle and not by a neighbour wound the other way: holes, which show as
 * see-through seams. Corners are compared at a micron, as the welding in `roundedCell` does.
 */
function openEdges(m: MeshData): number {
  // A vertex's position rounded to a micron, so welded corners compare equal.
  const key = (i: number) => point(m, i).map((x) => Math.round(x * 1e6)).join(",");
  const count = new Map<string, number>();
  for (let t = 0; t < m.indices.length; t += 3) {
    const v = [0, 1, 2].map((k) => key(m.indices[t + k]!));
    for (let k = 0; k < 3; k++) {
      const [a, b] = [v[k]!, v[(k + 1) % 3]!];
      if (a === b) continue;
      const twin = count.get(`${b}|${a}`) ?? 0;
      if (twin > 0) count.set(`${b}|${a}`, twin - 1);
      else count.set(`${a}|${b}`, (count.get(`${a}|${b}`) ?? 0) + 1);
    }
  }
  return [...count.values()].reduce((n, c) => n + c, 0);
}

describe("piece bodies", () => {
  it("are the cell shrunk by the gap with rounded edges: closed, outward, the right volume", () => {
    for (const size of [2, 3, 10]) {
      const p = cube(size);
      const side = 2 / size;
      expect(cellWidth(p.pieces[0]!.cell)).toBeCloseTo(side, 5);
      const style = styleFor(side, p.pieces.length);
      const body = roundedCell(p.pieces[0]!.cell, style);
      // Steiner's formula for a box of side a grown by a ball of radius r. The tessellated
      // curves lie inside the true ones, so the mesh comes out a little smaller.
      const a = side - 2 * style.gap - 2 * style.radius;
      const r = style.radius;
      const exact = a ** 3 + 6 * a * a * r + 3 * Math.PI * a * r * r + (4 / 3) * Math.PI * r ** 3;
      const v = volume(body);
      expect(v / exact).toBeGreaterThan(0.985);
      expect(v / exact).toBeLessThan(1 + 1e-9);

      const centre = mean(p.pieces[0]!.cell.flatMap((f) => f.vertices));
      for (let i = 0; i < body.positions.length / 3; i++) {
        expect(length(normal(body, i))).toBeCloseTo(1, 9);
        for (const f of p.pieces[0]!.cell) {
          expect(dot(f.normal, point(body, i))).toBeLessThanOrEqual(f.offset - style.gap + 1e-9);
        }
      }
      for (let t = 0; t < body.indices.length; t += 3) {
        const [x, y, z] = [point(body, body.indices[t]!), point(body, body.indices[t + 1]!), point(body, body.indices[t + 2]!)];
        const facing = cross(sub(y, x), sub(z, x));
        expect(dot(facing, sub(mean([x, y, z]), centre))).toBeGreaterThan(0);
      }
    }
  });
});

describe("every family's pieces", () => {
  it("mesh as closed bodies inside their cells, with a tile on each sticker", () => {
    // Megaminx and Pyraminx planes are irrational and arrive rounded: the sizes that once left
    // seams open, a Pyraminx's octahedra (four faces to a corner) and every Megaminx size.
    for (const spec of [
      { family: "pyraminx", size: 3 },
      { family: "pyraminx", size: 10 },
      { family: "megaminx", size: 3 },
      { family: "megaminx", size: 9 },
      { family: "faceOctahedron", size: 3 },
      { family: "faceOctahedron", size: 10 },
      { family: "vertexOctahedron", size: 9 },
      { family: "faceIcosahedron", size: 5 },
      { family: "vertexIcosahedron", size: 2 },
      { family: "vertexIcosahedron", size: 9 },
    ] as const) {
      const p = compileSync(spec);
      // Pieces differ in size (a Megaminx's centre is a thin wedge); the style follows the smallest.
      // The thinnest of all are the bigger icosahedra's slivers (0.024 on the 5-layer
      // face-turning one), where ten or six axes' cuts cross at shallow angles.
      const width = Math.min(...p.pieces.map((piece) => cellWidth(piece.cell)));
      expect(width).toBeGreaterThan(0.02);
      const style = styleFor(width, p.pieces.length);
      for (const [index, piece] of p.pieces.entries()) {
        const where = `${spec.family} ${spec.size} piece ${index}`;
        const body = roundedCell(piece.cell, style);
        expect(volume(body), where).toBeGreaterThan(0);
        expect(openEdges(body), where).toBe(0);
        // The worst case over all vertices, so a thousand pieces stay one expectation each.
        let outside = -Infinity;
        let skew = 0;
        for (let i = 0; i < body.positions.length / 3; i++) {
          skew = Math.max(skew, Math.abs(length(normal(body, i)) - 1));
          for (const f of piece.cell) {
            outside = Math.max(outside, dot(f.normal, point(body, i)) - (f.offset - style.gap));
          }
        }
        expect(skew, where).toBeLessThan(1e-9);
        // Coordinates cross the wire rounded to six decimals, which irrational cuts show.
        expect(outside, where).toBeLessThanOrEqual(1e-5);
        for (const face of piece.cell) {
          if (face.sticker === undefined) continue;
          expect(stickerTile(face, style).indices.length).toBeGreaterThan(0);
        }
      }
    }
    // Ten puzzles compiled and every piece meshed: about 5 s on an idle machine, 6 to 8 s under
    // load, past vitest's default of 5 s.
  }, 30_000);
});

describe("sticker tiles", () => {
  it("sit inside their sticker, on the body's flat face, standing proud of it", () => {
    const p = cube(3);
    const style = styleFor(2 / 3, p.pieces.length);
    const face = p.pieces[0]!.cell.find((f) => f.sticker !== undefined)!;
    const tile = stickerTile(face, style);
    expect(tile.indices.length).toBeGreaterThan(0);
    const edges = face.vertices.map((v, i) => [v, face.vertices[(i + 1) % face.vertices.length]!] as const);
    let highest = -Infinity;
    for (let i = 0; i < tile.positions.length / 3; i++) {
      const q = point(tile, i);
      const height = dot(face.normal, q) - face.offset;
      highest = Math.max(highest, height);
      expect(height).toBeGreaterThanOrEqual(-style.gap - style.thickness - 1e-9);
      expect(height).toBeLessThanOrEqual(-style.gap + style.thickness + 1e-9);
      // At least `inset` inside every edge of the sticker.
      for (const [a, b] of edges) {
        const inward = cross(face.normal, sub(b, a));
        const distance = dot(sub(q, a), inward) / length(inward);
        expect(distance).toBeGreaterThanOrEqual(style.inset - 1e-9);
      }
    }
    expect(highest).toBeCloseTo(-style.gap + style.thickness, 9);
    // The inset clears the body's rounded edge, so the tile lies on the flat part.
    expect(style.inset).toBeGreaterThan(style.gap + style.radius);
  });
});

describe("facets of one surface", () => {
  /** A puzzle's sticker colours, by sticker. */
  const colour = (p: CompiledPuzzle) => (s: number) => p.faces[p.stickers[s]!.face]!.colour;

  it("are one sticker on a curved surface, and nowhere on a cube or on Mirror Blocks", () => {
    // A cube's stickers on one piece differ in colour; Mirror Blocks' have one colour but meet
    // square. Each is a surface of its own.
    for (const p of [cube(3), compileSync({ family: "mirror", model: "3x3x3" })]) {
      for (const piece of p.pieces) {
        const all = surfaces(piece.cell, colour(p));
        expect(all.every((s) => s.length === 1)).toBe(true);
        expect(all).toHaveLength(piece.cell.filter((f) => f.sticker !== undefined).length);
      }
    }
    // The Ghost Hedgehog's side is facets of one colour: several to a piece, and the flat end
    // stays apart from them across the rim.
    const g = compileSync({ family: "ghost", model: "hedgehog" });
    let curved = 0;
    for (const piece of g.pieces) {
      const all = surfaces(piece.cell, colour(g));
      expect(all.flat().sort((x, y) => x - y)).toEqual(piece.cell.flatMap((f, i) => (f.sticker === undefined ? [] : [i])));
      for (const s of all) {
        if (s.length === 1) continue;
        curved++;
        // The two ends are flat stickers of their own.
        for (const f of s) expect(["U", "D"]).not.toContain(g.faces[g.stickers[piece.cell[f]!.sticker!]!.face]!.name);
      }
    }
    expect(curved).toBeGreaterThan(20);
  });

  it("make a tile that stays an inset inside the cuts, stands as high as a flat one and is lit smoothly", () => {
    const g = compileSync({ family: "ghost", model: "hedgehog" });
    const style = styleFor(styleSize(g), g.pieces.length);
    let tiles = 0;
    for (const piece of g.pieces) {
      for (const s of surfaces(piece.cell, colour(g))) {
        if (s.length === 1) continue;
        const tile = curvedTile(piece.cell, s, style);
        if (tile.indices.length === 0) continue;
        tiles++;
        const count = tile.positions.length / 3;
        const points = Array.from({ length: count }, (_, i) => point(tile, i));
        piece.cell.forEach((face, f) => {
          const reach = Math.max(...points.map((p) => dot(face.normal, p) / length(face.normal))) - face.offset / length(face.normal);
          // Up to the sticker's top over its own facets, an inset short of every other face
          // (but the skirt, which runs down a cut into the piece and may near another there).
          if (s.includes(f)) expect(reach).toBeLessThanOrEqual(style.thickness - style.gap + 1e-6);
          else expect(reach).toBeLessThanOrEqual(-style.inset + style.thickness);
        });
        const top = Math.max(...s.map((f) => Math.max(...points.map((p) => dot(piece.cell[f]!.normal, p))) - piece.cell[f]!.offset));
        expect(top).toBeCloseTo(style.thickness - style.gap, 5);
        // Unit normals, and none of them facing into the piece.
        const inside = mean(piece.cell.flatMap((f) => f.vertices));
        for (let i = 0; i < count; i++) {
          expect(length(normal(tile, i))).toBeCloseTo(1, 6);
        }
        expect(volume({ ...tile, positions: tile.positions.map((x, i) => x - inside[i % 3]!) })).toBeGreaterThan(0);
        // Smooth: across the surface the normals take many more directions than it has facets.
        const directions = new Set(Array.from({ length: count }, (_, i) => normal(tile, i).map((x) => x.toFixed(3)).join()));
        expect(directions.size).toBeGreaterThan(2 * s.length);
      }
    }
    expect(tiles).toBeGreaterThan(20);
  });
});

describe("the style's size", () => {
  it("is the smallest cell's width, but the layer's where the outline leaves slivers", () => {
    expect(styleSize(cube(3))).toBeCloseTo(2 / 3, 5);
    for (const spec of [
      { family: "megaminx", size: 3 },
      { family: "skewb", model: "skewb" },
      { family: "square", model: "square-2" },
      { family: "mirror", model: "3x3x3" },
      { family: "vertexIcosahedron", size: 4 },
    ] as const) {
      const p = compileSync(spec);
      expect(styleSize(p)).toBe(Math.min(...p.pieces.map((q) => cellWidth(q.cell))));
    }
    // The Ghost Hedgehog is a 3×3×3 in a cylinder: styled as one, though its smallest piece is a
    // sliver.
    const g = compileSync({ family: "ghost", model: "hedgehog" });
    expect(Math.min(...g.pieces.map((q) => cellWidth(q.cell)))).toBeLessThan(0.2);
    expect(styleSize(g)).toBeCloseTo(2 / 3, 5);
  });
});

describe("fused bridges", () => {
  it("span from the middle of one fused piece to the middle of the other, closed, with joined stickers", () => {
    const p = compileSync({ family: "bandaged", model: "one-free-corner" });
    const groups = p.jamming!.bandages!;
    const style = styleFor(2 / 3, p.pieces.length);
    let bridges = 0;
    for (const group of groups) {
      for (const [i, a] of group.entries()) {
        for (const b of group.slice(i + 1)) {
          const bridge = fusedBridge(p.pieces[a]!.cell, p.pieces[b]!.cell);
          const [ca, cb] = [a, b].map((id) => mean(p.pieces[id]!.cell.flatMap((f) => f.vertices)));
          // The edge fused with two centres: the two centres share no face, so no bridge.
          if (length(sub(ca!, cb!)) > 0.7) {
            expect(bridge).toBeNull();
            continue;
          }
          bridges++;
          expect(bridge).toHaveLength(6);
          const body = roundedCell(bridge!, style);
          expect(openEdges(body)).toBe(0);
          expect(volume(body)).toBeGreaterThan(0);
          // As long as from one middle to the other, as wide as a piece.
          const centre = mean(bridge!.flatMap((f) => f.vertices));
          expect(length(sub(centre, mean([ca!, cb!])))).toBeLessThan(1e-9);
          // A sticker wherever both pieces have one in the same plane.
          const shared = p.pieces[a]!.cell.filter(
            (f) => f.sticker !== undefined && p.pieces[b]!.cell.some((g) => g.sticker !== undefined && dot(f.normal, g.normal) > 0.999),
          ).length;
          expect(bridge!.filter((f) => f.sticker !== undefined)).toHaveLength(shared);
          expect(shared).toBeGreaterThan(0);
        }
      }
    }
    // Eleven pairs, and the triple's edge with each of its two centres.
    expect(bridges).toBe(13);
  });
});

describe("fused groups", () => {
  it("fill the middle where four fused pieces meet, so their stickers have no hole", () => {
    const p = compileSync({ family: "pocket", model: "four-colour" });
    const style = styleFor(0.5, p.pieces.length);
    const squares = p.jamming!.bandages!.filter((g) => g.length === 4);
    expect(squares).toHaveLength(3);
    for (const group of squares) {
      const cells = group.map((id) => p.pieces[id]!.cell);
      const bridges = fusedBridges(cells);
      // Four between neighbours, and one in the middle, found once.
      expect(bridges).toHaveLength(5);
      const middle = mean(cells.map((cell) => mean(cell.flatMap((f) => f.vertices))));
      const fill = bridges.find((b) => length(sub(mean(b.flatMap((f) => f.vertices)), middle)) < 1e-9);
      expect(fill).toBeDefined();
      expect(fill!.some((f) => f.sticker !== undefined)).toBe(true);
      expect(openEdges(roundedCell(fill!, style))).toBe(0);
    }
    // A pair has its one bridge and nothing more.
    const pair = p.jamming!.bandages!.find((g) => g.length === 2)!;
    expect(fusedBridges(pair.map((id) => p.pieces[id]!.cell))).toHaveLength(1);
  });
});
