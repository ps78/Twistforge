# Twistforge — high-level design

**Status: 2026-11-07. M0 (skeleton), M1 (engine core: cubes), M2 (play a cube) and M3 (solve a cube), except true reduction beyond the 5×5×5, are built, and M4 is started: the Pyraminx from 3 to 10 layers, the Megaminx, Gigaminx, Teraminx and Petaminx, and the octahedra and icosahedra, each turned by faces and by vertices.** This is the map for the whole project, not a
specification of any one part. Every milestone below gets its own `docs/<area>-plan.md` once it is
about to start. Decisions taken along the way go into [decisions.md](decisions.md).

**What it is.** A workshop for twisty puzzles: the Rubik's Cube and its relatives, treated as one
general family instead of a list of special cases. You can **play** any puzzle in a realistic 3D
view, **solve** it (fast, or optimally where that is feasible), **scan** a physical puzzle with the
camera and have it solved, and **build** new variants in a studio: reshape the outer surface,
project images onto it, and later design whole new mechanisms and print them.

---

## Table of contents

- [Scope](#scope)
- [Principles](#principles)
- [The central idea: one puzzle model for everything](#the-central-idea-one-puzzle-model-for-everything)
- [Architecture](#architecture)
- [Components](#components)
  - [1. Puzzle engine](#1-puzzle-engine)
  - [2. Efficient solver](#2-efficient-solver)
  - [3. Optimal solver](#3-optimal-solver)
  - [4. 3D visualization and play](#4-3d-visualization-and-play)
  - [5. Camera scan](#5-camera-scan)
  - [6. Builder studio](#6-builder-studio)
  - [7. Optional: new mechanisms and 3D printing](#7-optional-new-mechanisms-and-3d-printing)
- [Technology stack](#technology-stack)
- [Repository layout](#repository-layout)
- [Testing strategy](#testing-strategy)
- [Milestones](#milestones)
- [Risks](#risks)
- [Open decisions](#open-decisions)
- [Prior art](#prior-art)

---

## Scope

| Family | Range | Notes |
| --- | --- | --- |
| Cubes | 2×2×2 … 10×10×10 | Odd sizes have fixed centres, even sizes do not. |
| Cuboids | x×y×z, each side 2…10 | **Built shape-shifting** (2026-11-08, the owner's choice): every layer turns by a quarter, so a non-square layer leaves the outline, and a turn is blocked while a piece lies across its cut ([jamming puzzles](#jamming-puzzles)). The 180°-only cuboid is the same puzzle turned by half turns and square faces only. **Solved 2026-11-09**, shape first and then colours, and since 2026-11-10 by the free turns where the search over shapes gave up (4×4×6, 3×5×7, …): every size on the scrambles tried since 2026-11-16, the 9×10×10 included, but for about one 2×4×6 scramble in twenty-five ([solvers](#2-efficient-solver)). **Built too: cube-shaped cuboids with squashed layers** (the 3×3×9, WitEden's 3×3×9 II with its white and yellow centres in three strips, C4U's 3×3×5), which do not shift shape: every quarter turn of a regular layer is possible, and the thin slices jam once the puzzle is scrambled. Next: building any such cube in the app (cuts per axis plus regions). |
| Pyraminx | 3 layers (classic) and up: Master (4), Professor (5), … | Tips are trivial pieces but are part of the state. **Built: 3 to 10 layers**, each checked against a published closed formula ([m4-plan.md](m4-plan.md)). |
| Megaminx | Kilominx (2), Megaminx (3), Master Kilominx (4), Gigaminx (5), … Teraminx (7), Petaminx (9) | Even sizes have no fixed centres. **Built: the odd sizes 3, 5, 7, 9**, each checked against a published closed formula. The even ones (Kilominx, Master Kilominx) cannot be described by cuts perpendicular to face axes (their centre pieces meet in the face's middle); they need other axes. |
| Octahedra | Face-turning: Skewb Diamond (2), FTO (3), … ; vertex-turning: Trajber's Octahedron (3), … | **Built: face-turning 2 to 10, vertex-turning 3, 5, 7, 9** (a cube's mechanism; even sizes cut along the solid's edges), each checked against a closed formula and the published figures ([m4-plan.md](m4-plan.md#third-slice-the-octahedra-and-icosahedra-2026-11-07)). Solved by commutators; the Skewb Diamond optimally since 2026-11-14, as a Skewb. |
| Icosahedra | Face-turning (ten axes of order 3), vertex-turning (the Megaminx's six axes) | **Built: face-turning 2 to 5, vertex-turning 2 to 9**, each checked against a closed formula, and solved by commutators: 3-cycles pure relative to an order of the orbits, and twist pairs for the odd vertex-turning tips. |
| Skewbs | The Skewb, Meffert's Skewb Ultimate (the Skewb Diamond is the face-turning octahedron of 2) | **Built 2026-11-14**: four corner axes cut through the centre, in a cube and in a dodecahedron, each matching its published count; solved optimally ([m4-plan.md](m4-plan.md#plan-six-more-puzzles-2026-11-14)). |
| Mirror Blocks | A 3×3×3 in a cube off its centre, one colour | **Built 2026-11-14** as a jamming puzzle that never jams, bare faces showing anywhere; solved by the free turns (a supercube) in about 20 turns ([m4-plan.md](m4-plan.md#mirror-blocks-built-2026-11-14)). The layers are the owner's puzzle's, measured 2026-11-15 (57 mm round a 19 mm centre), in gold. |
| Pocket Cube | Meffert's (Justin Eplett): a 2×2×2 to look at, one corner of eight small cubes, off its centre | **Built 2026-11-14** as a bandaged, jamming 3×3×3 in a cube off its centre (layers s, s, 2s), the small cubes painted apart from the big ones (`paints`); solved optimally from a table of 41 760 states ([m4-plan.md](m4-plan.md#mefferts-pocket-cube-built-2026-11-14)). |
| Square-1 type | The Square-2 (the Square-1 with its corners cut in half) | **Built 2026-11-14** as a jamming puzzle: `U` and `D` by twelfths, the slice by a half, twelve wedges on top and below; the slice never jams, the outline changes. Solved by swapping wedges two pairs at a time, about 150 turns ([m4-plan.md](m4-plan.md#the-square-2-built-2026-11-14)). Next: the Square-1. |
| Bandaged cubes | Any of the above with pieces fused together | Read as **bandaged** (fused pieces block some turns), see [open decisions](#open-decisions). **Built 2026-11-09: the owner's 3×3×3 with one free corner**, played and solved optimally; bandages are fused groups of cells on a jamming definition ([jamming puzzles](#jamming-puzzles)). Next: more models, then building one in the app. |
| Builder variants | Any of the above with a new outer shape or images | Same mechanism, new appearance. |
| New mechanisms | Optional | User-defined cut planes and axes. |

**Out of scope for now:** jumbling puzzles (turns by non-symmetry angles, Helicopter Cube and
similar), shape-shifting puzzles other than the cuboids and the Square-2, sliding puzzles, and anything
that is not a rotation of rigid pieces around fixed axes.

## Principles

1. **One model, many puzzles.** A puzzle is *data*: a solid, a set of cutting planes and the turns
   allowed around each axis. Every family above is a generator of that data, not a code path. A
   feature that works on "the 3×3" but not on the model is a special case. Special cases are
   allowed only as accelerators, see the solvers.
2. **What is solved is decided by what is visible.** Two pieces that look the same can swap without
   the puzzle looking any less solved: the centres of a 4×4, any piece of a plain-colour shape mod.
   A centre whose rotation shows (a picture cube) is unsolved when it is turned. So "solved" is a
   *set* of states, and appearance defines it. The builder changes appearance, so the builder
   changes what the solver must reach.
3. **Correct first, short second, optimal where it is affordable.** Every puzzle gets a solver that
   always finishes. Shorter solutions come from specialised methods layered on top. Optimal
   solutions are offered only where they can be had in reasonable time, and the app says which
   kind of solution it is showing.
4. **The browser does the work.** Playing, scrambling, efficient solving and camera recognition all
   run on the device, in workers. The server exists for what a phone cannot hold: the multi-GB
   pruning tables of an optimal 3×3 solver, and storing designs. No camera image ever leaves the
   device.
5. **Realistic means physical.** Pieces have thickness, bevels, gaps and plastic material. Stickers
   are inset tiles, not painted triangles. Turns animate like a real puzzle. Realism is a quality
   bar for the renderer, not a late polish pass.
6. **Every milestone is usable on its own.** First a 3×3 you can play and solve, then the families
   widen, then camera and builder.

## The central idea: one puzzle model for everything

```
  Puzzle generator          Geometry compiler                  Compiled puzzle (the contract)
  (cube n, cuboid n×m×k,    ───────────────────▶   pieces · stickers · orbits · moves as
   pyraminx n, megaminx n,   cut the solid by        permutations + orientation deltas ·
   bandage, custom)          the planes, find        axes/angles for animation ·
                             pieces, derive moves    indistinguishability (what "solved" means)
                                                                    │
           ┌──────────────────────┬──────────────────────┬──────────┴─────────┬──────────────────┐
           ▼                      ▼                      ▼                    ▼                  ▼
      State & notation      Efficient solver       Optimal solver        Renderer          Camera scan
      (apply, invert,       (generic + specialised) (tables + IDA*)      (meshes, turns,   (sticker layout
       parse, scramble)                                                  drag → move)       → state)
```

**Definition.** A puzzle is:

- an **outer solid**: a convex polyhedron (cube, box, tetrahedron, dodecahedron) to begin with, any
  closed mesh in the builder;
- a set of **axes**, each with an order (4 for a cube face, 3 for a tetrahedron vertex, 5 for a
  dodecahedron face, 2 for the long face of a cuboid) and a list of **cut planes** perpendicular to
  it at given offsets;
- optional **bandages**: groups of pieces fused together.

**Compilation** cuts the solid by every plane. The resulting cells are the **pieces**, and their
outer faces are the **stickers**. Rotating each layer of each axis by one step gives each **move**
as a permutation of stickers. From that come pieces, their **orientations**, and **orbits** (the
sets of positions a piece can reach: corners, edges, the several centre orbits of a big cube).
Generic moves come out of this for free. So do rotations of the whole puzzle, slice moves, and the
wide moves of big cubes.

**State** is per orbit: a permutation of the pieces in it plus an orientation for each. A move is a
precomputed transform on that state. This is the representation every solver searches.

**Group theory** comes for free once moves are permutations. Schreier–Sims gives the size of the
reachable state space, which is the best test of the compiler there is (see
[testing](#testing-strategy)). It also gives a **membership test** ("can this state be reached at
all?"), which is how a camera scan or a hand-entered state is checked. And it gives a fallback
solver that always works, though its solutions are long.

**Bandaged puzzles are not groups.** Whether a move is legal depends on the state, since a fused
block may straddle a cut. Solvers that assume a group (Schreier–Sims, commutators) do not apply.
A bandaged puzzle is a jamming puzzle with groups of cells fused (`bandages`, below); the small
ones are solved from a complete distance table, see [the solver table](#2-efficient-solver) and
[risks](#risks).

### Jamming puzzles

When a turn is not a symmetry of the layer it turns, it carries pieces to places no piece had, and
there are no fixed positions to permute. That happens two ways: the outline changes (a cuboid's
2×4 layer turned by a quarter), or it stays but cuts come out of line (a cube-shaped 3×3×9's side
turned by a quarter stands its thin slices upright, and the thin slices can no longer turn). A
definition says so (`jamming`), and then the compiler keeps every cell as a piece (the
ones inside have no stickers) and works out the finite group of rotations the axes generate. The
**state** is every piece's **pose**, the rotation that took it from home; since every turn is a
rotation about the centre, the pose also says where the piece is. A turn of a block of layers
moves the pieces lying wholly inside it, and is **blocked** while a piece lies across one of its
cuts (unless those pieces make a column round the axis, which stays while the rest turns round
it), when it would leave pieces hanging free (after a turn every piece is joined to the rest
face to face), or when it would turn an inside face outward: as on the owner's 2×2×4 and 4×4×6,
bare faces show only on the sides of pieces that stick out from a face. A turn refused for either
of those last two reasons is made anyway when the pieces it would strand are held only through
its block: they ride along, so the block widens to the end of its axis on the one side that lets
it pass (the plane behind `F` on a shape-shifted 2×2×4 turns with the cube left in `F`, as `Fw`),
and the move is recorded as made. That is the same "legality depends on the state" as a bandaged puzzle, here
following from geometry alone. **Bandages** are groups of cells fused together, on any jamming
definition: a turn that would move part of a group is blocked (2026-11-09). "Solved" is by look, as always: the outline and every sticker as at home, up to a turn of
the whole puzzle. Such a puzzle is not a group, so it has no order to count; its oracle is the
cube (a cuboid with equal sides must show what the cube shows). The decision and the details are
in [decisions.md](decisions.md) (2026-11-08) and [m4-plan.md](m4-plan.md).

## Architecture

```
┌──────────────────────────── Browser (PWA, also on the phone) ────────────────────────────┐
│                                                                                           │
│  React UI ── Play ── Solve ── Scan ── Studio                                              │
│     │                                                                                     │
│     ├── Renderer (Three.js, main thread)     ◀── compiled puzzle (JSON)                   │
│     ├── Puzzle runtime (TS: apply moves,          ▲                                       │
│     │   undo; tiny, no notation, no search)       │                                       │
│     ├── Engine worker ── Rust → WASM: compile, scramble, efficient solve, 2×2 optimal     │
│     ├── Scan worker ──── frame analysis, colour classification                            │
│     └── Geometry worker ─ CSG (manifold-3d): piece meshes, bevels, shape mods, STL export │
│                                                                                           │
└───────────────────────────────────────────┬───────────────────────────────────────────────┘
                                            │ HTTPS, same origin, /api
┌───────────────────────────────────────────▼───────────────────────────────────────────────┐
│  ASP.NET Core host: serves the PWA + /api                                                 │
│     ├── Designs (saved puzzles, studio projects), login: PostgreSQL, later                │
│     └── /api/solve/* ── forwards optimal solves to the solver service                     │
└───────────────────────────────────────────┬───────────────────────────────────────────────┘
                                            │ HTTP/JSON, internal Docker network only
┌───────────────────────────────────────────▼───────────────────────────────────────────────┐
│  Rust solver service (axum): the engine, native, multithreaded                            │
│     ├── Optimal solves as jobs: start, stream progress, cancel, collect                   │
│     └── Pruning tables memory-mapped from a volume, built by the CLI                      │
└───────────────────────────────────────────────────────────────────────────────────────────┘
```

**The compiled puzzle is the contract.** The engine produces it, and every other part consumes it.
The front end never re-derives geometry or permutations. It only applies the permutations it was
given, which is a few lines of TypeScript and keeps animation and undo free of interop calls. The
engine is the single source of truth for what a puzzle *is*.

**One engine, two places.** The engine and all solvers are written once, in **Rust**, as a Cargo
workspace. It is built three ways from the same code:

- **WebAssembly for the browser** (`wasm32-unknown-unknown` via `wasm-bindgen`), run in a worker.
  It uses WASM SIMD, and threads where the page is cross-origin isolated (`wasm-bindgen-rayon`; the
  host sends the COOP/COEP headers). A single-threaded fallback keeps it working everywhere.
- **A solver service of its own**: a small Rust HTTP service (`axum` on `tokio`, searches on a
  `rayon` thread pool, tables memory-mapped with `memmap2`) in its own container. It is built
  multi-arch (x64 and arm64 for the Pi) in its own Docker image.
- **A native CLI** for generating pruning tables, benchmarks and batch solving.

Why Rust rather than C#: the solvers are the part where speed is the product, and much of the
solving happens in the browser. MultiSudoku measured its C# engine in WebAssembly at about 11.5×
slower than native when interpreted and 2–3.5× with AOT, at 2–3.4 MB over the wire, and
single-threaded. Rust typically runs within about 1.2–2× of native in WASM,
ships in a few hundred KB, can use threads, and is at least as fast as C# natively. The cost is a
second backend language. C# keeps everything around the engine (see
[technology stack](#technology-stack)).

**Why a separate service.** An optimal 3×3 solve holds gigabytes of tables, can saturate every
core for a minute, and is exactly the kind of work that should not share a process with the web
host. As its own container it has its own memory limit and can be restarted, scaled or moved to a
bigger machine without touching the host. It also needs no C ABI or bindings, and no native library
built for each platform the host runs on. HTTP is the only seam.

**The service API is small and job-shaped**, and its JSON is the same compiled-puzzle and state
format the browser uses:

- `POST /solve`: puzzle id + state + solver kind → a job id;
- `GET /jobs/{id}/events`: a server-sent event stream of progress (search depth, nodes, elapsed),
  then the solution;
- `DELETE /jobs/{id}`: cancel;
- `GET /health`: liveness, plus which tables are loaded.

**Only the host talks to it.** The service sits on the internal Docker network with no published
port. The browser calls `/api/solve/*` on the host, which forwards to it (a reverse-proxy route, or a
thin endpoint where auth or rate limits apply). The page stays same-origin, and auth and rate limits
live in one place. The service itself trusts its caller and does no auth, which is safe only because
nothing else can reach it.

## Components

### 1. Puzzle engine

- **Generators** for each family: `Cube(n)`, `Cuboid(n,m,k)`, `Pyraminx(n)`, `Megaminx(n)`,
  `Bandaged(puzzle, groups)`, `Custom(definition)`.
- **Geometry compiler**: plane arrangement → pieces/stickers/orbits/moves, as described above. It
  uses exact or tolerance-controlled arithmetic: megaminx and pyraminx cut planes are irrational, so
  sticker identity must not depend on floating-point luck.
- **State**: orbit permutations + orientations, a compact encoding for hashing and tables, and
  equality *up to indistinguishable pieces* (principle 2).
- **Notation**: WCA/SiGN for cubes and cuboids (`R U' 2Rw2 3-5u`), WCA Pyraminx and Megaminx
  notation, and a generic `axis:layer:amount` notation for custom puzzles. Parse, print, invert,
  simplify (cancel `R R'`, merge `R R` → `R2`).
- **Metrics**: HTM, QTM, STM, ETM, counted per solution.
- **Scrambles**: random-state scrambles (a uniformly random reachable state, solved, then
  inverted) where a solver makes that cheap: 2×2, 3×3, Pyraminx. Random-move scrambles of
  WCA-style length for the rest.

### 2. Efficient solver

Two layers, so that every puzzle can be solved and the common ones are solved well.

**Generic (any group puzzle, including user-built mechanisms).** A **commutator solver**: from the
compiled moves it searches automatically for short sequences that cycle three pieces of one orbit
(or twist two) and leave everything else alone. These are commutators `[A, B]` and conjugates. It
then solves the puzzle orbit by orbit, the way blindfolded solvers do. The solutions are long
(hundreds of moves on big puzzles) but always found, in milliseconds to seconds. The library of
cycles is found once per puzzle definition and cached. Schreier–Sims is the last resort, useful
mainly as a correctness reference.

**Specialised (shorter solutions for the named families):**

| Puzzle | Method | Expected length |
| --- | --- | --- |
| 2×2×2 | Optimal from a full distance table (3.67 M states, a few MB) | ≤ 11 HTM |
| 3×3×3 | Kociemba two-phase | ~20–22 HTM in milliseconds |
| N×N×N, N ≥ 4 | Reduction: centres → edge pairing → 3×3 two-phase, plus parity fixes | grows with N |
| Cuboids (shape-shifting, cube-shaped) | Built 2026-11-09 (`solve/shapes.rs`): the shape restored by a search over shapes (a table round home, a descent with commutators beyond it), then the colours by the group solvers on the shape-keeping turns compiled as an ordinary puzzle (the cube's own for equal sides), after a product of loops; word tables over a stabiliser chain where those cannot finish. The 2×2×3 by its complete table. Since 2026-11-10 (`solve/free.rs`) the shape is restored by the *free turns* where they reach it: the turns nothing ever blocks form a group (a 4×4×6's are a 4×4×4's, a 3×3×9's a 3×3×3's), they are compiled as an ordinary puzzle, the scrambled shape is read as one of its states with the stabiliser chain, and the group solvers solve it by look, bringing home piece for piece whatever those turns carry rigidly; that solved the 4×4×6, the 3×3×9s and 164 of the 165 cuboid sizes. Since 2026-11-16 a shape the layers have turned whole is turned whole first (a 3×5×7 standing 5 wide and 3 high), the 2×4×6's colour group is complete (scramble loops until they settle), and the 9×10×10 is solved (the commutator solver places orbits whose 3-cycles never twist them in its parity stage). Not yet: the 2×4×6's dead ends (two scrambles in 48) | optimal for the 2×2×3, hundreds of moves for big cuboids |
| Pyraminx | Optimal from a full table (933 120 states without tips) | ≤ 11 + tips |
| Megaminx family | Phase-based IDA* (block building) with small pruning tables, commutators for the last pieces | |
| Bandaged | Optimal from a complete distance table over the states up to a turn of the whole puzzle, where it fits (up to 3 million; the owner's cube has 1 108 800). Bigger ones: the cuboids' shape-first solver, once it takes fused groups (H cannot be compiled with them; the word tables can) | optimal, slice turns counting one |

A specialised solver is an accelerator: it must produce a solution the generic checker confirms,
and if it cannot handle a state the generic solver takes over.

### 3. Optimal solver

Optimal solutions (in HTM, with QTM as an option) for the puzzles where that is affordable:

- **2×2×2, Pyraminx, small cuboids (2×2×3, 2×3×3, …)**: full breadth-first distance tables,
  in the browser, instant.
- **3×3×3**: IDA* with large pruning tables, Korf-style or a modern variant (the H48 family used by
  nissy). This is the hard one. God's number is 20, and a typical random state is optimally 17–18
  moves. Good tables take **1–several GB** and minutes to hours to generate once. They are
  memory-mapped by the server, and the solve runs multithreaded there. Target: a typical random
  state in **seconds**, the rare 20-movers in a minute or so, on a desktop-class machine. Whether
  this target holds on modest hardware (a Raspberry Pi) is the first thing to measure.

  **The target is far from what plain Korf delivered before.** The owner's earlier C# solver (see
  [earlier work](#the-owners-earlier-work)) used about 5.4 GB of Korf-style tables. It took
  **42 s for a 15-move scramble and 9 min 18 s for a 16-move one**, and random states are 17–18. Three
  things have to close that gap together:
  - **Node throughput.** The old search allocated a new immutable state per child and branched
    through `IEnumerable`, at about a million nodes a second. An allocation-free Rust loop over
    coordinate move tables should be one to two orders of magnitude faster.
  - **Symmetry reduction.** Folding tables by the cube's 48 symmetries (and inversion) shrinks
    them by up to ~48×, so far deeper tables fit in the same memory.
  - **Better tables.** Kociemba-style coordinates and the H48 approach, instead of plain
    corner/edge subsets.

  The old solver and its tables are the **baseline to beat**: the same scrambles, timed side by
  side.
- **Everything else**: not offered. 4×4×4 optimal solving is not tractable. The UI says "efficient"
  or "optimal" explicitly, never just "solution".

Solves are jobs, not requests: started, progress-streamed (current search depth), cancellable.

### 4. 3D visualization and play

- **Renderer**: Three.js with physically-based materials: satin plastic body with a fine grain
  and a trace of clearcoat, satin stickers, image-based lighting from an HDR environment, soft shadows, ambient occlusion.
  Each piece is a real solid from the CSG step. It has rounded edges, visible gaps, and stickers as
  slightly inset rounded tiles. A stickerless (tiled) look is an option.
- **Scale**: a 10×10×10 has 488 visible pieces, and a Teraminx several hundred more. Each piece is merged into
  one mesh with shared materials, with level of detail on bevel tessellation and a draw-call budget
  that is measured, not hoped for.
- **Turning**: a move rotates its layer's pieces about the axis with a physical easing curve. Moves
  queue, and the speed is adjustable: slow for teaching, fast for scrambles.
- **Interaction**: orbit, zoom, rotate the whole puzzle. **Drag on a sticker to turn.** The general
  rule is: for each axis whose layers contain the touched point, compute the direction that point
  would travel if the layer turned, then pick the axis and layer that best match the drag. This
  needs no per-puzzle code and works the same for cubes, pyraminx, megaminx and custom puzzles.
  **A click on a centre** (a one-sticker piece) turns the face it shows, clockwise seen from that
  face, and Shift+click turns it back: the outer layer of the axis along the face's normal, which
  on a Pyraminx is the base layer under the face. Keyboard notation input, undo/redo, reset.
  Scrambles play at the speed setting, like any other turn.
- **Solve playback**: step forward/back through a solution with the current move highlighted,
  scrub, play/pause, and show the algorithm text alongside. The same player animates scrambles.
- **Play modes**: free play, timed solve (inspection + timer), and "follow the solution".

### 5. Camera scan

Read a physical puzzle's state through the device camera, then hand it to the solver. All of it
runs on the device (principle 4). MultiSudoku's `docs/ar-plan.md` is the reference for the camera
plumbing: `getUserMedia`, frame capture into a worker, the HTTPS needed for a phone on the LAN.

1. **Guided capture** (first version): the screen overlays the expected sticker grid of one face,
   taken from the compiled puzzle's sticker layout. The user holds that face into it, the app
   samples each cell's colour, and the next face is prompted, with the orientation shown so the
   scan order is never ambiguous.
2. **Colour classification**: convert to a perceptual colour space (CIELAB). Normalise the white
   balance using the colours already seen. Then assign colours to stickers as an **assignment
   problem** under the constraint that each colour appears exactly as often as the puzzle says. Six
   colours on a cube are forgiving. Twelve on a megaminx (two greens, two yellows) are not, which is
   why the counts constraint matters.
3. **Validation**: map stickers to pieces through the compiled puzzle and check that the state is
   reachable (membership test). If it is not, rank stickers by classification confidence, highlight
   the doubtful ones, and let the user tap to correct.
4. **Later**: detection without the overlay (locate the face and its grid in the frame), and live
   tracking of a puzzle being turned.

Cubes and cuboids come first, then pyraminx and megaminx. Shape mods and picture cubes are out of
scope for scanning until the guided version is solid.

### 6. Builder studio

Create new versions of the existing mechanisms. The mechanism (the cuts and axes) stays fixed, and
the appearance changes.

- **Outer surface remodeling**: replace the outer solid with another shape: a sphere, an extruded
  silhouette, a sculpted or imported mesh (STL/OBJ/glTF). Each piece is intersected with the new
  shell by CSG. This covers the mirror-cube and fisher/axis family of shape mods. **Offsetting the
  cut planes** relative to the shell gives ghost-cube style puzzles, where the pieces have different
  sizes.
- **Image projection**: put images onto the surface with a planar (per face), box, cylindrical or
  spherical projection, positioned and scaled in the studio. This produces UV coordinates per
  sticker.
- **Appearance → solved state**: after any change the studio recomputes which pieces are
  indistinguishable and which orientations are visible (principle 2). A picture on a centre makes
  its rotation matter, and a single-colour shell makes position recognisable only by shape. The
  solver reads this, so a builder puzzle is solved properly, not just to "colours match".
- **Projects**: saved locally first, then on the server. Shareable as a link that encodes the
  definition. Rendered with the same realistic renderer, so what you build is what you play.

### 7. Optional: new mechanisms and 3D printing

- **New mechanisms**: the studio edits the definition itself: add axes in any direction, choose
  their order, place cut planes, add bandages. The compiler and the generic commutator solver
  already handle any definition that is a group. The studio checks that each axis's turns are
  symmetries of what they cut, since otherwise the puzzle would jumble or block, and explains the
  rejection.
- **3D-printable pieces**: export each piece as a closed solid (STL/3MF) with print-ready
  tolerances. The hard part is the **internal mechanism**: a core with spindles, and pieces whose
  hidden parts interlock along spherical tracks so the puzzle holds together while turning. The
  plan is to begin with designs that use a printable core and screws, the way puzzle modders do,
  and to generate the interlocking feet and tracks from the cut geometry. This is research-grade
  and stays last.

## Technology stack

Chosen to match the owner's other projects (SabaiThai, MultiSudoku), so their conventions and
deployment shape apply here too, as designs to follow. The code is written fresh. The exception is the engine, which is Rust because speed is the point there
(see [architecture](#architecture)).

| Layer | Choice | Why |
| --- | --- | --- |
| Engine + solvers | **Rust** (stable), Cargo workspace, built to WASM *and* natively | Fastest option in both places, small WASM bundle, threads in the browser. |
| Engine bridges | `wasm-bindgen` (browser worker); HTTP/JSON (solver service) | The same JSON either way. Solves are jobs with progress over server-sent events. |
| Solver service | **Rust**: `axum` + `tokio`, `rayon`, `memmap2`; own container | Isolates heavy optimal solves (memory, CPU) from the web host. |
| Front end | **React + TypeScript + Vite**, pnpm workspace, installable PWA | Same as the other projects. |
| 3D | **Three.js** (possibly via react-three-fiber) | PBR, shadows and environment lighting off the shelf. MultiSudoku hand-writes WebGL, which is fine for cells but not for realistic plastic. |
| CSG / meshes | **manifold-3d** (WASM) | Robust boolean operations for pieces, shape mods and printable STL output. |
| Camera | `getUserMedia` + a worker, no ML at first | Classical colour work is enough for guided capture. |
| Server | **ASP.NET Core** (.NET 11) minimal APIs, serves the PWA same-origin | Serves the app, forwards solves to the solver service, and later stores designs and handles login. |
| Storage | IndexedDB on the device; **PostgreSQL** + EF Core on the server when designs need syncing | |
| Hosting | Docker Compose; the Pi + Cloudflare Tunnel shape of the other projects, or a VPS | Depends on what the optimal 3×3 tables need, see open decision 3. |
| CI | GitHub Actions: `cargo fmt/clippy/test`, the WASM build, `dotnet build/test`, `pnpm typecheck/test/build` | Three toolchains, one pipeline. |

## Repository layout

One folder per toolchain. Entries marked *(later)* do not exist yet; the rest were laid down by
M0.

```
Twistforge/
├── AGENTS.md                 working notes for coding agents
├── README.md
├── Cargo.toml                Rust workspace root (+ .cargo/config.toml: the WASM test runner)
├── docker-compose.yml        host + solver + db; .env.example documents its variables
├── .github/workflows/ci.yml  one pipeline, three toolchains, plus the Compose smoke test
├── docs/
│   ├── design.md             this file
│   ├── decisions.md          append-only decision log
│   └── m1-plan.md … m6-plan.md one plan per milestone, from M1 on
├── engine/                   Rust crates
│   ├── core/                 model, geometry compiler, state, notation, group theory; the JSON protocol;
│   │                         solve/: commutator solver, distance tables, two-phase (a module, not a crate:
│   │                         decisions.md, M3)
│   ├── wasm/                 wasm-bindgen exports for the browser worker
│   ├── service/              the solver service (axum), its Dockerfile
│   └── cli/                  table generation, benchmarks, batch solving
├── server/                   .NET
│   ├── Twistforge.sln
│   ├── Directory.Build.props shared C# settings (net11.0, nullable, zero warnings)
│   ├── Api.Host/             ASP.NET host: PWA, /api, forwards solve jobs to the service; its Dockerfile
│   └── Api.Host.Tests/
├── ui/                       pnpm workspace
│   ├── apps/twistforge/      the PWA: Play, Solve, Scan, Studio; the engine worker
│   └── packages/
│       ├── engine/           the WASM build (pkg/, generated) + the protocol's TS types
│       ├── runtime/          states, apply compiled moves, undo/redo (TS side; notation stays in the engine)
│       ├── render/           Three.js renderer, piece meshes from the engine's cells, animation, drag → move
│       ├── geometry/         (later) manifold-3d meshing, bevels, shape mods, export
│       └── scan/             (later) camera capture, colour classification
└── tools/                    experiments and one-off scripts; smoke/ tests the running stack
```

## Testing strategy

The geometry compiler is the foundation, and it has a very strong oracle: **the known sizes of the
puzzles' state spaces.** Compute the reachable group order with Schreier–Sims and compare it with
the published figures. For example, 2×2×2 has 3 674 160 states, 3×3×3 has
43 252 003 274 489 856 000, and Pyraminx has 933 120 without its tips. For the bigger puzzles,
compare with the figures that count indistinguishable centres as identical. A wrong cut, a missed
orientation or a wrong move shows up as a wrong number.

Further:

- **Move algebra**: every move has the order its axis says (`R⁴ = id`, a megaminx face `⁵`), known
  identities hold (the sexy move has order 6), and `inverse(A)·A = id`.
- **Solvers**: property tests over many random scrambles: the solution, applied to the scramble,
  reaches a solved state *as defined by appearance*. The length is recorded and regressions are
  flagged. Optimal solvers are checked against the published distance distributions for the 2×2
  and against known-depth positions (superflip = 20) for the 3×3.
- **Notation**: parse/print round-trips, inversion, simplification.
- **Scan**: classification tested on a stored set of real photos (with their correct states) under
  varied lighting. That set grows with every misread found in use.
- **Renderer**: drag → move mapping as a pure function, unit-tested per family. Visual checks by
  screenshot, not snapshot diffs.
- **Speed is tested too**: `criterion` benchmarks for every solver on fixed scramble sets, run
  natively and, for the browser-side solvers, in WASM. A slowdown is a regression like a wrong
  answer.
- **Every bridge is tested**: a smoke subset of the engine tests runs against the WASM build
  (`wasm-bindgen-test`) and through the service's HTTP API, called via the host, so a broken seam fails CI rather
  than the app.

## Milestones

Each one ships something usable.

| # | Milestone | Delivers |
| --- | --- | --- |
| **M0** | Skeleton | Cargo workspace, .NET solution, pnpm workspace, CI. An empty PWA served by the host, and one engine call made through *each* bridge (WASM in a worker; browser → host → solver service), all three containers in Docker Compose, so the seams exist before there is anything to put through them. **Done 2026-11-06.** |
| **M1** | Engine core: cubes | Geometry compiler, state, moves, notation for N×N×N. Group-order tests pass for 2…10. **Done 2026-11-06**, see [m1-plan.md](m1-plan.md). |
| **M2** | Play a cube | Three.js renderer at the realism bar, drag-to-turn, animation, scramble, undo. 2×2 … 10×10. **Done 2026-11-06**, see [m2-plan.md](m2-plan.md). |
| **M3** | Solve a cube | Generic commutator solver; 2×2 optimal; 3×3 two-phase; solution playback. Then N×N reduction. **Built 2026-11-06 except true reduction** (big cubes are solved in stages meanwhile); **the 4×4×4 and the 5×5×5 reduced 2026-11-15**, about 88 HTM against 232 staged and 147 against 373, see [m3-plan.md](m3-plan.md). |
| **M4** | All families | Cuboids, Pyraminx sizes, Megaminx sizes, bandaged cubes in engine, renderer and solvers. **Started 2026-11-06: the classic Pyraminx (optimal solver) and Megaminx (commutators), in engine, both bridges, renderer and Play page; 2026-11-07: every Pyraminx from 3 to 10 layers and the Megaminx at 3, 5, 7, 9 (commutators); then the octahedra and icosahedra, each by faces and by vertices, all solved by commutators; 2026-11-08: the shape-shifting cuboids, 2 to 10 per side, played but not yet solved; 2026-11-09: the owner's bandaged cube, solved optimally, then the cuboid solver (shape first, then colours); 2026-11-14: the Skewb and Skewb Ultimate, solved optimally, Mirror Blocks, and Meffert's Pocket Cube, solved optimally; 2026-11-16: the cuboid gaps, the 9×10×10 solved**, see [m4-plan.md](m4-plan.md). |
| **M5** | Optimal 3×3 | Table generation (CLI), server solve jobs with progress and cancel; measure on target hardware. **Started 2026-11-16: the solver (phase 1 seen along three axes, and the corners), its tables built by the CLI or by the service at start (strong: 3.4 GB in about a minute on every core, 1.7 GB since folded by reflections too (2026-11-17); standard: 180 MB, now 115 MB), optimal solves as server jobs from the Play page**; random states take 16–60 s on 16 threads of the development machine, 14–48 s with the dual lookup (2026-11-17), short of the "seconds" target, see [m5-plan.md](m5-plan.md). |
| **M6** | Camera scan | Guided capture, colour classification, validation, correction UI — cubes first. **Started 2026-11-17: reading a state off its colours in the engine (`readLook`), the Scan page (a net painted by hand or filled by the camera, corrected, sent to Play in its own colours); 2027-01-02: a cube's faces found automatically while it is turned before the camera, not yet tried on a real one**, see [m6-plan.md](m6-plan.md). |
| **M7** | Builder studio | Shape mods, cut-plane offsets, image projection, appearance-derived solved state, projects. |
| **M8** | *(optional)* Mechanisms + printing | Custom axes/cuts, mechanism validation, printable piece export. |

M1→M3 is the critical path. M4–M7 can largely be built in parallel once the compiled-puzzle
contract is stable.

## Risks

- **The geometry compiler is the foundation of everything.** Floating-point cuts on
  megaminx/pyraminx geometry can split or merge stickers incorrectly. Mitigations: exact or
  tolerance-checked arithmetic, and the group-order oracle in CI from day one.
- **Optimal 3×3 on modest hardware.** Good pruning tables need more RAM than a Pi comfortably
  offers. To measure early (M5 spike): solve time per table size, on the dev machine and on the
  candidate host.
- **Bandaged puzzles.** They are not groups, so the generic commutator solver and the membership
  test do not apply, and some bandaged configurations are hard even for search. Plan: search-based
  solving within a time budget, with a clear "no solution found in time" outcome. Restrict the
  supported bandages if needed. **2026-11-09:** small ones get a complete table (refused past 3
  million states, with that message); the shape-graph spike measured how the bigger ones split.
- **Three toolchains, two bridges, one more container.** Cargo, dotnet and pnpm all have to build,
  the engine is reached through WASM and over HTTP, and the solver service is one more thing to
  deploy and monitor. Mitigation: M0 proves both bridges and the three-container compose file before
  any engine code exists, the service API stays small and job-shaped, and CI tests each seam.
- **Rust is new to the owner.** Mitigation: keep the engine's Rust plain. Index-based arenas
  instead of reference graphs, owned data at public boundaries, no lifetimes in public APIs,
  `clippy` as the style guide. Solver code (flat arrays, tables, bit tricks) is the easy part of
  Rust. The geometry compiler is where care is needed.
- **Threads in the browser need cross-origin isolation** (COOP/COEP headers), which restricts
  loading third-party resources into the page. Mitigation: the host sets the headers and the app
  loads nothing cross-origin. The single-threaded build is the fallback where isolation is
  unavailable.
- **Big-puzzle rendering on phones.** Several hundred beveled pieces can exceed a mobile GPU budget.
  Mitigation: level of detail, merged geometry, measured budgets per device class.
- **Camera colour accuracy.** Real lighting confuses red/orange and the two megaminx greens.
  Mitigation: the counts-constrained assignment, white balance from the scan itself, and a
  correction UI that is quick to use.
- **3D-printable mechanisms** are genuinely hard. They are optional and last, and are not allowed
  to shape earlier milestones.

## Open decisions

*Decided since the first draft, see [decisions.md](decisions.md): the engine is Rust, it runs on
the server as its own service, and all code is written from scratch.*

1. **Proxy or endpoint for solves.** Whether the host forwards `/api/solve/*` to the service as a
   plain reverse-proxy route or through a thin endpoint of its own. That depends on whether solves
   need auth and per-user rate limits, which they will once the app is public (M5).
2. **"Banded cubes"** is read as *bandaged cubes* (fused pieces). If it means something else, for
   example cubes with coloured bands as an appearance, that is a builder-studio feature instead.
3. **Hosting.** The Pi + tunnel like the other projects, or a VPS. Depends on the optimal-solver
   measurements (M5).
4. **Accounts.** Not needed until designs sync to a server. The one-time-code login of
   MultiSudoku/SabaiThai is the design to follow, rewritten here rather than copied.
5. **License**: decided, PolyForm Noncommercial 1.0.0 ([LICENSE.md](../LICENSE.md)).
6. **Third-party libraries.** "From scratch" covers puzzle and solver code. General-purpose
   libraries (Three.js, manifold-3d, axum, serde, …) are used, not rewritten. Whether a
   puzzle-specific library such as cubing.js is ever a dependency is decided case by case, and its
   license is checked before it is.

## Prior art

Worth studying before each component. Inclusion here is not a decision to depend on any of them.

- **cubing.js / Twizzle**: a TypeScript twisty-puzzle library with a general "puzzle geometry"
  description very close to the model above. The closest existing reference for M1/M2.
- **Kociemba's two-phase algorithm**, and **min2phase** (a fast implementation): the 3×3 efficient
  solver.
- **Korf (1997)**, "Finding optimal solutions to Rubik's Cube using pattern databases", and the
  **H48** solver in *nissy*: the 3×3 optimal solver.
- **Schreier–Sims** (e.g. as in GAP): group orders and membership.
- **WCA regulations**: notation and scramble conventions.
- Puzzle-modding practice (shape mods, ghost cubes, 3D-printed designs) for the studio and
  printing.

### The owner's earlier work

Three earlier attempts at the solver half of this project are on disk. **Twistforge is written from
scratch, and no code from them is reused.** They are C#, hard-wired to the 2×2 and 3×3, and
unfinished. They are read for their measurements, for the techniques they used, and for test data.

- **`../PermutationPuzzleSolver`** (C#, 2023, `ps78/PermutationPuzzleSolver`): IDA* with pattern
  databases. The most useful of the three.
  - **2×2×2 optimal in under 1 ms** from a full corner table (3.67 M states, 1.8 MB at 4 bits per
    entry). This proves the approach for the M3 2×2 solver.
  - **Optimal 3×3×3**, Korf-style. Its tables: corners (88 M states, 44 MB), 6-, 7- and 8-edge
    subsets (21 MB, 255 MB, 2.5 GB each), edge permutation (239 MB), and mixed edge-corner tables.
    The timings above are its own measurements.
  - **Techniques worth implementing again**: move pruning (no face twice in a row, opposite faces in a fixed
    order, which cuts the branching factor from 18 to about 13.5); 4-bit packed tables
    (`HalfByteArray`); linear-time permutation ranking (`PermutationIndexer`); building tables
    larger than 2³¹ entries depth-first (`BigEnumerable`); the maximum over several tables as the
    heuristic; and a 64-bit packed 3×3 state.
  - **Test data**: the ~5 GB of generated tables in `PatternDatabases/`. The Rust tables use
    different indexing, but the *distribution* of distances in each table (how many states at
    depth 0, 1, 2, …) must match exactly. That makes a strong correctness check for the new table
    builder, at no cost.
- **`../PermutationPuzzle`** (C#, 2020, `ps78/PermutationPuzzle`): the start of a port of
  Kociemba's two-phase solver. It has his coordinates (corner/edge orientation and permutation,
  UD-slice, sorted UD-slice), move tables, the 48 cube symmetries generated from four basic ones,
  and generic `Permutation`/`OrientedPermutation`/`PermutationGroup` types. It is the shape of the
  M3 two-phase solver and of the symmetry machinery that the optimal solver needs.
- **`../RubiksCube-TwophaseSolver`** (`ps78/RubiksCube-TwophaseSolver`): a fork of Kociemba's own
  Python two-phase solver. It is complete, about 80 MB of tables, and includes **webcam facelet
  recognition** (`computer_vision.py`, with tunable detection parameters), which is a reference for
  M6. It is **GPL-3.0**, which does not matter as long as nothing is copied from it, and nothing
  is.
