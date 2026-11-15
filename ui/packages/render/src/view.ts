// The 3D view of one puzzle: meshes from the compiled cells, image-based light and soft shadows,
// a queue of animated turns, and drag to turn.
//
// The view keeps its own copy of the state (through @twistforge/runtime) because it must know,
// the moment a turn starts, which pieces that layer holds. Each piece's mesh carries the rotation
// that took it from home to where it is now, so a turn is a rotation of some meshes and nothing
// is rebuilt. Rendering happens only when something changed.

import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import type { CellFace, CompiledPuzzle, Turn } from "@twistforge/engine";
import { applyTurn, cloneState, isBlocked, isLayerStuck, layersOf, makeTurn, piecesInLayers, solvedState, type PuzzleState } from "@twistforge/runtime";
import { addGrain, type GrainScale } from "./grain";
import { curvedTile, fusedBridges, merge, roundedCell, stickerTile, styleFor, styleSize, surfaces, type MeshData } from "./mesh";
import {
  chooseCandidate,
  clickTurn,
  dragAngle,
  dragCandidates,
  snapSteps,
  type DragCandidate,
  type Screen,
} from "./pick";
import { buildGuides, disposeGuides, faceGuides, type Guide, type NotationMark } from "./guides";
import { length, type Vec3 } from "./vec";

/** What the page hears from the view. */
export interface PuzzleViewOptions {
  /** A drag turned a layer. The view has applied it already; the page only records it. */
  onTurn?: (turn: Turn) => void;
  /** A drag or click asked for a turn a piece blocks (a jamming puzzle). Nothing moved. */
  onBlocked?: (turn: Turn) => void;
}

/** What the renderer drew last frame, for the draw-call budget. */
export interface ViewStats {
  pieces: number;
  drawCalls: number;
  triangles: number;
  /** Main-thread milliseconds per rendered frame (a running average): the CPU side only. */
  renderMs: number;
}

/** A quarter turn takes this long at speed 1. */
const QUARTER_TURN_MS = 190;

/** A drag becomes a turn once it has moved this far, in CSS pixels. */
const DRAG_THRESHOLD = 7;

/** A layer turning on screen: which pieces, between which angles, over what time. */
interface Animation {
  axis: number;
  pieces: number[];
  /** Radians clockwise from the tip. */
  from: number;
  to: number;
  start: number;
  duration: number;
  easing: (t: number) => number;
  /** The turn to record when it ends, if it turns anything. */
  commit?: Turn;
  /** Whether a drag made it, so the page is told. */
  dragged: boolean;
}

/**
 * A pointer held on a piece: where it went down, and once it has moved far enough, the layer it
 * turns.
 */
interface Drag {
  pointer: number;
  start: Screen;
  piece: number;
  point: Vec3;
  normal: Vec3;
  /**
   * The layer the drag turns, and the block that turns with it (`layers`: wider than the layer
   * when it carries pieces held only through it); `blocked` when a piece lies across its cut, so
   * nothing moves.
   */
  chosen?: { candidate: DragCandidate; layers: [number, number]; pieces: number[]; angle: number; blocked?: boolean };
}

/** A Three.js geometry from mesh data, with a colour per vertex if given. */
function geometryOf(data: MeshData, colours?: number[]): THREE.BufferGeometry {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(data.positions, 3));
  geometry.setAttribute("normal", new THREE.Float32BufferAttribute(data.normals, 3));
  if (colours) geometry.setAttribute("color", new THREE.Float32BufferAttribute(colours, 3));
  geometry.setIndex(data.indices);
  return geometry;
}

