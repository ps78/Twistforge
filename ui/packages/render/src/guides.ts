// Notation guides: what a move's name means, drawn on the puzzle. Each guide is an arc round the
// move's axis at the height of the layers it turns, hugging the puzzle on the side the viewer
// sees, with an arrowhead the way it turns and its name at the tip; a guide in focus also shows
// those layers as a translucent band. Everything is read from the compiled puzzle (axes, cuts,
// cells) and the turn the engine names (`notation.guide`): no per-puzzle code, and the notation
// itself stays the engine's.

import * as THREE from "three";
import type { CompiledPuzzle, Turn } from "@twistforge/engine";

/** One move to explain: its name, and the turn the engine reads it as. */
export interface NotationMark {
  label: string;
  turn: Turn;
}

/** How far round its axis an arc reaches, in radians. */
const ARC_SPAN = (80 * Math.PI) / 180;

/** Points along an arc: enough for a smooth curve round a corner. */
const ARC_POINTS = 33;

/** A guide is reshaped once the viewer has moved round its axis by more than this, in radians. */
const RESHAPE_ANGLE = 0.03;

/** The arcs' colour: warm, so it stands apart from every face colour family. */
const GUIDE_COLOUR = 0xffc23d;

/** A guide, and what it needs to bend its arc round the puzzle towards the viewer. */
export interface Guide {
  group: THREE.Group;
  /** The axis it turns round, as a unit vector, and two unit vectors square to it (`u × w = d`). */
  axis: THREE.Vector3;
  u: THREE.Vector3;
  w: THREE.Vector3;
  /** The middle of its layers on the axis. */
  centre: THREE.Vector3;
  /** The corners of the pieces in its layers, as `(· u, · w)`: the outline the arc runs round. */
  outline: [number, number][];
  /** -1 clockwise seen from the tip, 1 the other way. */
  sign: number;
  /** How far outside the outline the arc runs, and how thick it is. */
  gap: number;
  thickness: number;
  material: THREE.Material;
  label: THREE.Sprite;
  arc?: THREE.Mesh;
  head?: THREE.Mesh;
  /** The angle round the axis the arc was last bent towards; `NaN` before the first time. */
  angle: number;
}

/** Two unit vectors square to `d` and to each other, with `u × w = d`. */
function basis(d: THREE.Vector3): [THREE.Vector3, THREE.Vector3] {
  const helper = Math.abs(d.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
  const u = new THREE.Vector3().crossVectors(helper, d).normalize();
  const w = new THREE.Vector3().crossVectors(d, u).normalize();
  return [u, w];
}

/**
 * Where a block of layers lies along its axis, `[low, high]`: between the cuts that bound it, or
 * the puzzle's own extent at either end. Layers count from the tip, so the first is the highest.
 */
function blockRange(puzzle: CompiledPuzzle, axis: number, layers: [number, number], extent: [number, number]): [number, number] {
  const { cuts } = puzzle.axes[axis]!;
  const high = layers[0] > 0 ? cuts[layers[0] - 1]! : extent[1];
  const low = layers[1] < cuts.length ? cuts[layers[1]]! : extent[0];
  return [Math.min(low, high), Math.max(low, high)];
}

/** Every corner of every piece's cell where it is at home: enough to measure the puzzle by. */
function corners(puzzle: CompiledPuzzle): THREE.Vector3[] {
  return puzzle.pieces.flatMap((p) => p.cell.flatMap((f) => f.vertices.map((v) => new THREE.Vector3(...v))));
}

/** The name drawn as a sprite that always faces the viewer and is never hidden. */
function labelSprite(text: string, size: number, focus: boolean): THREE.Sprite {
  const canvas = document.createElement("canvas");
  const g = canvas.getContext("2d")!;
  const font = "600 64px system-ui, sans-serif";
  g.font = font;
  canvas.width = Math.max(Math.ceil(g.measureText(text).width) + 40, 88);
  canvas.height = 88;
  g.font = font;
  g.fillStyle = focus ? "rgba(255,194,61,0.95)" : "rgba(20,22,26,0.85)";
  g.strokeStyle = "rgba(255,194,61,0.95)";
  g.lineWidth = 6;
  g.beginPath();
  g.roundRect(3, 3, canvas.width - 6, canvas.height - 6, 22);
  g.fill();
  g.stroke();
  g.fillStyle = focus ? "#14161a" : "#ffffff";
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.fillText(text, canvas.width / 2, canvas.height / 2 + 3);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  const sprite = new THREE.Sprite(
    new THREE.SpriteMaterial({ map: texture, depthTest: false, depthWrite: false, toneMapped: false }),
  );
  sprite.scale.set((size * canvas.width) / canvas.height, size, 1);
  sprite.renderOrder = 20;
  return sprite;
}

/**
 * Builds the guides for `marks` on `puzzle`, not yet bent towards anyone ({@link faceGuides} does
 * that before they are drawn). The one named `focus` also shows its layers as a band; with a
 * focus, the others are left out so it reads alone.
 */
export function buildGuides(puzzle: CompiledPuzzle, marks: readonly NotationMark[], focus?: string): Guide[] {
  const points = corners(puzzle);
  const radius = Math.max(...points.map((p) => p.length()));
  const shown = focus === undefined ? marks : marks.filter((m) => m.label === focus);
  const material = new THREE.MeshBasicMaterial({ color: GUIDE_COLOUR, toneMapped: false });
  return shown.map((mark) => {
    const { turn } = mark;
    const axis = puzzle.axes[turn.axis]!;
    const d = new THREE.Vector3(...axis.direction).normalize();
    const [u, w] = basis(d);
    const along = points.map((p) => p.dot(d));
    const extent: [number, number] = [Math.min(...along), Math.max(...along)];
    const [low, high] = blockRange(puzzle, turn.axis, turn.layers, extent);
    const inBlock = points.filter((_, i) => along[i]! >= low - 1e-6 && along[i]! <= high + 1e-6);
    const outline = inBlock.map((p): [number, number] => [p.dot(u), p.dot(w)]);
    const centre = d.clone().multiplyScalar((low + high) / 2);
    // Clockwise seen from the tip turns by a negative angle about the axis (the view's convention).
    const steps = ((turn.amount % axis.order) + axis.order) % axis.order;
    const isFocus = focus !== undefined;
    const group = new THREE.Group();
    const label = labelSprite(mark.label, radius * (isFocus ? 0.2 : 0.14), isFocus);
    group.add(label);
    if (isFocus) {
      // The layers the move turns, as a translucent band round them.
      const reach = Math.max(...outline.map(([x, y]) => Math.hypot(x, y)), radius * 0.2);
      const band = new THREE.Mesh(
        new THREE.CylinderGeometry(reach * 1.02, reach * 1.02, Math.max(high - low, 1e-3), 64, 1, true),
        new THREE.MeshBasicMaterial({
          color: GUIDE_COLOUR,
          transparent: true,
          opacity: 0.22,
          side: THREE.DoubleSide,
          depthWrite: false,
          toneMapped: false,
        }),
      );
      band.position.copy(centre);
      band.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), d);
      band.renderOrder = 5;
      group.add(band);
    }
    return {
      group,
      axis: d,
      u,
      w,
      centre,
      outline,
      sign: steps <= axis.order / 2 ? -1 : 1,
      gap: radius * 0.07,
      thickness: radius * 0.018,
      material,
      label,
      angle: NaN,
    };
  });
}

