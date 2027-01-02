# AGENTS.md

Working notes for AI coding agents in this repository. Read [README.md](README.md) for what the
project is, then [docs/design.md](docs/design.md) for how it fits together, before making
structural changes. If a quick fix conflicts with the design, follow the design or flag the
conflict.

## State

**M0 (skeleton), M1 (engine core: cubes), M2 (play a cube) and M3 (solve a cube) are built, M4 (all families) is mostly built, M5 (the optimal 3×3×3) and M6 (camera scan) are started**
(2026-11-07): the three toolchains, both bridges, Docker Compose and CI; then the geometry
compiler, states, notation and Schreier–Sims for N×N×N, with the group-order tests passing for
2…10 ([docs/m1-plan.md](docs/m1-plan.md)); then the Three.js renderer, drag to turn, animation,
scramble and undo for 2×2×2 … 10×10×10 ([docs/m2-plan.md](docs/m2-plan.md)); then the commutator
solver, the 2×2×2 optimal table, two-phase, staged big-cube solving and solution playback
([docs/m3-plan.md](docs/m3-plan.md)); then the Pyraminx (optimal at 3, commutators from 4 to 10
layers) and the Megaminx at 3, 5, 7, 9 (commutators) through engine, bridges, renderer and Play
page, each size's count checked against a published formula ([docs/m4-plan.md](docs/m4-plan.md));
then the octahedra and icosahedra, each turned by faces and by vertices, counts checked against
closed formulas derived orbit by orbit, all solved by commutators (the icosahedra with 3-cycles
that are pure relative to an order of their orbits); then the shape-shifting cuboids (2 to 10
per side, 2026-11-08), whose pieces carry their own pose and whose turns can be blocked
(`engine/core/src/jam.rs`, "jamming" puzzles), and the cube-shaped cuboids with squashed layers
(3×3×9, 3×3×9 II, 3×3×5); then (2026-11-09) bandaged cubes as fused groups of cells on a
jamming definition, with the owner's 3×3×3 solved optimally from a complete distance table
(`solve/poses.rs`), after a spike on the shape graph (`engine/core/examples/shape_graph.rs`); then
the cuboid solver (`solve/shapes.rs`, the same day): the shape restored by a search over shapes,
then the colours by the group solvers on the shape-keeping turns compiled as an ordinary puzzle,
after a product of loops, with word tables over a stabiliser chain (`solve/words.rs`) where those
cannot finish; then (2026-11-10) phase 1 by the *free turns* (`solve/free.rs`): the turns nothing
ever blocks form a group (a 4×4×6's are a 4×4×4's, a 3×3×9's a 3×3×3's), so restoring the shape is
an ordinary group puzzle, which solved the 4×4×6, the 3×3×9s and every cuboid size but one; then
(2026-11-14) the Skewb and Meffert's Skewb Ultimate, solved optimally (`solve/skewb.rs`), the
first of six puzzles the owner asked for (the plan is at the end of `docs/m4-plan.md`), and
Mirror Blocks (`mirror.rs`, the same day), a jamming puzzle that never jams, whose bare faces may
show anywhere (`BareFaces`), solved by the cuboid solver's free turns, and Meffert's Pocket Cube
(`pocket.rs`, the same day), a bandaged 3×3×3 off its centre whose small cubes are painted apart
(`paints`), solved optimally from a complete table, and the Square-2 (`square2.rs`, the same day), the first
Square-1-type puzzle: twelve wedges on top and below, turned by twelfths, a slice that never
jams, solved by double swaps of wedges (`solve/square.rs`), and Meffert's Ghost Hedgehog
(`ghost.rs`, the same day), a 3×3×3 in a cylinder solved with two layers turned off the grid
(`offsets`), whose free axis turns by tenths of a quarter (a *fine* axis, `jam::pose_list`), solved
through the grid state by two-phase with the centres' spins in its search (`solve/twophase.rs`). What
is left of M3 is only shorter answers: the 4×4×4 and the 5×5×5 are reduced
(`solve/reduce.rs`, `solve/reduce5.rs`, 2026-11-15), and so are the cubes from 6×6×6, centres
first (`solve/centres.rs`), then the edges paired with the centres kept (`solve/edges.rs`,
both 2026-11-16). The same day, the cuboid gaps: a shape its layers have turned whole is turned
whole first, the 2×4×6's colour group is complete, and the 9×10×10 is solved
([docs/m4-plan.md](docs/m4-plan.md), "The cuboid gaps"). What is left of M4 is the 2×4×6's dead
ends (two scrambles in 48), building any cube-shaped cuboid in the app, more bandaged cubes and the even Megaminx sizes
(Kilominx, Master Kilominx), which need axes other than face axes. M5 (2026-11-16): the optimal
3×3×3 solver (`solve/optimal.rs`; phase 1 seen along three axes and the corners, IDA\* on every
core behind the `threads` feature), its tables built by `twistforge tables` or by the service at
start (strong, 1.7 GB since the reflections, by default; standard, 115 MB, with `TWISTFORGE_OPTIMAL=standard`), and
optimal solves as server jobs from the Play page; random states take 14–48 s on 16 threads with the dual lookup (the inverse state's bounds too, 2026-11-17)
([docs/m5-plan.md](docs/m5-plan.md)). M6 (camera scan) is started (2026-11-17): `read.rs` and the
`readLook` request turn one colour label per sticker into a state (as a setup) or say what is
wrong; the Scan page (`ui/apps/twistforge/src/scan/`) fills a flat net by hand or by the camera
(guided capture, classification under the colour counts), corrects it, and sends it to Play in
its own colours; a cube's faces are found by themselves while it is turned (`detect.ts`, `collect.ts`,
and `assembleFaces` in the engine, 2027-01-02), not yet tried on a real camera ([docs/m6-plan.md](docs/m6-plan.md)). See
[docs/design.md#milestones](docs/design.md#milestones). Open decisions are listed in the design.
Do not settle one silently. Record the outcome in [docs/decisions.md](docs/decisions.md).

Each toolchain's folder README has its commands: [engine/](engine/README.md),
[server/](server/README.md), [ui/](ui/README.md). The JSON wire format is defined once, in
`engine/core/src/protocol.rs`. Change it there, with its tests, and follow it in
`ui/packages/engine/src/protocol.ts`.

## The rules that matter most

- **The compiled puzzle is the contract.** The engine (Rust) turns a puzzle definition into pieces,
  stickers, orbits and moves. Everything else consumes that and never re-derives geometry.
- **No per-puzzle code paths outside the solvers.** A puzzle family is a *generator* of a
  definition. Specialised solvers are accelerators whose output the generic checker confirms.
- **"Solved" is defined by appearance**: indistinguishable pieces, and orientations that are
  visible. Never compare against a single hard-coded solved state.
- **Camera images never leave the device.**
- **The group-order tests are the compiler's oracle.** A change to the geometry compiler is not
  done until they pass for every family. A shape-shifting puzzle is not a group; its oracle is the
  cube (`core/tests/cuboids.rs`).
- **Every solver's answer is checked by look** (`solve/mod.rs`) before it is returned. A new
  solver plugs in behind that check and falls back to the commutator solver, never around it.
- **A turn of a jamming puzzle is free only by measurement** (`solve/free.rs`): no solver may
  assume one is. Whatever is built on the free turns is made on the real puzzle with the full
  rules and compared with what was expected, and gives way to the search where it does not hold.

## Conventions

- **Engine (`engine/`)**: Rust, pinned in `rust-toolchain.toml` (rustup installs it on first use),
  the same in CI and in both Dockerfiles; a newer Rust is a change of its own. `cargo fmt` clean and `cargo clippy` with
  warnings denied. `///` doc comments on every public item that explain *why* as well as *what*
  (`#![warn(missing_docs)]`). Keep it plain: index-based arenas instead of reference graphs, owned
  data and no lifetimes at public boundaries. Speed-critical code has a `criterion` benchmark.
- **The bridges stay narrow**: JSON in and out, the same format through `wasm/` and through the
  solver service (`service/`). Long solves are jobs (start, progress events, cancel). Do not leak
  internal Rust types into either API.
- **The solver service is internal only.** No published port, no auth of its own. Only the host
  reaches it, over the Docker network. Never expose it directly.
- **Host (`server/`)**: C# / .NET 11, nullable enabled, async throughout, XML doc comments on public
  members that explain *why*. The build stays at zero warnings.
- **Front end (`ui/`)**: React + TypeScript + Vite in a pnpm workspace.
- **Every function, type and class has a header comment**, private ones and test helpers too,
  saying what it is for: `///` in Rust, `/// <summary>` in C#, `/** */` in TypeScript (a one-line
  `//` is enough for a closure inside a function), and a top-of-file comment on every source file.
  Test functions are the exception: their names are the sentence that says what they check.
- Keep docs and tests current with every change, unasked: the README of the folder you touched,
  and an entry in `docs/decisions.md` for every decision.
- `docs/decisions.md` is append-only: newest entry at the bottom, dated, with the reason.
- Commit or push only when asked. Split unrelated work into separate commits.
- **Licence.** Twistforge is PolyForm Noncommercial 1.0.0 ([LICENSE.md](LICENSE.md)). A new
  dependency needs a licence that allows publishing it under that: permissive (MIT, BSD, Apache-2.0,
  ISC), or MPL-2.0 used unmodified. No GPL or AGPL code is linked or copied in.
- **Everything is written from scratch.** Do not copy code from any earlier project.
  `../PermutationPuzzleSolver`, `../PermutationPuzzle` and `../RubiksCube-TwophaseSolver` (GPL) are
  earlier solver attempts. `../MultiSudoku` and `../SabaiThai` share the host, front-end and
  deployment shape. All of them may be *read* for ideas, measurements and test data (see
  design.md, "The owner's earlier work"), never pasted from.