/** A soft round shadow: dark in the middle, fading to nothing at the rim. */
function contactShadow(): THREE.Texture {
  const size = 128;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const g = canvas.getContext("2d")!;
  const gradient = g.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
  gradient.addColorStop(0, "rgba(0,0,0,0.5)");
  gradient.addColorStop(0.45, "rgba(0,0,0,0.28)");
  gradient.addColorStop(1, "rgba(0,0,0,0)");
  g.fillStyle = gradient;
  g.fillRect(0, 0, size, size);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

/** Cubic ease in and out, for turns that play by themselves. */
const easeInOut = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
/** Cubic ease out, for a dragged layer that snaps from where the finger left it. */
const easeOut = (t: number) => 1 - (1 - t) ** 3;

/**
 * One puzzle drawn with Three.js into a container: it plays turns from a queue, turns layers by
 * drag or click, and tells the page through {@link PuzzleViewOptions}.
 */
export class PuzzleView {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly camera = new THREE.PerspectiveCamera(32, 1, 0.1, 100);
  private readonly controls: OrbitControls;
  private readonly root = new THREE.Group();
  private readonly ground: THREE.Mesh;
  private readonly light = new THREE.DirectionalLight(0xffffff, 1.7);
  /**
   * The light, its target and the ground, turned with the camera so the lighting stays where it
   * is relative to the viewer: orbiting reads as the puzzle turning in front of a fixed lamp. Its
   * rotation is the camera's rotation away from where {@link frameCamera} put it.
   */
  private readonly rig = new THREE.Group();
  /** The inverse of the camera's rotation when it was framed: the rig's identity pose. */
  private readonly homeView = new THREE.Quaternion();
  /** Satin plastic: rough enough that highlights spread, with only a trace of lacquer. */
  private readonly body = new THREE.MeshPhysicalMaterial({
    color: 0x131417,
    roughness: 0.62,
    metalness: 0,
    clearcoat: 0.12,
    clearcoatRoughness: 0.5,
  });
  /** Stickers a little smoother than the body, as printed vinyl is, but no longer glassy. */
  private readonly sticker = new THREE.MeshPhysicalMaterial({
    vertexColors: true,
    roughness: 0.48,
    metalness: 0,
    clearcoat: 0.25,
    clearcoatRoughness: 0.3,
  });
  /** The grain's size for the puzzle shown (see {@link addGrain}). */
  private readonly grainScale: GrainScale = { value: 1 };
  private readonly resize: ResizeObserver;
  private readonly raycaster = new THREE.Raycaster();
  private frame = 0;
  private dirty = true;

  private puzzle: CompiledPuzzle | undefined;
  private state: PuzzleState = { orbits: [] };
  /** Bodies and stickers, one batch each: four draw calls (shadows included) for any puzzle. */
  private batches: THREE.BatchedMesh[] = [];
  /** Per batch, the instance that draws each piece (-1 for none). */
  private instances: number[][] = [];
  /** Per batch, the piece each instance draws. */
  private pieceOf: number[][] = [];
  /** Each piece's rotation from home, between turns. */
  private resting: THREE.Quaternion[] = [];
  private readonly matrix = new THREE.Matrix4();
  private axes: THREE.Vector3[] = [];
  /**
   * Turns waiting to play. `duration` fixes one's time; `steady` plays it at the speed setting as
   * it is when the turn starts, and never hurried by the turns queued behind it.
   */
  private queue: { turn: Turn; duration?: number; steady?: boolean }[] = [];
  private current: Animation | undefined;
  private drag: Drag | undefined;
  private speed = 1;
  private lastStats: ViewStats = { pieces: 0, drawCalls: 0, triangles: 0, renderMs: 0 };
  private renderMs = 0;
  /** The notation guides shown, and what they were built from (rebuilt when the puzzle changes). */
  private guides: Guide[] = [];
  private notation: { marks: NotationMark[]; focus?: string } | null = null;

  /** Sets up the renderer, light, ground and controls in `container` and starts the frame loop. */
  constructor(
    private readonly container: HTMLElement,
    private readonly options: PuzzleViewOptions = {},
  ) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    this.renderer.setPixelRatio(Math.min(globalThis.devicePixelRatio || 1, 2));
    this.renderer.toneMapping = THREE.NeutralToneMapping;
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFShadowMap;
    const canvas = this.renderer.domElement;
    canvas.style.touchAction = "none";
    canvas.style.display = "block";
    container.appendChild(canvas);

    // Image-based light from a procedural room: no file to fetch, nothing cross-origin.
    const pmrem = new THREE.PMREMGenerator(this.renderer);
    this.scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    this.scene.environmentIntensity = 0.85;
    pmrem.dispose();
    addGrain(this.body, this.grainScale, { bump: 0.09, roughness: 0.15 });
    addGrain(this.sticker, this.grainScale, { bump: 0.04, roughness: 0.1 });

    this.light.castShadow = true;
    this.light.shadow.mapSize.set(2048, 2048);
    this.light.shadow.radius = 4;
    // The light's shadows fall on the pieces themselves (into the gaps, across a turning layer).
    // Under the puzzle a soft contact shadow does better than a cast one, which seen at a
    // grazing angle reads as a dark plinth. Light, target and ground ride on the rig, which
    // follows the camera (see followCamera); the puzzle stays put at the origin.
    this.ground = new THREE.Mesh(
      new THREE.PlaneGeometry(1, 1),
      new THREE.MeshBasicMaterial({ map: contactShadow(), transparent: true, depthWrite: false, toneMapped: false }),
    );
    this.ground.rotation.x = -Math.PI / 2;
    this.ground.renderOrder = -1;
    this.rig.add(this.light, this.light.target, this.ground);
    this.scene.add(this.rig, this.root);

    // Registered before the controls, so a drag that starts on a piece can switch them off
    // before they see the event.
    canvas.addEventListener("pointerdown", this.onPointerDown);
    canvas.addEventListener("pointermove", this.onPointerMove);
    canvas.addEventListener("pointerup", this.onPointerUp);
    canvas.addEventListener("pointercancel", this.onPointerUp);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.enablePan = false;
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.12;
    this.controls.rotateSpeed = 0.8;
    this.controls.addEventListener("change", () => (this.dirty = true));

    this.resize = new ResizeObserver(() => this.fit());
    this.resize.observe(container);
    this.fit();
    this.frame = requestAnimationFrame(this.tick);
  }

  /** Shows a puzzle, solved, and frames the camera on it. */
  setPuzzle(puzzle: CompiledPuzzle): void {
    this.queue = [];
    this.current = undefined;
    this.endDrag();
    this.clearMeshes();
    this.puzzle = puzzle;
    this.axes = puzzle.axes.map((a) => new THREE.Vector3(...a.direction));
    const size = styleSize(puzzle);
    const style = styleFor(size, puzzle.pieces.length);
    // About sixty grains across the smallest piece, whatever the puzzle's size.
    this.grainScale.value = 60 / size;
    const colours = puzzle.faces.map((f) => new THREE.Color(f.colour));
    let radius = 0;
    const bodies: THREE.BufferGeometry[] = [];
    const tiles: (THREE.BufferGeometry | null)[] = [];
    // Fused neighbours (a bandaged puzzle) get bridges across the gaps between them, carried by
    // the group's first piece: they always turn together, so it never shows which one carries it.
    const bridges = puzzle.pieces.map((): CellFace[][] => []);
    for (const group of puzzle.jamming?.bandages ?? []) {
      bridges[group[0]!]!.push(...fusedBridges(group.map((id) => puzzle.pieces[id]!.cell)));
    }
    puzzle.pieces.forEach((piece, id) => {
      for (const f of piece.cell) for (const v of f.vertices) radius = Math.max(radius, length(v));
      const cells = [piece.cell, ...bridges[id]!];
      bodies.push(geometryOf(cells.map((cell) => roundedCell(cell, style)).reduce(merge)));
      let tile: MeshData = { positions: [], normals: [], indices: [] };
      const colour: number[] = [];
      for (const cell of cells) {
        // A flat sticker is a tile on its face; the facets of a curved surface are one sticker.
        for (const surface of surfaces(cell, (s) => puzzle.faces[puzzle.stickers[s]!.face]!.colour)) {
          const first = cell[surface[0]!]!;
          const one = surface.length === 1 ? stickerTile(first, style) : curvedTile(cell, surface, style);
          const c = colours[puzzle.stickers[first.sticker!]!.face]!;
          for (let i = 0; i < one.positions.length / 3; i++) colour.push(c.r, c.g, c.b);
          tile = merge(tile, one);
        }
      }
      tiles.push(tile.indices.length > 0 ? geometryOf(tile, colour) : null);
      this.resting.push(new THREE.Quaternion());
    });
    const sets: [(THREE.BufferGeometry | null)[], THREE.Material][] = [
      [bodies, this.body],
      [tiles, this.sticker],
    ];
    for (const [list, material] of sets) {
      const present = list.filter((g): g is THREE.BufferGeometry => g !== null);
      const vertices = present.reduce((n, g) => n + g.getAttribute("position").count, 0);
      const indices = present.reduce((n, g) => n + g.getIndex()!.count, 0);
      const batch = new THREE.BatchedMesh(Math.max(present.length, 1), Math.max(vertices, 1), Math.max(indices, 1), material);
      // Pieces only rotate about the centre, so the batch's own bounds always hold, and
      // opaque pieces need no sorting.
      batch.sortObjects = false;
      batch.perObjectFrustumCulled = false;
      batch.castShadow = true;
      batch.receiveShadow = true;
      const instances: number[] = [];
      const pieceOf: number[] = [];
      list.forEach((g, piece) => {
        if (!g) {
          instances.push(-1);
          return;
        }
        const id = batch.addInstance(batch.addGeometry(g));
        instances.push(id);
        pieceOf[id] = piece;
        g.dispose();
      });
      this.root.add(batch);
      this.batches.push(batch);
      this.instances.push(instances);
      this.pieceOf.push(pieceOf);
    }
    this.state = solvedState(puzzle);
    this.restSolved();

    // Light and shadow sized to the puzzle; the ground just below its lowest reach.
    this.ground.position.y = -radius * 1.2;
    this.ground.scale.setScalar(radius * 3.2);
    this.light.position.set(radius * 2.2, radius * 4, radius * 2.8);
    const shadow = this.light.shadow.camera;
    shadow.left = shadow.bottom = -radius * 1.6;
    shadow.right = shadow.top = radius * 1.6;
    shadow.near = 0.1;
    shadow.far = radius * 12;
    shadow.updateProjectionMatrix();
    this.light.shadow.normalBias = style.gap;
    this.frameCamera(radius);
    // Marks name turns of the puzzle they were read for: a new puzzle drops them.
    this.showNotation(null);
    this.dirty = true;
  }

  /**
   * Shows what moves' names mean: an arc round each one's axis at its layers, turning the way it
   * turns, labelled with its name. With `focus`, only that one, with its layers as a band. `null`
   * hides them. The marks come from the engine reading the names, so the notation stays its own.
   */
  showNotation(marks: NotationMark[] | null, focus?: string): void {
    disposeGuides(this.guides);
    this.guides = [];
    this.notation = marks && marks.length > 0 ? { marks, focus } : null;
    if (this.notation && this.puzzle) {
      this.guides = buildGuides(this.puzzle, this.notation.marks, focus);
      for (const guide of this.guides) this.scene.add(guide.group);
    }
    this.dirty = true;
  }

  /** Puts every piece home at once, dropping queued turns and any drag in progress. */
  reset(): void {
    this.queue = [];
    this.current = undefined;
    this.endDrag();
    if (!this.puzzle) return;
    this.state = solvedState(this.puzzle);
    this.restSolved();
    this.dirty = true;
  }

  /**
   * Rests every piece in its solved pose and draws it there: home, but on a ghost puzzle solved
   * with layers off the grid, the pieces of those layers turned out of the compiled grid state.
   */
  private restSolved(): void {
    const jam = this.puzzle?.jamming;
    this.resting.forEach((q, piece) => {
      const pose = jam?.solved?.[piece] ?? 0;
      if (pose === 0) {
        q.identity();
      } else {
        const [a, b, c, d, e, f, g, h, i] = jam!.poses[pose]!;
        q.setFromRotationMatrix(new THREE.Matrix4().set(a!, b!, c!, 0, d!, e!, f!, 0, g!, h!, i!, 0, 0, 0, 0, 1));
      }
      this.place(piece, q);
    });
  }

  /** Queues an animated turn. `duration` overrides the speed setting for this one. */
  play(turn: Turn, duration?: number): void {
    this.queue.push({ turn, duration });
  }

  /** Queues turns to play within about `totalMs` (a jump through a short solution). */
  playAll(turns: readonly Turn[], totalMs: number): void {
    const each = Math.max(totalMs / Math.max(turns.length, 1), 16);
    for (const turn of turns) this.play(turn, each);
  }

  /**
   * Plays turns one by one at the speed setting, like turns made by hand (a scramble). Whatever is
   * still queued is finished at once first, so a second scramble does not wait for the first. A
   * long queue would otherwise hurry itself; these turns do not, and each reads the speed as it
   * starts, so moving the speed control while they play changes their pace at once.
   */
  playSteadily(turns: readonly Turn[]): void {
    this.flush();
    this.dirty = true;
    for (const turn of turns) this.queue.push({ turn, steady: true });
  }

  /** Applies turns at once, after finishing whatever is queued. */
  jump(turns: readonly Turn[]): void {
    this.flush();
    for (const turn of turns) this.settleAtOnce(turn);
    this.dirty = true;
  }

  /**
   * The first of `turns` that would be blocked, played in order after the turns already queued,
   * or -1 when none is. Only a jamming puzzle blocks: a piece across one of the cuts.
   */
  firstBlocked(turns: readonly Turn[]): number {
    const puzzle = this.puzzle;
    if (!puzzle?.jamming) return -1;
    const ahead = cloneState(this.state);
    const pending = [...(this.current?.commit ? [this.current.commit] : []), ...this.queue.map((q) => q.turn)];
    for (const t of pending) if (!isBlocked(puzzle, ahead, t)) applyTurn(puzzle, ahead, t);
    for (let i = 0; i < turns.length; i++) {
      if (isBlocked(puzzle, ahead, turns[i]!)) return i;
      applyTurn(puzzle, ahead, turns[i]!);
    }
    return -1;
  }

  /** Whether turns are playing or waiting. */
  get busy(): boolean {
    return this.current !== undefined || this.queue.length > 0;
  }

  /** Animation speed: 1 is normal, 2 twice as fast. */
  setSpeed(speed: number): void {
    this.speed = Math.max(speed, 0.05);
  }

  /** What the last frame cost. */
  stats(): ViewStats {
    return this.lastStats;
  }

  /** Stops rendering and frees everything the view made. */
  dispose(): void {
    cancelAnimationFrame(this.frame);
    this.resize.disconnect();
    this.controls.dispose();
    this.clearMeshes();
    disposeGuides(this.guides);
    this.body.dispose();
    this.sticker.dispose();
    this.ground.geometry.dispose();
    const ground = this.ground.material as THREE.MeshBasicMaterial;
    ground.map?.dispose();
    ground.dispose();
    this.scene.environment?.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  // --- Turns ----------------------------------------------------------------------------------

  /** The angle a turn ends at, in radians clockwise from the tip. */
  private turnAngle(turn: Turn): number {
    return (turn.amount * 2 * Math.PI) / this.puzzle!.axes[turn.axis]!.order;
  }

  /** The pieces a turn moves, read from the state before it. */
  private layerPieces(turn: Turn): number[] {
    return piecesInLayers(this.puzzle!, this.state, turn.axis, turn.layers, turn.amount);
  }

  /** The shortest way round: three quarter turns animate as one back. */
  private shortest(turn: Turn): number {
    const order = this.puzzle!.axes[turn.axis]!.order;
    const steps = turn.amount % order;
    return (((steps > order / 2 ? steps - order : steps) * 2 * Math.PI) / order);
  }

  /** The rotation by `angle` clockwise about an axis, seen from its tip. */
  private rotation(axis: number, angle: number): THREE.Quaternion {
    return new THREE.Quaternion().setFromAxisAngle(this.axes[axis]!, -angle);
  }

  /** Ends a turn: the pieces rest at their new rotation and the state moves on. */
  private settle(turn: Turn | undefined, angle: number, pieces: number[], axis = turn?.axis ?? 0): void {
    const r = this.rotation(axis, angle);
    for (const piece of pieces) this.place(piece, this.resting[piece]!.premultiply(r).normalize());
    if (turn && this.puzzle) applyTurn(this.puzzle, this.state, turn);
  }

  /** Makes a turn without animating it; one that is blocked is dropped. */
  private settleAtOnce(turn: Turn): void {
    if (this.puzzle && isBlocked(this.puzzle, this.state, turn)) return;
    this.settle(turn, this.turnAngle(turn), this.layerPieces(turn));
  }

  /** Finishes the running turn and makes every queued one at once, so the view catches up. */
  private flush(): void {
    if (this.current) this.finish(this.current);
    for (const { turn } of this.queue) this.settleAtOnce(turn);
    this.queue = [];
  }

  /** Ends an animation: settles its pieces, and tells the page of a turn a drag made. */
  private finish(animation: Animation): void {
    this.current = undefined;
    this.settle(animation.commit, animation.to, animation.pieces, animation.axis);
    if (animation.commit && animation.dragged) this.options.onTurn?.(animation.commit);
    this.dirty = true;
  }

  /**
   * Starts the next queued turn that is not blocked, timed by its size, the speed and the queue.
   */
  private startNext(now: number): void {
    let next = this.queue.shift();
    // The page checks turns before queueing them; one that is blocked anyway is dropped.
    while (next && this.puzzle && isBlocked(this.puzzle, this.state, next.turn)) next = this.queue.shift();
    if (!next || !this.puzzle) return;
    const quarters = Math.abs(this.shortest(next.turn)) / (Math.PI / 2);
    const normal = (QUARTER_TURN_MS * Math.sqrt(Math.max(quarters, 1))) / this.speed;
    // A queue that builds up (keys pressed fast) plays faster rather than lagging behind; steady
    // turns (a scramble) keep the pace the speed setting gives.
    const hurry = next.steady ? 1 : Math.max(1, this.queue.length / 2);
    this.current = {
      axis: next.turn.axis,
      pieces: this.layerPieces(next.turn),
      from: 0,
      to: this.shortest(next.turn),
      start: now,
      duration: next.duration ?? normal / hurry,
      easing: easeInOut,
      commit: next.turn,
      dragged: false,
    };
  }

  /** Draws some pieces turned part of the way, from where they rest. */
  private showAngle(axis: number, pieces: number[], angle: number): void {
    const r = this.rotation(axis, angle);
    const q = new THREE.Quaternion();
    for (const piece of pieces) this.place(piece, q.copy(this.resting[piece]!).premultiply(r));
    this.dirty = true;
  }

  /** Draws a piece at a rotation from home. */
  private place(piece: number, rotation: THREE.Quaternion): void {
    this.matrix.makeRotationFromQuaternion(rotation);
    this.batches.forEach((batch, b) => {
      const id = this.instances[b]![piece]!;
      if (id >= 0) batch.setMatrixAt(id, this.matrix);
    });
  }

  /** One frame: starts or advances the animation, and renders only if something changed. */
  private readonly tick = (now: number) => {
    this.frame = requestAnimationFrame(this.tick);
    if (!this.current && !this.drag) this.startNext(now);
    const a = this.current;
    if (a) {
      const t = a.duration <= 0 ? 1 : Math.min((now - a.start) / a.duration, 1);
      if (t >= 1) {
        this.finish(a);
        if (!this.drag) this.startNext(now);
      } else {
        this.showAngle(a.axis, a.pieces, a.from + (a.to - a.from) * a.easing(t));
      }
    }
    if (this.controls.update()) this.dirty = true;
    if (this.dirty) {
      this.dirty = false;
      this.followCamera();
      if (this.guides.length > 0) faceGuides(this.guides, this.guideDirection());
      const started = performance.now();
      this.renderer.render(this.scene, this.camera);
      const info = this.renderer.info.render;
      // A running average, so the number shown is steady enough to read.
      this.renderMs = this.renderMs * 0.9 + (performance.now() - started) * 0.1;
      this.lastStats = {
        pieces: this.resting.length,
        drawCalls: info.calls,
        triangles: info.triangles,
        renderMs: this.renderMs,
      };
    }
  };

  /** Where the guides' arcs face: towards the viewer and a little above, where arcs read best. */
  private guideDirection(): THREE.Vector3 {
    const up = new THREE.Vector3(0, 1, 0).applyQuaternion(this.camera.quaternion);
    return this.camera.position.clone().normalize().addScaledVector(up, 0.45);
  }

  // --- Drag to turn ---------------------------------------------------------------------------

  /** A pointer's position in CSS pixels from the canvas's top left. */
  private screenOf(event: PointerEvent): Screen {
    const rect = this.renderer.domElement.getBoundingClientRect();
    return [event.clientX - rect.left, event.clientY - rect.top];
  }

  /** Where a point in the scene appears on the canvas, in CSS pixels. */
  private project = (p: Vec3): Screen => {
    const v = new THREE.Vector3(...p).project(this.camera);
    const rect = this.renderer.domElement.getBoundingClientRect();
    return [((v.x + 1) / 2) * rect.width, ((1 - v.y) / 2) * rect.height];
  };

  /**
   * Starts a drag when the pointer goes down on a piece, taking the pointer from the orbit
   * controls.
   */
  private readonly onPointerDown = (event: PointerEvent) => {
    if (!this.puzzle || this.drag || this.busy || (event.pointerType === "mouse" && event.button !== 0)) return;
    const [x, y] = this.screenOf(event);
    const rect = this.renderer.domElement.getBoundingClientRect();
    this.raycaster.setFromCamera(new THREE.Vector2((x / rect.width) * 2 - 1, 1 - (y / rect.height) * 2), this.camera);
    const hit = this.raycaster.intersectObjects(this.batches, false)[0];
    const b = this.batches.indexOf(hit?.object as THREE.BatchedMesh);
    if (!hit?.face || hit.batchId === undefined || b < 0) return;
    // The face normal is in the piece's own frame; its instance rotation turns it to where
    // the piece is now.
    this.batches[b]!.getMatrixAt(hit.batchId, this.matrix);
    const normal = hit.face.normal.clone().transformDirection(this.matrix);
    this.drag = {
      pointer: event.pointerId,
      start: [x, y],
      piece: this.pieceOf[b]![hit.batchId]!,
      point: [hit.point.x, hit.point.y, hit.point.z],
      normal: [normal.x, normal.y, normal.z],
    };
    this.controls.enabled = false;
    this.renderer.domElement.setPointerCapture(event.pointerId);
  };

  /** Picks the layer once the drag has gone far enough, then turns it with the pointer. */
  private readonly onPointerMove = (event: PointerEvent) => {
    const drag = this.drag;
    if (!drag || event.pointerId !== drag.pointer || !this.puzzle) return;
    const [x, y] = this.screenOf(event);
    const moved: Screen = [x - drag.start[0], y - drag.start[1]];
    if (!drag.chosen) {
      if (Math.hypot(moved[0], moved[1]) < DRAG_THRESHOLD) return;
      // The block the touched piece fills: one layer, or on a jamming puzzle every layer a piece
      // across cuts reaches into (a 3×3×5 cube's thin piece stood upright turns its whole third).
      const gripped = (axis: number) => layersOf(this.puzzle!, this.state, drag.piece, axis);
      const candidate = chooseCandidate(dragCandidates(this.puzzle, drag.point, drag.normal, gripped, this.project), moved);
      if (!candidate) return;
      const { layers } = candidate;
      // How far the drag will turn is not known yet: only a piece across the block's cuts stops it
      // now. Whether the turn it ends on leaves pieces hanging is checked on release.
      if (isLayerStuck(this.puzzle, this.state, candidate.axis, layers)) {
        drag.chosen = { candidate, layers, pieces: [], angle: 0, blocked: true };
        this.options.onBlocked?.({ axis: candidate.axis, layers, amount: 1 });
        return;
      }
      const order = this.puzzle.axes[candidate.axis]!.order;
      // A layer that would strand pieces held only through it carries them along, so they turn
      // with the pointer from the start. Read for a quarter turn; the release checks the amount.
      const block = makeTurn(this.puzzle, this.state, { axis: candidate.axis, layers, amount: 1 })?.layers ?? layers;
      const pieces = piecesInLayers(this.puzzle, this.state, candidate.axis, block, order % 2 === 0 ? order / 2 : 1);
      drag.chosen = { candidate, layers: block, pieces, angle: 0 };
    }
    if (drag.chosen.blocked) return;
    drag.chosen.angle = dragAngle(drag.chosen.candidate, moved);
    this.showAngle(drag.chosen.candidate.axis, drag.chosen.pieces, drag.chosen.angle);
  };

  /**
   * Ends a drag: a click turns the face it was on, a drag snaps to the nearest whole turn, and a
   * turn that cannot be made springs back. A layer that carries pieces held only through it
   * turns as the wider block it makes, and that is the turn recorded.
   */
  private readonly onPointerUp = (event: PointerEvent) => {
    const drag = this.drag;
    if (!drag || event.pointerId !== drag.pointer) return;
    this.endDrag();
    if (!this.puzzle) return;
    if (!drag.chosen) {
      // Released without a drag: a click. On a centre it turns that face, clockwise seen from
      // it, or back with Shift.
      if (event.type === "pointerup") this.clickFace(drag, event.shiftKey);
      return;
    }
    if (drag.chosen.blocked) return;
    const { candidate, layers, angle } = drag.chosen;
    let { pieces } = drag.chosen;
    const order = this.puzzle.axes[candidate.axis]!.order;
    let steps = snapSteps(angle, order);
    const amount = ((steps % order) + order) % order;
    const turn: Turn = { axis: candidate.axis, layers: candidate.layers, amount };
    const made = amount === 0 ? null : makeTurn(this.puzzle, this.state, turn);
    const refused = amount !== 0 && !made;
    if (refused) {
      // It would leave pieces hanging free or bare an inside face: the layer springs back.
      steps = 0;
      this.options.onBlocked?.(turn);
    } else if (made && (made.layers[0] !== layers[0] || made.layers[1] !== layers[1])) {
      // The amount carries other pieces than the drag showed: they join it for the rest.
      pieces = piecesInLayers(this.puzzle, this.state, made.axis, made.layers, made.amount);
    }
    const to = (steps * 2 * Math.PI) / order;
    this.current = {
      axis: candidate.axis,
      pieces,
      from: angle,
      to,
      start: performance.now(),
      duration: Math.min(260, 60 + (Math.abs(to - angle) / (Math.PI / 2)) * QUARTER_TURN_MS) / this.speed,
      easing: easeOut,
      commit: made ?? undefined,
      dragged: true,
    };
  };

  /** Turns the face a clicked centre shows, as if dragged, so the page records it. */
  private clickFace(drag: Drag, back: boolean): void {
    const puzzle = this.puzzle!;
    const turn = clickTurn(puzzle, puzzle.pieces[drag.piece]!.stickers.length, drag.normal, back);
    if (!turn) return;
    if (puzzle.jamming) {
      // The face's layers are the ones the centre lies in now: a shape-shifted face need not be
      // the outer layer, and a centre stood across cuts turns every layer it reaches into.
      turn.layers = layersOf(puzzle, this.state, drag.piece, turn.axis);
      const made = makeTurn(puzzle, this.state, turn);
      if (!made) {
        this.options.onBlocked?.(turn);
        return;
      }
      turn.layers = made.layers;
    }
    const to = this.shortest(turn);
    const quarters = Math.abs(to) / (Math.PI / 2);
    this.current = {
      axis: turn.axis,
      pieces: this.layerPieces(turn),
      from: 0,
      to,
      start: performance.now(),
      duration: (QUARTER_TURN_MS * Math.sqrt(Math.max(quarters, 1))) / this.speed,
      easing: easeInOut,
      commit: turn,
      dragged: true,
    };
    this.dirty = true;
  }

  /** Lets go of the pointer and gives it back to the orbit controls. */
  private endDrag(): void {
    if (this.drag && this.renderer.domElement.hasPointerCapture(this.drag.pointer)) {
      this.renderer.domElement.releasePointerCapture(this.drag.pointer);
    }
    this.drag = undefined;
    this.controls.enabled = true;
  }

  // --- Camera ---------------------------------------------------------------------------------

  private frameRadius = 2;

  /**
   * Points the camera at a puzzle of this radius from the usual corner, at a distance that fits it.
   */
  private frameCamera(radius: number): void {
    this.frameRadius = radius;
    const direction = new THREE.Vector3(0.95, 0.8, 1.5).normalize();
    this.camera.position.copy(direction.multiplyScalar(this.fitDistance(radius)));
    this.camera.lookAt(0, 0, 0);
    this.homeView.copy(this.camera.quaternion).invert();
    this.controls.target.set(0, 0, 0);
    this.controls.minDistance = radius * 1.6;
    this.controls.maxDistance = radius * 8;
    this.controls.update();
  }

  /**
   * Turns the light rig and the room's reflections by the camera's rotation since it was framed,
   * so they keep their place on screen while the camera orbits. Rotating the lights rather than
   * the puzzle leaves the pieces, their turn axes and every pick and projection in world space.
   */
  private followCamera(): void {
    this.rig.quaternion.multiplyQuaternions(this.camera.quaternion, this.homeView);
    this.scene.environmentRotation.setFromQuaternion(this.rig.quaternion);
  }

  /** How far away the camera must be for a sphere of this radius to fit with a margin. */
  private fitDistance(radius: number): number {
    const vertical = THREE.MathUtils.degToRad(this.camera.fov) / 2;
    const horizontal = Math.atan(Math.tan(vertical) * this.camera.aspect);
    return (radius / Math.sin(Math.min(vertical, horizontal))) * 1.2;
  }

  /** Matches the canvas and camera to the container's size. */
  private fit(): void {
    const { clientWidth: w, clientHeight: h } = this.container;
    if (w === 0 || h === 0) return;
    this.renderer.setSize(w, h, false);
    this.renderer.domElement.style.width = `${w}px`;
    this.renderer.domElement.style.height = `${h}px`;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    // Keep the puzzle in frame when the window changes shape, at the distance the user chose
    // or further.
    const needed = this.fitDistance(this.frameRadius);
    if (this.camera.position.length() < needed) this.camera.position.setLength(needed);
    this.dirty = true;
  }

  /** Removes and frees every piece's meshes, before another puzzle is shown. */
  private clearMeshes(): void {
    for (const batch of this.batches) {
      batch.dispose();
      this.root.remove(batch);
    }
    this.batches = [];
    this.instances = [];
    this.pieceOf = [];
    this.resting = [];
  }
}