/**
 * Bends a guide's arc round the outline of its layers, centred on `angle` round the axis: each
 * point lies just outside the outline's supporting line in its direction, so the arc hugs the
 * puzzle instead of circling far out.
 */
function shapeGuide(guide: Guide, angle: number): void {
  const { u, w, centre, outline, sign, gap, thickness } = guide;
  const support = (theta: number) =>
    Math.max(...outline.map(([x, y]) => x * Math.cos(theta) + y * Math.sin(theta)), 0) + gap;
  const at = (theta: number) => {
    const r = support(theta);
    return centre.clone().addScaledVector(u, r * Math.cos(theta)).addScaledVector(w, r * Math.sin(theta));
  };
  // The turn goes from start to end: towards smaller angles when clockwise from the tip.
  const start = angle - (sign * ARC_SPAN) / 2;
  const end = angle + (sign * ARC_SPAN) / 2;
  const curve = new THREE.CatmullRomCurve3(
    Array.from({ length: ARC_POINTS }, (_, i) => at(start + ((end - start) * i) / (ARC_POINTS - 1))),
  );
  guide.arc?.geometry.dispose();
  guide.head?.geometry.dispose();
  guide.arc?.removeFromParent();
  guide.head?.removeFromParent();
  const arc = new THREE.Mesh(new THREE.TubeGeometry(curve, 64, thickness, 8, false), guide.material);
  arc.renderOrder = 10;
  // The arrowhead at the end, pointing along the turn.
  const tip = curve.getPoint(1);
  const tangent = curve.getTangent(1).normalize();
  const head = new THREE.Mesh(new THREE.ConeGeometry(thickness * 3, thickness * 7, 16), guide.material);
  head.position.copy(tip).addScaledVector(tangent, thickness * 2.5);
  head.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), tangent);
  head.renderOrder = 10;
  guide.group.add(arc, head);
  guide.arc = arc;
  guide.head = head;
  // The name just beyond the arrowhead, a little further out.
  const outward = tip.clone().sub(centre).normalize();
  guide.label.position.copy(tip).addScaledVector(tangent, thickness * 10).addScaledVector(outward, gap * 1.2);
  guide.angle = angle;
}

/**
 * Bends each guide towards `towards` (from the centre: the viewer, a little above): an arc is only
 * read where it is seen. A guide is only reshaped once the viewer has moved round its axis.
 */
export function faceGuides(guides: readonly Guide[], towards: THREE.Vector3): void {
  for (const guide of guides) {
    const x = towards.dot(guide.u);
    const y = towards.dot(guide.w);
    // Looking straight down the axis, any side will do: keep the one it has.
    const angle = Math.hypot(x, y) < 1e-4 ? (Number.isNaN(guide.angle) ? 0 : guide.angle) : Math.atan2(y, x);
    const moved = Math.abs(Math.atan2(Math.sin(angle - guide.angle), Math.cos(angle - guide.angle)));
    if (Number.isNaN(guide.angle) || moved > RESHAPE_ANGLE) shapeGuide(guide, angle);
  }
}

/** Frees what the guides hold on the GPU. */
export function disposeGuides(guides: readonly Guide[]): void {
  const materials = new Set<THREE.Material>();
  for (const guide of guides) {
    guide.group.traverse((o) => {
      // A sprite's geometry is shared by every sprite Three.js draws: only its material is ours.
      if (o instanceof THREE.Mesh) o.geometry.dispose();
      if (o instanceof THREE.Mesh || o instanceof THREE.Sprite) materials.add(o.material as THREE.Material);
    });
    guide.group.removeFromParent();
  }
  for (const m of materials) {
    if (m instanceof THREE.SpriteMaterial) m.map?.dispose();
    m.dispose();
  }
}
