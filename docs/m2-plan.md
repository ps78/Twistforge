# M2 plan — play a cube

**Status: 2026-11-06, built.** Milestone M2 of [design.md](design.md#milestones): a Three.js
renderer at the realism bar, drag-to-turn, animation, scramble and undo, for every cube from
2×2×2 to 10×10×10.

## What M2 delivers

| Where | What |
| --- | --- |
| `engine/core/src/compile.rs` | Each piece's **cell**: the convex solid it occupies, as polygons, each one either a sticker or a cut. The renderer builds meshes from it instead of deriving geometry. |
| `engine/core/src/notation.rs` | `name_turn`: the canonical SiGN name of any turn (axis, layers, amount), so a drag gets a name without the front end knowing the notation. |
| `engine/core/src/scramble.rs` | Random-move scrambles: no two moves in a row on one axis, blocks of up to half the layers from either end. The length comes from the definition. |
| `engine/core/src/protocol.rs` | `scramble` job; `algorithm` takes structured `turns` after its `moves` and answers with every move as a turn plus its name; the compiled puzzle carries `cell` per piece and `scrambleLength`; the last compiled puzzle is cached per thread. |
| `ui/packages/runtime/` | `@twistforge/runtime`: state, applying layer moves, which pieces a layer holds, turn inversion, an undo/redo history. Tiny, no search, no notation. |
| `ui/packages/render/` | `@twistforge/render`: piece meshes (rounded bodies, inset sticker tiles), the scene (image-based light, soft shadows), the animation queue, and the pure drag → turn picker. |
| `ui/apps/twistforge/` | The Play page (size, scramble, undo, redo, reset, notation input, history, solved) and the old bridge check as a Status page. |

## Who does what

The engine stays the only source of truth for what a puzzle *is* and for its notation:

- **Geometry**: the engine sends each piece's cell. The renderer rounds and insets it (a mesh
  operation) but never cuts the solid itself.
- **Notation**: text goes to the engine and comes back as turns `{axis, layers, amount}` with
  their canonical names; a drag's turn is named the same way. The front end handles turns only.
- **Solved**: after every move the page asks the engine, sending the turns since solved. "Solved"
  stays defined by appearance, in one place.
- **State**: the TypeScript runtime applies the compiled layer moves to its own copy of the state,
  because the renderer must know at once which pieces a layer holds. Its tests replay random
  sequences through the real WASM engine and require the same state.

Quick requests (compile, parse, name, scramble, solved) go to one long-lived engine worker, in
order. Long jobs (counting states, later solving) keep a worker each, as before.

## Meshes

A piece is the cell, shrunk by the gap plus the rounding radius, then grown by a sphere of that
radius: flat faces, cylindrical strips along the edges and spherical patches at the vertices.
That is exact for any convex cell, so cubes, cuboids, pyraminx and megaminx pieces all come out of
one function. Edge strips and vertex patches use the same normalised interpolation, so they meet
without cracks. Stickers are the sticker polygon inset by a margin, rounded by the same
shrink-and-grow trick in the plane, and extruded into a thin tile standing proud of the body.

Sizes scale with the puzzle's smallest cell, so a 10×10×10 looks like a small 3×3×3, not like a
3×3×3 with thin gaps.

## Turning

- **Animation**: a turn rotates its layer's meshes about the axis with an ease-in-out curve. Turns
  queue; a long queue (a scramble) plays faster so it finishes in about two seconds.
- **Drag**: on a sticker or piece, every axis gives a candidate: the layer the piece is in, and
  the screen direction its touched point moves when that layer turns. Axes nearly parallel to the
  touched surface are skipped (they would spin the face under the finger). The candidate whose
  direction best matches the drag wins; the layer then follows the finger and snaps to the
  nearest step on release. Drags off the puzzle orbit the camera.
- **Keyboard**: face letters (and `x y z`, slices) turn clockwise, with Shift anticlockwise,
  through the engine's notation; Ctrl+Z undo, Ctrl+Y or Ctrl+Shift+Z redo.

Every body goes into one `THREE.BatchedMesh` and every sticker into another, so the whole puzzle
is two draw calls (four with the shadow pass, five with the contact shadow under it), whatever its
size. A turn only rewrites the instance matrices of the pieces it moves.

## Results

On the owner's desktop, in the desktop app's browser pane (vsync at 240 Hz):

| | 3×3×3 | 10×10×10 |
| --- | --- | --- |
| Compile, with cells (`cargo bench`) | 260 µs (85 µs without) | 4.9 ms (1.4 ms without) |
| Compiled puzzle as JSON | 40 KB | 562 KB |
| Triangles | 25 000 | 248 000 |
| Draw calls | 5 | 5 |
| Main-thread time per frame | 0.1 ms | 0.1–0.2 ms |
| Frame rate while scrambling | 240 fps | 240 fps, worst frame 4 ms |

Checked by hand in the browser: scrambling and then typing the inverse scramble ends solved on
screen and by the engine, on the 3×3×3 (25 moves) and the 10×10×10 (160 moves); dragging the
front right column up turns `R`; keys, undo and redo; the phone layout in light and dark.

The tests: the runtime's state against the engine's for random turns on 2, 3, 4, 5 and 7 layers;
the drag picker on a 3×3×3 seen from the front (which axis and layer, which way, after a whole
rotation too); bodies closed, wound outwards and within 1.5 % of Steiner's volume for a rounded
box; tiles inside their sticker and clear of the rounded edge; every turn of 2…7 layers named and
read back as itself; scrambles reproducible, with no axis twice in a row.

Not verified: a real phone (touch drags, GPU time), and installing the PWA (as in M0).

## Not in M2

Random-state scrambles (they need the M3 solvers), timed solves and solution playback (M3),
ambient occlusion and level of detail (measured below; added when a budget says so), and other
families (M4).
