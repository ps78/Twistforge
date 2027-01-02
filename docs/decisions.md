# Decision log

Append-only. Newest entry at the bottom. Each entry gives the date, the decision, and the reason. A
later entry can overturn an earlier one, but never edits it.

---

## 2026-11-06 — Project started

- **Name: Twistforge.** "Twist" for the puzzle family, "forge" for the builder, which is what
  sets the project apart from a cube simulator.
- **One general puzzle model.** Every puzzle (cubes, cuboids, Pyraminx, Megaminx, bandaged, custom)
  is a definition: a solid, axes with an order, cut planes. A geometry compiler turns it into
  pieces, stickers, orbits and moves. Families are generators of definitions, not code paths. Why:
  the builder studio and custom mechanisms need it anyway, and building it first means every
  feature works on every puzzle.
- **"Solved" is derived from appearance**, not hard-coded. Why: shape mods and picture cubes change
  which pieces are interchangeable and which orientations matter, and the builder exists to make
  those changes.
- **Stack, proposed:** C#/.NET 10 engine built natively and to WASM; React + TypeScript + Vite PWA;
  Three.js renderer; manifold-3d for CSG; ASP.NET Core host for the optimal solver. Why: it matches
  the owner's other projects (MultiSudoku already ships a .NET WASM engine). **The engine language
  is still open** (design.md, open decision 1) and will be settled by an M1 benchmark spike.
- **"Banded cubes" is read as bandaged cubes** (fused pieces) until the owner says otherwise.
- **The repository starts private** on GitHub (`ps78/Twistforge`). License to be decided.

## 2026-11-06 — The engine and solvers are Rust

- **Decided: Rust** for the engine and every solver, as one Cargo workspace built to WebAssembly
  (browser worker) and natively (a `cdylib` for the host, plus a CLI). This settles open decision 1
  of the first entry. C# stays for the ASP.NET host, React + TypeScript for the front end.
- **Why:** solver speed is the point, and much of the solving runs in the browser. MultiSudoku's
  measurements of its C# engine in WASM were about 11.5× slower than native interpreted and
  2–3.5× with AOT, at 2–3.4 MB over the wire, single-threaded. Rust runs at about 1.2–2× of
  native in WASM, ships in a few hundred KB, has browser threads (with cross-origin isolation),
  and is at least as fast natively. TypeScript was ruled out by the owner for speed.
- **The host calls the engine in-process** through a narrow C ABI (JSON in and out, solve jobs by
  handle; bindings by `csbindgen`). A separate Rust solver service is the fallback if long optimal
  solves misbehave in-process (design.md, open decision 1).
- **Cost accepted:** a second backend language that is new to the owner, and three toolchains in CI.
  M0 proves both bridges before any engine code is written.

## 2026-11-06 — What the earlier solver projects contribute

- **Reviewed** `../PermutationPuzzleSolver` (2023), `../PermutationPuzzle` (2020) and the fork
  `../RubiksCube-TwophaseSolver`. Summary in design.md, "The owner's earlier work".
- **No code is carried over as-is.** It is C#, specific to the 2×2/3×3 and unfinished, and the
  engine is Rust now. Its techniques carry over: move pruning, 4-bit tables, permutation ranking,
  depth-first builds of huge tables, Kociemba coordinates, the 48 symmetries.
- **The old optimal 3×3 is the baseline to beat.** It took 42 s for a 15-move scramble and over
  9 min for a 16-move one, with about 5.4 GB of Korf tables. Why it matters: the "seconds" target
  needs allocation-free search, symmetry-reduced tables and better table design together. Faster
  code alone will not get there.
- **The old pattern databases become test data.** Their per-depth distance distributions must be
  matched exactly by the Rust table builder.
- **The Kociemba fork is GPL-3.0**, so it is reference only unless the project chooses the GPL.

## 2026-11-06 — Solver service, from scratch, licence later

- **The native engine runs as its own service**, not inside the ASP.NET host. This overturns the
  in-process (`cdylib` + P/Invoke) choice of the previous entry. It is a Rust `axum` service in its
  own container, reachable only from the host over the internal Docker network, with a small
  job-shaped HTTP/JSON API (start, progress over server-sent events, cancel). Why (owner's choice):
  optimal solves hold gigabytes and saturate the CPU for long stretches. A process of its own
  isolates that, can be restarted or moved to a bigger machine on its own, and needs no C ABI or
  per-platform native library in the host.
- **Everything is written from scratch.** No code is copied from the earlier solver projects or
  from MultiSudoku/SabaiThai. They are read for ideas, measurements and test data only. This
  replaces "port from MultiSudoku" in AGENTS.md. General-purpose third-party libraries are still
  used.
- **The licence is decided when the repository goes public.** Until then it stays private and
  unlicensed. Since nothing is copied, the GPL of the Kociemba fork constrains nothing.

## 2026-11-06 — M0: the skeleton, and what it settled

Built: the Cargo workspace (`core`, `wasm`, `service`, `cli`), the .NET solution (host + tests),
the pnpm workspace (the PWA + `@twistforge/engine`), Docker Compose with three containers, and CI.
Verified locally: the same request answered identically through both bridges, cancellation through
both, and the Compose smoke test (`tools/smoke/compose-smoke.sh`). No `m0-plan.md` was written; the
milestone was small enough that this entry is its record.

- **The M0 engine call is a job, not a ping:** breadth-first enumeration of the group generated by
  some permutations (`core/src/enumerate.rs`). Why: a trivial call would prove only that bytes
  arrive. This one has progress, takes seconds on S₁₀ (3 628 800 states), can be cancelled and has a
  checkable answer, so the job shape every solver will use (start, progress, final event, cancel)
  was proven through both bridges before any solver exists. It is a brute-force reference, not the
  way group orders will be computed (Schreier–Sims, M1).
- **The wire format lives in one file**, `core/src/protocol.rs`, and its tests pin it. Requests are
  tagged by `kind`, events by `type` (`progress`, then one of `done` / `failed` / `cancelled`),
  fields camelCase. The TypeScript types in `ui/packages/engine/src/protocol.ts` follow it by hand.
  Bad input is a `failed` event, never a panic or a bridge error.
- **The engine has no clock.** `wasm32-unknown-unknown` has none, so `elapsedMs` is added by each
  bridge, and cancellation is the progress callback answering "stop". The engine has no threads of
  its own either; parallelism, when it comes, belongs to the callers (`rayon` in the service).
- **Browser cancellation is terminating the worker.** A running WASM job cannot read messages, so a
  job gets a worker of its own and Cancel ends it. A shared flag (cross-origin isolation is already
  on) is the gentler option once a job must keep state after cancelling.
- **Open decision 1 stays open.** The host forwards `/api/solve/*` through three thin endpoints,
  not a proxy route, because they cost nothing and leave room for auth and rate limits. They copy the
  JSON and the event stream verbatim and never parse it. An unreachable service is a 502; a request
  over 1 MB is refused before the service sees it.
- **The service keeps a finished job's final event for 10 minutes**, so a late or reconnecting
  reader still gets the answer (EventSource reconnects by itself). Running jobs are capped at the
  core count; the rest queue.
- **"Three containers" was read as host, solver and PostgreSQL.** The database is started and
  health-checked (`/api/health` reports it), but nothing is stored yet. Owner: say so if the third
  was meant to be something else (the tunnel, say); dropping `db` is a two-line change.
- **Two Docker networks.** `internal` (no route out, no published ports) holds the solver and the
  database; the host is on it and on `edge`, and publishes only `127.0.0.1:8080`. The smoke test
  fails if the solver or database ever publishes a port.
- **Cross-origin isolation from day one.** The host (and the Vite dev server) send COOP/COEP on every
  response, so threads are possible the day the engine wants them, and anything cross-origin that
  would break isolation is noticed now rather than later.
- **Versions:** Rust 1.99 (edition 2024), axum 0.8, `wasm-bindgen` pinned *exactly* (0.2.130) because
  the CLI must match it, .NET 10, React 19.3, Vite 8, TypeScript 7, vite-plugin-pwa 2, PostgreSQL 16
  (as in the sibling projects). The solution file is the classic `.sln`, as the layout said.
- **No `criterion` benchmark yet.** Nothing in the engine is speed-critical until the solvers.
  For the record, S₁₀ took about 4 s natively and in WASM alike: the enumeration is
  hash-and-allocation bound, which is exactly what the real solvers must avoid.
- **Local ports:** host 5180 (`dotnet run`), solver 8091, Vite dev 5173 (proxies `/api` to 5180),
  Compose 8080. 8081 was taken on the owner's machine.
- **Not verified:** PWA installation and offline mode. The service worker builds and serves, but the
  desktop app's browser pane refused to register it ("unknown error when fetching the script"),
  which points at the pane, not the app. To check in a real Chrome. The CI workflow has not run
  yet either: the repository has not been pushed with it.

## 2026-11-06 — Start, stop and status scripts

- **`start.ps1`, `stop.ps1`, `status.ps1` at the root**, sharing `tools/run/common.ps1`. Windows
  PowerShell 5.1 compatible, since that is what every Windows machine has.
- **Two modes, one set of scripts.** The default is the Compose stack, as in production. `-Local`
  runs the solver and host natively for development, on their own ports (8091, 5180) so both modes
  can run at once. `stop.ps1` stops both unless told otherwise, and `status.ps1` always reports both.
- **Local processes are found by port, not by a PID file**, and stopped only if their executable
  lies inside the repository. A PID file goes stale when a process dies or the machine restarts; a
  port listener is the truth, and the path check keeps a stranger on the port from being killed.
- **No `$ErrorActionPreference = 'Stop'`.** Windows PowerShell turns a native tool's stderr into
  errors once output is piped, and Docker and cargo write their progress there, so `Stop` made a
  successful build fatal. Every tool call checks `$LASTEXITCODE` instead.
- **`start.ps1` creates `.env` on first use** with a random 48-hex-digit database password, since the
  password only ever travels inside the Docker network. `.env.example` still documents the rest.

## 2026-11-06 — M1: the engine core for cubes

Built: the geometry compiler, states, appearance, SiGN notation, Schreier–Sims and state counts in
`engine/core`, three new jobs on the wire, and the bridge-check page running cube counts.
[m1-plan.md](m1-plan.md) is the plan and the record. The group-order tests pass for every cube
from 2×2×2 to 10×10×10, and the 3×3×3 count runs through both bridges in CI's smoke tests.

- **Floating point with explicit tolerances, not exact arithmetic.** Points within 1e-6 are one
  point, polygons under 1e-9 in area are empty, and every match is checked to be a bijection
  with the axis's order. Why: cube cuts are rational and far inside those bounds, and exact
  arithmetic for the irrational cuts of M4 can come in behind the same functions if the group
  orders say it must. The tolerances live in `geometry.rs` only.
- **Stickers are identified by centroid and normal, pieces by their layer on each axis.** A cell of
  the cut solid is one slab per axis, so the signature names it. No polyhedron CSG is needed to
  find pieces; meshes are the renderer's business (M2).
- **Orientation is a cyclic order of a piece's stickers**, counter-clockwise around its outward
  direction and starting at the sticker on the lowest-numbered face. The cube lists its faces
  `U D F B R L` so this is the usual convention (corners and U/D edges by their U/D sticker). A
  piece whose stickers are not in a cyclic arrangement is a compile error, which rules out the
  1×1×1; the generator starts at 2.
- **One-sticker pieces have a spin**, measured in sixtieths of a turn (60 is divisible by every
  axis order in scope) and reduced to the orbit's own order. It is always compiled and hidden by
  default; the appearance decides whether it shows. The 3×3×3 "supercube" count
  (88 580 102 706 155 225 088 000) tests it.
- **An odd cube's centres are one orbit.** Slice moves are layer moves, and `M` moves centres.
  "Fixed centres" is therefore a choice of generators, not of model.
- **States are counted with a reference piece held still** (a corner, chosen by the compiler)
  rather than with fixed centres. It works the same for odd and even cubes and for every later
  family, and gives the published figures.
- **Schreier–Sims is the randomised variant with a fixed full base**, stopping after 64 random
  elements in a row sift to the identity. It is Monte Carlo (error about 2⁻⁶⁴ if the random
  elements are near uniform); a deterministic check (Schreier–Todd–Coxeter or a verify pass) is
  left for when the camera's membership test needs certainty. The tests compare with closed
  formulas, never with the engine's own output.
- **Distinct-looking states are `|G| / |G ∩ Y|`**, computed exactly from membership tests and
  parities when the alike pieces are one-sticker pieces with hidden spin (every cube centre).
  Other kinds of alike pieces return "not supported" (`distinct: null`) until the builder needs
  them. Alike pieces must also reach the same sticker places: the two wings of an edge share
  colours but are mirror images, and counting them as alike made the 4×4×4 fail.
- **A small big-integer type of our own** (`bigint.rs`) instead of a crate: orders need only
  multiplying and dividing by small numbers, and printing.
- **Notation is SiGN**: `2R` one inner layer, `Rw`/`r` and `3Rw`/`3r` blocks, `2-4Rw`/`2-4r`
  ranges, `M E S` every inner layer (so `M` on a 3×3 is the middle layer), `x y z`. A range
  without `w` is rejected as ambiguous. Moves keep the name they were written with, so printing
  gives back what was typed. Simplify merges runs on one axis (they commute) and repeats until
  stable.
- **Metrics**: HTM is the outer block turn metric on big cubes (a block holding an outer layer is
  1, an inner block 2, a rotation 0); QTM counts quarters of that; STM counts every non-rotation;
  ETM every move.
- **Wire format**: counts are decimal strings (JSON numbers stop at 2⁵³); coordinates are rounded
  to 6 decimals; a move lists only the orbits it changes; sticker spins are not sent, since the
  renderer turns meshes and can add them when pictures need them (M7). `JobResult` and `JobEvent`
  lost `Eq`, because the compiled puzzle holds floats. The browser compares bridge results as
  JSON, which both bridges produce with the same serialiser.
- **Moves are applied along precomputed cycles**, in place. Copying the orbit per move cost 570 ns
  on a 3×3; walking cycles costs 74 ns. Numbers for compile and count are in m1-plan.md; the
  10×10×10 count takes about 130 ms natively and 165 ms in WASM, so WASM is near native here.
- **Benchmarks use `criterion` 0.7 without plots or HTML reports**: the terminal numbers are what
  is compared.
- **Windows linking**: the `msvcrt.lib` failure from engine/README.md happened on this machine. The
  build ran from the Build Tools' `vcvars64.bat`; the Community install still lacks the x64
  libraries.
- **Not in M1**: scrambles and the TypeScript runtime (M2), and any family but cubes (M4).

## 2026-11-06 — M2: play a cube

Built: piece cells, turn naming and random-move scrambles in the engine; the `@twistforge/runtime`
and `@twistforge/render` packages; the Play page. [m2-plan.md](m2-plan.md) is the plan and the
record, with the measurements.

- **The engine sends each piece's cell** (its convex solid, face by face, each face a sticker or a
  cut) in the compiled puzzle. Why: the renderer needs solids, and cutting the puzzle is the
  compiler's job. The front end only rounds and insets what it is given. Compiling got about three
  times slower (4.9 ms for a 10×10×10), which is paid once per puzzle.
- **Meshes are analytic for now, not manifold-3d.** A body is the cell shrunk and then grown by a
  ball (exact for any convex cell, so every family in scope); a sticker is its polygon inset and
  rounded the same way in its plane. This overturns, for M2, the design's CSG step for pieces.
  manifold-3d comes in with the builder (M7), when shells stop being convex. Why: no WASM
  dependency and no worker for what is a few lines of geometry, and the meshes are testable as
  plain numbers.
- **Notation stays in the engine.** The design had the TypeScript runtime parse and print moves;
  instead, text goes to the engine and comes back as turns with names, and a drag's turn is named
  the same way (`algorithm` takes `turns` after `moves`). Why: a second SiGN parser would drift
  from the first, and the engine already answers in well under a millisecond. The runtime applies
  compiled moves and keeps undo/redo, nothing more.
- **"Solved" is asked of the engine after every move**, sending the turns since solved, so it stays
  defined by appearance in one place. The TypeScript state exists only so the view knows at once
  which pieces a layer holds; its tests require the engine's state after random turns.
- **Quick requests share one long-lived engine worker** (compile, read, name, scramble, solved),
  answered in order. Long jobs keep a worker each, so Cancel can still terminate them. The engine
  caches the last compiled puzzle per thread, so these requests do not recompile.
- **Scrambles are random moves for every size**, WCA-style: no two moves in a row on one axis,
  outer blocks of up to half the layers, the length from the definition (`scrambleLength`: 15 for
  the 2×2×2, 25 for the 3×3×3, then 20 per layer from 40 to 160). Random-state scrambles wait for
  the M3 solvers. The seed comes from the browser's `crypto`, since the engine has no entropy.
- **Drag to turn**: the candidate axes are those not nearly parallel to the touched surface
  (|cos| ≤ 0.8), and the one whose screen motion best matches the drag wins; the layer follows the
  finger and snaps to the nearest step, a flick past a quarter of a step counting as one. No
  per-puzzle code.
- **Two batched meshes** (bodies, stickers) instead of a mesh per piece: a 10×10×10 went from 1 953
  draw calls to 5. Each piece keeps a quaternion from home, renormalised after every turn.
- **Lighting**: a procedural `RoomEnvironment` for image-based light (nothing to fetch, nothing
  cross-origin), one shadow-casting light for the shadows between pieces, and a soft contact shadow
  under the puzzle, because a cast shadow on a ground plane read as a dark plinth. Tone mapping is
  Khronos PBR Neutral, which keeps sticker colours true. Three.js 0.186 has dropped
  `PCFSoftShadowMap`, so shadows use `PCFShadowMap`.
- **Not done, on purpose:** ambient occlusion and level of detail. The budget measured on the
  desktop leaves no reason yet; a phone is the first place to look.
- **Versions:** Three.js 0.186.0 (0.187 was a week old), `@types/node` 24 for the tests that load
  the WASM in Node.
- **Not verified:** a real phone (touch, GPU time), and installing the PWA.

## 2026-11-06 — M3: solve a cube

Built: the generic commutator solver, optimal distance tables, two-phase, staged solving for big
cubes, random-state scrambles, the `solve` job, and the solution player.
[m3-plan.md](m3-plan.md) is the plan and the record, with the measurements. True reduction for
big cubes is not built; see the last points.

- **The solvers live in `engine/core/src/solve/`, not in a crate of their own.** The design's
  layout had `engine/solvers/`. But `protocol.rs`, in `core`, runs every job, so a separate crate
  would need `core` to depend on it (a cycle) or the job runner to move out of `core`, against
  AGENTS.md ("the wire format is defined once, in `core/src/protocol.rs`"). A module keeps one
  entry point. Revisit if `core`'s build time starts to hurt.
- **The generic solver uses every single-layer turn**, the reference corner's faces included. With
  them left out, a 3×3×3 has no corner commutator of the searched form (`[R' D' R, U]` needs two
  opposite faces). The state is turned as a whole so the reference corner is at home instead, which
  keeps "solved" a single target. Only the stage that feeds the corner table holds it still.
- **Commutators are `[x y x⁻¹, b]` of single-layer turns, kept only if they really are pure
  3-cycles, then closed under conjugation.** That form covers every orbit of every cube, and
  conjugation reaches every 3-cycle with every twist, so twists need no search of their own: two
  3-cycles in opposite directions twist. Why not more forms: none was needed, and each costs
  search time on the 10×10×10.
- **Two-phase is built from the engine's orbits, not from a hand-written cube.** Its coordinates
  and move tables come from applying the compiled turns, and the orientation convention the
  compiler already has (`U D F B R L`, reference sticker on the lowest face) is Kociemba's. So the
  same code solves the 3×3×3 and the corners and middle edges of every odd cube; all it is told is
  which orbits and which axis are U–D, and that is checked when the tables are built.
- **Two-phase stops on nodes, never on time**: at a solution of at most 20 moves once 200 000
  nodes are searched, or at 2 000 000. The engine has no clock (M0), and a node budget makes the
  answer the same through both bridges, which the bridge check now tests. 20.1 moves on average,
  about 100 ms a solve in the browser.
- **Optimal solving is a generic distance table over part of a puzzle**, not a 2×2×2 solver. The
  same table solves the corners of every even cube, and will serve the Pyraminx and small
  cuboids (M4).
- **Big cubes are solved in stages**: a parity stage, the 3×3×3 part by the small-cube solvers with
  outer layers, the rest by commutators. That is about a quarter shorter than commutators
  throughout on a 4×4×4, and a few per cent on a 10×10×10, where the centres dominate.
- **Every solution is checked by look before it is returned**, and a failing specialised solver
  falls back to commutators. A solver asked for by name that does not apply fails rather than
  answering by another method, so the UI never labels an answer wrongly.
- **Solutions are renamed through the frame's rotation, never prefixed with one.** A solved puzzle
  turned as a whole looks solved, so `x y` would only be noise.
- **Random-state scrambles for the 2×2×2 and 3×3×3**, as WCA does, when no `length` is asked. The
  2×2×2's are at least four moves from solved (WCA's rule), the 3×3×3's at least two.
- **Solver tables are cached per puzzle in a process-wide map** behind a mutex, shared by the
  service's threads. In the browser, solves and scrambles run in a **solver worker that lives
  between jobs**, so the tables are built once per tab; Cancel still terminates it (the M0 rule),
  and the next job rebuilds them (under a second). Quick requests keep their own worker, so a long
  solve never delays "is it solved".
- **The player's position is read off the history**, not kept beside it: playing records moves,
  going back undoes them, and any other move makes the solution stale. Undo and redo work through
  a solution for free, and the two can never disagree.
- **A second dev-server entry** (`ui-alt`, port 5174) in `.claude/launch.json`, for when another
  session already holds 5173.
- **Open: true reduction** (centres, edge pairing, the 3×3×3 with parity algorithms), the last line
  of M3 in the design. It would take a 4×4×4 from about 230 moves (HTM) to about 60. It is the
  next piece of work, before M4, unless the owner says otherwise.
- **Not verified:** a real phone. The Compose smoke test has a solve step now, but Docker was not
  run for this milestone; the step was run against the local host instead.

---

## 2026-11-06 — Docker build fix: every UI workspace package in the dependency layer

- **The host Dockerfile copies each workspace package's `package.json` before `pnpm install`**
  (so the install layer caches), and M2 added `packages/render` and `packages/runtime` without
  adding them there. pnpm then installed only 3 of the 5 projects, `three` was missing, and
  `docker compose up --build` (so `start.ps1`) failed at `vite build`. Both are listed now. **A new
  UI package needs a `COPY` line there too.**
- **`start.ps1` runs Compose with `--progress plain`.** Its output is piped to `Out-Host`, so it is
  not a console, and Compose's interactive renderer can fail with "failed to get console: The
  handle is invalid." Plain progress works piped or not.
- This is the Docker run the M3 entry said was missing: the stack builds and reports healthy.

---

## 2026-11-06 — Play UI: panel-only scroll, scramble from here, Play keeps its state

- **On wide screens the window never scrolls.** The shell is `100dvh` and the Play grid row is
  `minmax(0, 1fr)`, so a long panel scrolls inside itself and the 3D view stays where it is. The
  Status page scrolls inside its own box the same way. Narrow screens still stack and scroll as a
  page.
- **Scramble starts from the current state.** It no longer resets the view first. The page keeps
  every move as a list of turns from the solved state (the solved check and the solver read that),
  so the earlier scramble and the moves made since are folded into the scramble list and the new
  moves are added after them. Reset is the way back to solved. A random-state scramble applied to
  a fixed state is still a uniformly random state.
- **Play stays mounted while Status shows**, hidden with `hidden`, instead of unmounting. Position,
  moves, solution and the typed text survive a visit to Status. Its keys are ignored while hidden
  (`active`), and the view skips a zero-sized stage, so nothing resizes or draws. Status still
  mounts fresh each visit, since it re-runs its checks.

---

## 2026-11-06 — M4, first slice: the Pyraminx and the Megaminx

Built: the two generators, their notation, the Pyraminx's optimal solver, the Megaminx through the
generic solver, and the Play page's puzzle picker. [m4-plan.md](m4-plan.md) is the plan and the
record, with the measurements. Both state counts match the published figures
(75 582 720 and 1.0067 × 10⁶⁸), and neither family has a code path outside its generator.

- **Only the classic sizes are offered**: Pyraminx 3 and Megaminx 3. The generators take a size and
  compile for more, but the group-order tests are the oracle (AGENTS.md) and no size past the
  classic has a figure to compare with. The Master Pyraminx counts 217 225 462 874 112 000 here;
  sources quote 2.68 × 10¹⁵, "about 217 quadrillion" and 4.33 × 10¹⁹. That is not an oracle, so
  the sizes wait.
- **The Kilominx is not offered, and cannot be built from face-axis cuts.** Its faces are five
  corner stickers meeting in the middle; the lines between them lie in planes through a face's
  axis and an edge midpoint, which no face axis is perpendicular to. A cut at the edge middles
  gives the Megaminx's pieces instead, and a cut through the face centre splits each corner by
  how many neighbours' caps cover it. It waits for axes through edges (the studio's mechanisms).
  This amends the design's table (which lists the Kilominx under the Megaminx family).
- **Cut depths.** The Pyraminx's cuts are equal thirds. The Megaminx's are at `1 − j(√5 − 2)` of the
  inradius (0.764 for the first): where they cross each edge that leaves a corner, at `cos 72°` of
  its length from the corner, which is how a real one is cut. Any cut between the second and
  third rings of vertices gives the same group; this one gives the real proportions.
- **A definition says how its notation reads and how it is scrambled.** `NotationStyle` (SiGN, or
  WCA Pyraminx where `R` is the upper layers and `r` the tip) and `ScrambleBlocks` (from either
  end, or from the tip) are data on the definition, read by the one parser and the one
  scrambler. Alternatives that were not taken: a rule keyed on the family (against AGENTS.md),
  or SiGN for the Pyraminx (`r` would then be two layers, against what every Pyraminx player
  types).
- **The Pyraminx's base layer and middle layers are legal turns**, as a cube's slices are, so every
  state is "a hand-turnable state, turned as a whole". Solvers rotate the state back first.
  The notation prints them as layer numbers (`3R`, `2L`).
- **`++` and `--`** are read for any axis of order five or more (`R++` is two fifths clockwise,
  `R--` two fifths back), because that is how Megaminx scrambles are written. They print as `R2`
  and `R2'`.
- **Megaminx move letters are for typing, not for meaning**: `U D F B R L N G K H J M`, each axis
  listing the face at its tip and then its opposite. The table is in `megaminx.rs`. Names such
  as `DBR` do not fit a one-character letter, and the wire format has a `char`.
- **Spin is measured for one-sticker pieces only.** It is only used there, and the odd stickers of
  a Megaminx edge or corner have no spin to measure. Previously any sticker whose spin was not
  a whole unit failed the compile.
- **The commutator search got a second form**, `[x y x⁻¹, z w z⁻¹]`, for orbits the first form
  leaves without a 3-cycle. A Megaminx's edges need it. It is bounded by a pair count (40 million)
  so that big cubes, whose odd centres stay rigid whatever is tried, do not pay for it. The cubes'
  solver output is unchanged.
- **The Pyraminx is solved optimally in its eight moves** (the four vertex turns and four tip
  turns, each both ways), by iterative deepening: a table over the edges and axial pieces
  (1 866 240 indices, four bits each), plus the four tips as separate twists, bounded by the
  table's exact distance and by the number of wrong tips. A full table with tips would have 75 M
  entries. Table positions can now be *pinned* (never moved, but twisted), which the axial
  pieces need. The answer is flagged `optimal`; it is optimal in those eight moves, the ones
  WCA uses.
- **Random-state scrambles for the Pyraminx**, as WCA does: a uniformly random reachable table
  index and four random tips, solved, inverted.
- **Not verified:** a real phone, Docker Compose, CI. The WASM smoke tests, the service tests and
  the UI tests pass locally; the Play page was driven in the app's browser pane.

---

## 2026-11-07 — M4, second slice: every Pyraminx and Megaminx size

Built: the Pyraminx from 3 to 10 layers and the Megaminx at 3, 5, 7 and 9 (Megaminx, Gigaminx,
Teraminx, Petaminx), in engine, both bridges, solver and Play page.
[m4-plan.md](m4-plan.md#second-slice-every-size-2026-11-07) has the details and measurements.

- **The oracle is a published closed formula, per family**, from Michael Gottlieb's "Number of
  Positions of Generalized Twisty Polyhedra" (2008), checked orbit by orbit against the geometry.
  The compiled count matches it exactly for every size offered. This reverses the first slice's
  "wait for a figure": the disagreeing Master Pyraminx figures are one count with and without its
  tips (2.17 × 10¹⁷ and 2.68 × 10¹⁵), and the formula, not a quoted decimal, is the oracle.
- **The Pyraminx goes to 10 layers**, as the cube does; it is smaller than a cube of the same size
  (294 pieces against 488) and solves in under half a second.
- **The Megaminx stops at the Petaminx (9)**: four cuts below each face, the classic's one plus the
  three more the owner asked for at least. The Examinx (11) counts correctly but its solver tables
  take about 15 s natively; it can be added by raising `MAX_MEGAMINX_SIZE`.
- **Even Megaminx sizes are rejected.** The Master Kilominx's centre pieces meet in the middle of
  the face, which cuts perpendicular to the face axes cannot make (the same reason as for the
  Kilominx). The first slice's even sizes put a cut through the solid's middle, which is no real
  puzzle; that is gone. Alternative not taken: offer a "Master Kilominx" with a centre, which
  would look like one and not be one.
- **Megaminx cut depths changed past the classic.** Cut `j` crosses the edges leaving a face's
  corners at `j · 3 cos 72° / n` of their length, so every cut stays above `1/φ` of the inradius
  and each face shows the real puzzle's grid. The first slice's equal steps of `√5 − 2` put the
  Gigaminx's second cut too deep (no middle edges) and the Petaminx's through the corners. The
  classic's cut is the same as before.
- **A one-sticker piece's spin frame comes from its shape and is aligned along the moves.** The
  frame vertex is where the outline reads first (sides and angles), and each orbit's frames are
  then turned so that the moves of a spanning tree spin nothing. Without both, the Gigaminx did
  not compile (kite-shaped centres spun by fractions of a unit), and then its parallelogram centres
  got orientations they never show. Regular stickers keep their frames, so no existing puzzle's
  twists or counts change.
- **The commutator solver: carried orbits, a scaled second search, lone twists last.** No 3-cycle
  search for orbits whose places only ever move as the whole puzzle does; the second search
  applies only pairs that meet in a wanted orbit and, past 40 million pairs, stops at 64 seeds per
  orbit; a dense array for the cycle library; pieces that a move twists alone (a Pyraminx's tips)
  are left out of the parity stage and twisted at the end. Cube solutions are unchanged turn for
  turn, and so is the Megaminx's.
- **No new solver.** The bigger sizes are solved by commutators, labelled "efficient", 84 turns
  (Master Pyraminx) to 4 200 (Petaminx). A reduction solver would shorten them; it belongs with
  the cubes' true N×N reduction.
- **Names**: Master Pyraminx (4), Professor Pyraminx (5), then "Pyraminx n"; Gigaminx, Teraminx,
  Petaminx. Big-Pyraminx notation extends WCA's (`R` all but the base, `r` the tip, `3R`, `2-4R`).
- **The Play page** has a size row for every family and remembers each family's last size.
- **Not verified:** a real phone, Docker Compose, CI (the new release step runs the family
  solvers). Everything else was run locally: engine, WASM and service tests, UI tests, and the
  Play page in the app's browser pane.

---

## 2026-11-07 — Scrambles at the speed setting; click a centre to turn its face

- **A scramble plays at the speed setting**, one turn after another like turns made by hand,
  instead of in 1.8 s whatever its length. A Megaminx's 70 turns had 25 ms each, too short to
  see a slice move. Now each turn takes what the speed control gives (about 190 ms a quarter turn
  at speed 1), read as the turn starts, so moving the control mid-scramble changes the pace at
  once, and the queue's own hurrying does not apply. The cost is length: about 13 s for a Megaminx
  at speed 1 and 42 s for a Petaminx (10 s at the top speed, 4). A new scramble first finishes
  the one still playing, at once. Jumping through a solution keeps its fixed short time.
- **A click on a centre turns its face**: clockwise seen from that face, Shift+click the other
  way. A click is a press released before the drag threshold. A centre is any one-sticker piece,
  wherever it is on the face (every centre of a big cube, a Gigaminx's x- and +centres), and the
  face turned is the outer layer of the axis along the clicked surface's normal (`clickTurn` in
  `pick.ts`, no per-puzzle code). On a Pyraminx that axis runs through the opposite vertex, so a
  click turns the base layer under the face (`5B'`). The classic Pyraminx has no one-sticker
  pieces, so clicks do nothing there. Pieces with several stickers are left to dragging, since a
  click on a corner or edge does not say which of its faces is meant. A touch tap counts as a
  click, and so turns clockwise.

## 2026-11-07 — Piece bodies: unit planes and welded corners, so no seam is open

- **The renderer makes every plane a unit plane on arrival** (`unitPlane` in `vec.ts`). Planes
  cross the wire rounded to six decimals, which leaves an irrational normal such as a Megaminx's
  `(0.850651, 0.447214, 0.276393)` about 3 × 10⁻⁷ too long. `polytope` started each face on
  `normal × offset`, which lies on the plane only for a unit normal. So each face of a body sat
  about a micron off its neighbours, their shared corners failed to weld, and the edge strips and
  corner patches between them were left out. That showed as see-through seams on 56 of the 62
  Megaminx pieces (and most pieces of every larger size). Cube normals are exact, so cubes were
  unaffected. `polytope` now also starts each face on the plane whatever its normal's length.
- **Body corners within 10⁻⁵ are welded into one**, and the face rings drop the repeats and
  slivers this leaves. Where four faces meet at a corner (a Pyraminx's octahedra), rounded
  planes meet in a few points a fraction of a micron apart instead of in one. The shortest true
  edge of any body, over every family and size, is at least 0.1, so the weld cannot merge real
  corners. Flat faces are now built on the welded corners, so the strips meet them exactly.
- The wire format keeps its six decimals: making the renderer tolerate rounding is cheaper and
  covers any future irrational family. `mesh.test.ts` now checks that every body of a Pyraminx (3, 10)
  and a Megaminx (3, 9) is closed, with no edge lacking its twin.

## 2026-11-07 — M4, third slice: the octahedra and icosahedra, by faces and by vertices

Built: four families, each a generator, through engine, both bridges, renderer, Play page and
oracle tests. [m4-plan.md](m4-plan.md#third-slice-the-octahedra-and-icosahedra-2026-11-07) has the
geometry, the formulas and the measurements.

- **Both mechanisms for both solids**, as the owner chose: face-turning octahedron (2 … 10: the
  Skewb Diamond, the FTO, …), vertex-turning octahedron (3, 5, 7, 9: Trajber's Octahedron, …),
  face-turning icosahedron (2 … 5) and vertex-turning icosahedron (2 … 9). Four families in the
  protocol (`faceOctahedron`, `vertexOctahedron`, `faceIcosahedron`, `vertexIcosahedron`), not one
  per solid with a mechanism field, so a puzzle stays `{family, size}` everywhere.
- **The face-turning icosahedron stops at 5 layers** (980 stickers, the Petaminx's size); its ten
  axes make every size bigger than the Megaminx of the same size. The others go as far as their
  relatives: the FTO to 10 like the Pyraminx, the vertex-turning ones to 9 like the cube's odd
  sizes and the Petaminx.
- **Cut rules, each with its reason** (in the generators' docs): equal slabs for the face-turning
  octahedron (the Pyraminx's grid); the cube's cuts shrunk to `n/(3n − 4)` of the radius for the
  vertex-turning one (an even face grid, every cube piece on the surface, no three lines through a
  point); the Megaminx's rule for the face-turning icosahedron (same vertex rings, same limit of
  a half); equal steps over the window `2/3 < t < 1` for the vertex-turning one, counting the
  centre cut as half a step. A test nudges every cut of every size and requires the same pieces.
- **Even vertex-turning octahedra are rejected** (their middle cut runs along the solid's edges,
  so every piece would show one sticker). Even sizes of both icosahedra are offered: a cut through
  the centre is a real puzzle there.
- **The oracle for these families is a closed formula derived orbit by orbit**, since none is
  published past the classic sizes, checked against the compiled count for every size and
  against the published figures where there are some (Skewb Diamond, FTO, Trajber's Octahedron).
  This extends the second slice's decision rather than reversing it: a formula, not a decimal,
  and from the literature where the literature has one.
- **Colours**: eight for the octahedra; twenty for the icosahedra, in ten hues of two shades, the
  two shades on opposite faces, which never touch.
- **The parity stage places rigid orbits in stages**, each search using only the moves that leave
  the orbits already placed alone, falling back to the joint search. It took the 4-layer FTO from
  20 s to 0.17 s and changes nothing where there is at most one rigid orbit.
- **The icosahedra are not solved yet, and say so at once**: their five-sticker pieces and several
  of the face-turning puzzle's 60-piece orbits have no pure 3-cycle of the forms the library finds.
  The parity stage estimates the rigid orbits' arrangements first and returns `OutOfReach`
  (reported as *unavailable*) instead of searching in vain for 10 to 40 s. Alternative not taken:
  hiding Solve for these puzzles in the UI, which would be a per-family code path outside the
  solvers. Solving them (deeper 3-cycle search, twist macros for the tips) is a task of its own.
- **The renderer's sliver floor drops to 0.02.** The bigger icosahedra have pieces 0.024 to 0.042
  thick; the view's style follows the thinnest piece, so their seams are hairlines. Making the
  style robust to a few slivers is left for later.

## 2026-11-07 — The icosahedra solved: 3-cycles pure relative to an order of the orbits

Built: every face-turning (2 … 5) and vertex-turning (2 … 9) icosahedron is solved by the generic
solver and checked by look. [m4-plan.md](m4-plan.md#solving-the-icosahedra-2026-11-07) has the
measurements.

- **Relative purity instead of a deeper search for pure 3-cycles.** Where an orbit has no pure
  3-cycle and too many arrangements for the parity stage, its 3-cycles only need to leave alone
  the orbits solved before it. The library finds such seeds (commutators whose footprints meet in
  one piece of that orbit and nowhere in the orbits to protect) and an order of those orbits,
  which are solved first; the orbits with pure 3-cycles come last, as before. Reason: with ten or
  six axes, turns' footprints almost never meet in one piece of the whole puzzle, but they often
  do once only a few orbits count; this needed no new kind of search, only the overlap counted
  per orbit. Alternative not taken: longer pure seeds (commutators of commutators), which the
  previous slice found almost nothing with and which would be longer.
- **The power trick, only where the plain commutators leave no order** (the 2-layer puzzles, whose
  every turn is half the puzzle): `[wᵐ, z]` with `wᵐ` the identity on the orbits to protect. Its
  seeds are 22 to 86 turns; `[A, B]ᵐ` alone needed 420.
- **Twist pairs, not twist macros, for the odd vertex-turning tips.** The suggested approach (a
  macro per tip and a linear solve over ℤ₅) assumed the tips never move; the middle slab moves
  them as a rotation would, so commutators twist them in pairs, and the parity stage gives them
  the solved twist sum. Same order of turns, no linear algebra, no per-family assumption.
- **Only orbits that would make the parity stage give up take part.** An orbit without pure
  3-cycles that the parity stage can still place (an FTO's corners) stays rigid, so every puzzle
  that solved before builds the same library and gets the same solutions. `OutOfReach` stays for
  a puzzle where neither tier finds an order; none offered has one.
- **Solutions are not simplified**, on any puzzle (two turns of one layer in a row are not
  merged). Doing so would change every family's solutions, so it is left for a task of its own.

## 2026-11-08 — Shape-shifting cuboids: pieces carry their own pose

Built: the x×y×z cuboid, each side from 2 to 10, with every layer turning by a quarter, through
engine, both bridges, runtime, renderer and Play page. Not solved yet.
[m4-plan.md](m4-plan.md#fourth-slice-shape-shifting-cuboids-2026-11-08) has the details.

- **Shape-shifting cuboids are in scope.** The owner asked for cuboids whose non-square layers
  turn by a quarter too, changing the outline, over the 180°-only cuboids design.md planned (which
  put shape-shifting out of scope). The 180°-only cuboid is not built on its own: it is what the
  shape-shifting one does when only half turns and square faces are turned.
- **A pose per piece, not a permutation of places.** A turn that is not a symmetry of its layer
  has no fixed positions to permute, so a shape-shifting definition (`shape_shifting: true`)
  compiles to pieces plus the finite group of rotations the axes generate (24 for a cuboid), and
  the state is each piece's pose. A turn of a block of layers moves the pieces lying wholly inside
  it at the time, and is **blocked** while any piece lies across one of the block's cuts. Nothing
  in this is about cuboids: any definition can set the flag. Why: it is exact (rotations about the
  centre never overlap two pieces), it is what the renderer already did (each mesh carries its
  rotation from home), and it covers the squashed cube-shaped cuboids to come, whose blocking
  follows from the same geometry. Alternative not taken: slots for every place a piece can reach,
  with empty slots and a legality list per move, which keeps permutations but needs up to 24 times
  the places and an orientation group that is not cyclic anyway.
- **The axes run through the centre and the cuts stay where the solved block has them**, as a
  core would hold them. So a layer whose two sides differ in parity (2×3) comes out of a quarter
  turn half a cube off the grid and blocks the other two axes until its own axis turns it back;
  a cuboid with all sides even, or all odd, never blocks.
- **The inside is solid.** Every cell is a piece, the ones inside without stickers: they can lie
  across a cut or come to the surface. The renderer draws them all (a 10×10×9 has 900 pieces and
  370 000 triangles, at about 4 ms a frame on the development machine).
- **Solved by look, up to a turn of the whole puzzle**: every piece where a piece that looks the
  same was at home, reaching as far along each axis, with the same colours facing the same ways.
  A 2×3×4 turned over by `x` is solved; a centre spun in place is too.
- **The oracle is the cube.** A shape-shifting puzzle is not a group, so there is no order to
  count (`countStates` refuses). Instead a cuboid with equal sides must show, sticker for sticker,
  what the compiled cube shows after the same random turns, for 2 to 6; and the blocking, shapes
  and inverses follow from geometry worked out by hand (`tests/cuboids.rs`).
- **Scrambles draw only turns that leave every other axis free.** A quarter turn of a 2×3 layer
  locks the puzzle until its own axis undoes it and adds no state a half turn does not, so a
  scramble that took one spent its next moves on that axis alone (a 10×10×9 scrambled one axis
  only). A scramble starts from solved: the Play page resets a shape-shifting puzzle first, since
  a scramble made from solved can be blocked from anywhere else.
- **`algorithm` takes `from`**, the turns made before its moves: whether a typed move is blocked
  depends on where the puzzle is. The Play page also checks typed moves, drags and clicks against
  the runtime's mirror of the rule, so a jammed turn is refused at once with a message.
- **No solver yet; Solve is disabled for shape-shifting puzzles** (with a tooltip that says so).
  The commutator solver assumes a group. The plan: restore the cuboid's shape by search, then
  solve the rest with the half turns and square quarter turns, which are a group the commutator
  solver handles; whether every reachable state can be brought into that group is the open
  question, since shape-shifting can leave a sticker facing inwards.

## 2026-11-08 — Cube-shaped cuboids jam without shifting shape; the mechanism is "jamming"

- **How the cube-shaped cuboids behave, from the owner.** A 3×3×9 in a cube's outline (WitEden's)
  and a 3×3×5 whose two outer layers on each side are squashed into one regular layer never
  change shape: every quarter turn of a regular layer is always possible, and the thin slices are
  blocked once the puzzle is scrambled. The pose model of the entry before gives exactly that with
  no change: the 3×3×3's definition with uneven cuts on one axis, `jamming` set
  (`tests/cuboids.rs`). So no separate model is needed for them, only a generator and the picker.
- **`shape_shifting` is renamed `jamming`** (`jam.rs`, `Jamming`, the wire's `jamming` in place of
  `shapeShifting`), since the same mechanism serves puzzles that do not shift shape. What it says:
  turns need not be symmetries of what they cut, so pieces carry their own pose, and a turn is
  blocked while a piece lies across one of its cuts. The cuboid family keeps "shape-shifting" in
  its name, since it does. Done before the first commit, so nothing outside this repository saw
  the old name.

## 2026-11-08 — The cube-shaped cuboids: regions, and columns that do not block

Built: the 3×3×9, WitEden's 3×3×9 II and C4U's 3×3×5 in a cube's outline, through engine, both
bridges, runtime and Play page. [m4-plan.md](m4-plan.md#the-cube-shaped-cuboids-2026-11-08).

- **The thin layers run from U to D**, white and yellow being the faces the owner calls top and
  bottom.
- **The II's white and yellow centres are three upright strips each, a whole cube deep**, like
  the side centres, read from the owner's description (the product page could not be fetched);
  the owner confirmed the strips show on the face. They are built with **regions**: a part of the
  solid the turning cuts leave whole, cut by planes of its own. Why regions rather than more cut
  planes along x: cuts at ±1/9 would make thin x layers everywhere, with turns and drag targets that
  never exist on the puzzle. Regions are also how the app can later build any such cube.
- **Pieces across a cut that make a column round the axis do not block.** The owner's II turns
  its thin slices at solved, yet the strips lie across the thin top cuts. A column (the outline of
  the crossing pieces, seen along the axis, is carried onto itself by the turn, and nothing that
  turns overlaps it) stays, and the rest turns round it, as a layer turns round a centre. Anything
  else across a cut still blocks, so every earlier test holds unchanged. Alternative not taken: a
  flag on the strips saying they never block, which would be a per-puzzle path and wrong once the
  strips are carried somewhere they do block.
- **Both strip sets run across x.** Whether the real II's yellow strips run parallel or square to
  the white ones is not known; it changes the reachable states, not how the puzzle turns.

## 2026-11-08 — No turn may leave pieces hanging free

The owner scrambled a 2×2×6 and pieces ended up in the air, joined to nothing: the jamming rule
only refused turns with a piece across a cut, and on a cuboid of one parity that never happens,
while a block holding only part of a layer's section swings round the centre and can come to rest
touching nothing.

- **After every turn the puzzle must hold together**: every piece joined to the rest through
  pieces touching face to face. Checked on a grid fine enough that every piece covers whole cells
  in every pose, for puzzles with three square axes (every jamming puzzle so far). A refused turn
  says "it would leave pieces hanging free". Why connectivity and not something stricter (a block
  must contain the axis, or stay in contact all the way round): it is what the owner observed to
  be wrong, it follows from the geometry alone, and it keeps every turn a real cuboid allows. A
  turn that holds together at both ends but would lose contact half-way round is still allowed;
  if the owner's puzzles refuse such turns, that is the next refinement.
- **Only turns that fill other cells are checked**, since every reachable state holds together;
  and the scramble draws a candidate before checking it (rejection, still an even draw), so a
  10×10×9 scramble stays at 0.1 s instead of 3 s.
- **A drag checks on release**: while dragging, only a piece across the layer's cuts stops it
  (the amount is not known yet); a turn that would leave pieces hanging springs back with the
  message.

## 2026-11-08 — Inside faces show only on the sides of pieces that stick out

The owner scrambled their 4×4×6 by hand and could not make a black face show on an outer face:
"The interior black faces only show when individual pieces protrude from a face (but are still
attached to the puzzle on one side)." The app's scramble did show them there, and earlier a
scrambled 2×2×10 looked as if it could not hold together. Their 2×2×4 and 4×4×6 are "essentially
a 4×4×4 and 6×6×6 cube with parts removed".

- **A turn is refused if it would turn an inside face outward.** Every pose stays inside the
  smallest cube round the puzzle. A face without a sticker may show only on a piece that reaches
  that cube's surface, and only facing across the axes along which it reaches it: the side of a
  piece that sticks out. Never along them (the piece's top, or its foot towards the middle), and
  never on a piece inside. Checked after every turn, on the grid holding together uses.
- **Why this and not the alternatives tried:** a rule that a layer turns only on an axis
  running through it (tried after the owner's `U F` on a 2×2×6, never committed) still let a
  4×4×6 show bare faces, and needed patching each time a new case came up. Fixing the shape for
  good (half turns only on non-square layers) was too strict: real puzzles do shape-shift. This
  rule is what the owner observed, it needs nothing per size, and it gives what real puzzles do:
  2×2×4, 3×3×5 and 4×4×6 shape-shift, while longer towers (2×2×6, 2×2×10, 3×3×7) keep their
  shape and turn their long sides by halves. That also ends the loose 2×2×10 shapes and the
  hidden column coming out of a 3×3×7.
- Holding together stays as a second rule; whether this rule makes it redundant is not proved.
- **Still open:** cuboids whose sides differ in parity (2×3×4) keep their quarter turns that go
  half a cube off the grid and jam, though a forum account says a real 3×4 layer only turns by
  halves; and the N×N×N's outer layers are not separate layers yet, so pieces that stick out from
  a face cannot be turned on their own.


## 2026-11-08 — Puzzle icons

The owner asked for the Play page's puzzle buttons to become icons, to save space, and for the
cuboid's three size rows to become dropdowns on one line without labels.

- **One icon per family, all nine on one row.** Each is a small line drawing of the solid with
  its cuts, and one turning layer tinted in the accent colour, so the face- and vertex-turning
  octahedra and icosahedra tell themselves apart by the shape of that layer. The name is the
  button's tooltip and accessible name, and the picked puzzle's name (the engine's) now stands
  before its status, since the buttons no longer say it.
- **The icons are drawn in the front end, from a few corners and planes** (`ui/apps/twistforge/src/play/icons.tsx`),
  not from the compiled puzzle. They are pictures, not the puzzle: the picker shows every family
  before any is compiled, and compiling nine puzzles for nine icons would cost far more than it
  tells. Nothing in play reads them, so the rule that the front end never re-derives geometry is
  kept where it matters. Drawn by code rather than by hand, so every one is exact and a new
  family's icon is a few lines.
- **The cuboid's size: three dropdowns, x × y × z,** each named for screen readers by its axis.
  The other families keep their size buttons: one row each already.


## 2026-11-08 — A header comment on every function and class

The owner asked for the whole project's code documentation to be brought up to date, with a header
on each function and class that says what it is for.

- **Every function, type and class gets one, not only public items.** `missing_docs` already held
  the engine's public API to it; the gaps were private helpers, trait impls, test helpers,
  benchmarks, the C# test classes and most of the front end's local functions. About 280 headers
  were added across the three toolchains, and file headers where a file had none.
- **Each toolchain keeps its own form:** `///` in Rust (on the `impl` for a trait impl), XML
  `<summary>` in C#, `/** */` in TypeScript, and a one-line `//` for a closure inside a function,
  where a block comment would outweigh the code.
- **Test functions are left as they are.** Their names are sentences that say what they check
  (`a_cube_is_solved_through_the_service`); a header would repeat them.
- **Two public docs linked to private items** (`REPORT_EVERY`, `jam::draw`), which breaks the
  links in the published docs and fails `cargo doc` with warnings denied. They now name the
  item in code style instead.

## 2026-11-09 — A layer carries the pieces held only through it

The owner's 2×2×4, shape-shifted so that one cube is left in `F`: turning the plane behind `F` was
refused ("it would turn an inside face outward"), but on the real puzzle that turn is made and the
cube in `F` turns with it. The rule was right about the end state (the cube's bare foot would show
if it stayed) and wrong about the motion: the cube has nothing else to hold it, so it rides along.

- **A turn refused for an inside face or for leaving pieces hanging free is made with its block
  widened** to the end of its axis, on the side that lets it pass (`PoseState::make` in `jam.rs`,
  `makeTurn` in the runtime). A piece across a cut still blocks outright, an outer layer is never
  widened (the whole axis would only turn the puzzle over), and if both sides or neither pass, the
  turn stays refused for its own reason, since a hand could not say which way it goes.
- **Why this and not a per-piece "stuck to" relation:** it needs nothing per puzzle and follows
  from the rules already there. Searched exhaustively near solved (2×2×4 to five turns, 3×3×5 to
  four, 4×4×6 to three), every inner layer refused for an inside face is made this way and always
  on exactly one side; over 100 000 random turns on five cuboids, both sides never passed. A wide
  turn carries every piece of the outer layers, which matches the owner's puzzle where those
  layers hold only stranded pieces; if a real puzzle ever holds a piece there by something else,
  this is the place to refine.
- **The move is recorded as made**: `R U 2F` comes back as `R U Fw` in the algorithm job's
  `moves`, `turns` and `inverse`, and a drag commits the wider turn. So the move list says what
  happened and undo turns back exactly what turned (from the state a turn reached, its own block
  turned back is never blocked). The wire format is unchanged; only what it reports is.
- **Scrambles keep the strict turn** (`PoseState::turn`): a wide block is a scramble candidate of
  its own, and a scramble records exactly what it drew, so seeds still give the same scrambles.
- **A drag carries the pieces from the start**, read for a quarter turn, so the cube in `F` turns
  with the pointer; the release checks the amount it snapped to, and if that carries other pieces,
  they join for the rest of the turn.

## 2026-11-09 — Jamming and bandaged puzzles are to be solved through their shape graph (spike)

The owner asked for a solver for the shape-shifting cuboids and for bandaged cubes, one of which
they own: a 3×3×3 with the `UFR` corner free, one edge fused with its two centres and every other
piece fused in pairs, turning only `U`, `F` and `R` at home. A spike measured the approach
([m4-plan.md](m4-plan.md#spike-the-shape-graph-2026-11-09), `engine/core/examples/shape_graph.rs`).

- **The approach: shape × colouring.** Which turns are legal depends only on the shape (which
  kind of piece is where, which faces carry stickers, which pieces are fused). A solver restores
  the shape by search in the shape graph S, then solves the colours in G\*, the group generated
  by the loops at the home shape (Schreier's lemma over a spanning tree of S), with the existing
  Schreier–Sims and commutator machinery. Why: it reuses the group tools, gives an exact state
  count (|S| × |G\*|) as the oracle these puzzles lacked, and has no per-puzzle path. The design
  table's earlier plans (half turns and square quarter turns for the cuboids, IDA\* for bandaged
  cubes) are special cases or fallbacks of it. Evidence: the claim held on every random state
  tried, and |S| × |G\*| matched an outright count on the 2×2×3 (13 547 520) and the bandaged
  3×3×3.
- **The owner's cube is small enough for an optimal table.** All 16 fusings that fit the
  description (48 counting the three turns about the free corner) have 440 shapes up to rotation
  and G\* of order 2 520 (even permutations of the seven corner+edge blocks): 1 108 800 states up
  to rotation.
- **The shape graph is small for small cuboids and large for big ones.** 2×2×3 to 3×3×4 have 1
  to 2 187 shapes; 3×3×5, 3×4×5 and 4×4×6 grow 10–30 times a level and were stopped at the cap.
  For those, the shape phase needs a heuristic search and G\* loops from a bounded search; not
  measured yet.
- **The owner's cube is fusing [6]** (`--list`), which they picked from drawings of all 16:
  `BL+L+B BR+R DB+D DBL+DL DBR+DR DF+F DFL+FL DFR+FR UBL+UB UBR+UR UFL+UF UL+U`, `UFR` free.
- **Still open:** how bandages
  enter the engine. The spike fuses groups of cells outside it; the definition's `regions` are
  convex and cannot describe an edge fused with two centres, so the engine needs fused groups of
  cells (a list of cell sets on the definition, enforced in `jam.rs`). Not settled yet.

## 2026-11-09 — Bandaged cubes in the engine; the owner's cube solved optimally

Built: the owner's bandaged 3×3×3 (fusing [6] of the spike, `UFR` free) through engine, both
bridges, runtime, renderer and Play page, with an optimal solver.
[m4-plan.md](m4-plan.md#fifth-slice-bandaged-cubes-2026-11-09) has the details.

- **Bandages are fused groups of cells, on a jamming definition** (`PuzzleDefinition::bandages`:
  each group a list of points, one inside each fused cell). A turn that would move part of a group
  is blocked (`Why::Fused`, "it would split pieces that are fused together"), and a hand never
  widens its way past one (`make` treats it like a piece across a cut). Why groups of cells and not
  regions: regions are convex and the owner's edge fused with its two centres is an L. Why not one
  piece made of several cells: a piece's reach is a box, which for an L covers the core's cell and
  would wrongly fill the grid that holding together and inside faces are checked on. Why the
  jamming (pose) model, although a bandaged cube's turns are symmetries of the cube: whether a
  turn can be made depends on the state there already, and the runtime's mirror, the refusal
  messages and the renderer come with it. A non-jamming definition with bandages is refused.
- **The generator** (`bandaged.rs`) writes groups as positions by face letters (`BL+L+B`). The
  owner's cube is the model `one-free-corner` on the wire, "Bandaged 3×3×3 · one free corner" in
  the app; to be renamed if the owner names the product.
- **The solver is a complete distance table** (`solve/poses.rs`), not the spike's two phases:
  the owner's cube has only 1 108 800 states up to a turn of the whole puzzle, so a breadth-first
  search over all of them is optimal and simple. States are told apart by look and stored once per
  orientation (turned by a *frame symmetry*, a rotation that maps the axes and cuts onto
  themselves). Which turns are possible is asked of the full rules once per shape and reused, the
  spike's finding that legality depends on the shape alone; every solution is made again with the
  full rules and checked by look. The table holds exactly the spike's 1 108 800 states (a test),
  and builds in 2.9 s natively and about 3 s in the browser, once per worker. Every block short of
  a whole axis is one move (slice turns count one); `optimal` says so in the protocol's docs.
  Puzzles past 3 million states are refused as too big.
- **Solve is offered for the bandaged family only.** The engine would try any jamming puzzle,
  but the cuboids have billions of states and would search for a while before giving up; the
  Play page keeps Solve disabled for them, with a tooltip. Their solver remains the spike's plan.
- **Scrambles of a bandaged cube turn slices too** (`ScrambleBlocks::EveryLayer`): often only a
  slice and a face can turn, and a scramble of faces alone ran into dead ends after four or five
  moves. **A jamming scramble now backs out of a dead end** (a state where only the block just
  turned can turn): it takes the move back and tries another turn from there, remembering per
  state which turns led nowhere, up to 200 times a scramble. Cuboid scrambles change only where
  they used to stop early.
- **The renderer bridges fused neighbours**: a cell from the middle of one to the middle of the
  other, meshed like any cell and carried by the first, so a fused group shows as one block with
  joined stickers. A drag that starts on the thin bridge counts as on that piece.
- **The picker has ten icons on one row**; the bandaged cube's is a 3×3×3 whose top layer is
  fused into blocks round one free corner.

## 2026-11-09: The cuboid solver

The owner asked for the solver to be extended to the cuboids, once the bandaged cube had been
merged into `main`. Built on the shape-graph spike's plan, the shape first and then the colours.
[m4-plan.md](m4-plan.md#sixth-slice-the-cuboid-solver-2026-11-09) has the details and the
measurements.

- **Two phases, one new method** (`solve/shapes.rs`, `Method::Shape`, `shape` on the wire):
  phase 1 restores the home shape, phase 2 solves the colours with move sequences that keep it.
  Every solution is replayed with the full rules and checked by look, as the table's is. `Auto`
  takes the pose table where it fits (every bandaged puzzle; a cuboid whose shapes are all known
  and whose states fit, which today is the 2×2×3, solved optimally) and the shape solver
  otherwise.
- **Phase 2 reuses the group solvers on H**, the shape-keeping moves compiled as an ordinary
  puzzle: the same faces, axes and cuts, each axis's order lowered to the step that keeps the shape
  (half turns; quarter turns of square layers). Why: H is a puzzle the engine already compiles,
  so a cuboid with equal sides gets the cube's solvers (two-phase, staged) and every other gets
  commutators, with no code for cuboids. Its layer moves are checked against the jamming turns
  sticker for sticker before use. Alternative not taken: a synthetic compiled puzzle whose moves
  are the loops, for the commutator solver; it would have needed orbits merged by hand and the
  commutator solver's search shapes rethought.
- **G\* is bigger than H** where the cuboid shifts shape (72 × on a 2×3×4, 2 × on a 3×3×4,
  16 × on a 3×3×5): loops reach colourings that the shape-keeping moves cannot. A colouring
  outside H is moved into it first by a short product of loops, found breadth-first with
  Schreier–Sims membership.
- **A second generic solver: Minkwitz's word tables over a stabiliser chain** (`solve/words.rs`).
  Why: the commutator solver cannot finish some of these groups (a 2×3×4 or 3×4×5 turns only by
  halves, and its orbits of four have no pure 3-cycle and too many arrangements for the parity
  stage), nor states with orientation rules beyond a twist sum; the tables work for any group
  given by generators. Their solutions are longer, so they are the fallback, not the first choice.
- **Loops come from two searches.** The spike's: every edge outside a breadth-first tree over
  shapes round home closes one (Schreier's lemma); where every shape is known, all are looked at
  and G\* is exact (the tests compare the spike's orders). Where not, random walks out past the
  table and phase 1 back home: the edges round home only close short loops, and on a 3×3×5 they
  found 2 × |H| of the 16 ×. A state outside the loops found is reported as beyond reach, not
  solved some other way.
- **Phase 1 is a heuristic descent, not optimal.** The estimate is, over the pieces, the moves
  each would need alone to reach a home placement. Each step takes a single move that lowers it,
  else a commutator or conjugate of two moves, else a short best-first search; a dead end starts
  a new descent with random improving moves, up to 16 descents and a budget of shapes. Why not a
  complete search: a 3×3×5's shapes grow ten- to thirty-fold a level, and checking which moves are
  allowed costs about 10 µs a move, so a table past three or four levels takes minutes.
- **Moves in a fixed frame are single layers and blocks from an end** (`Blocks::FixedFrame`):
  the turns a hand makes, widened ones included. Middle blocks of several layers multiply the
  moves on a big cuboid for little gain. The table keeps every block, up to a turn of the whole
  puzzle, as before.
- **Solve is offered for every puzzle.** The engine says why where it cannot: the cuboids with
  two sides two apart and of one parity, from 3×4×5 and 4×4×6 up (34 sizes, the owner's 4×4×6
  among them), and the 3×3×9s, whose phase 1 ends in dead ends; and 9×10×10, whose group is too
  big for the word tables. Of the 165 cuboid sizes, 129 solved both seeded scrambles of the
  sweep. The hints on the Play page say which.

## 2026-11-09 — The lighting turns with the camera

Orbiting moved the camera round a puzzle lit from fixed points in the world, so the shading and
the shadows travelled across the pieces as one looked round: it read as walking round a still
puzzle, where it should feel like turning the puzzle in one's hands under a lamp.

- **The light, its target and the ground ride on a rig that follows the camera's rotation**, and
  the room's reflections turn with it (`scene.environmentRotation`). The rig's rotation is the
  camera's rotation away from where the view was framed, so a freshly framed puzzle looks exactly
  as before, and the soft shadow stays under the puzzle on screen, from any side. Why this and
  not rotating the puzzle under a fixed camera: the two look the same, but picking, the drag
  picker's projections, click-to-turn and the turn animation all work in world space with the
  pieces at rest at the origin. Turning the lights changes none of them; turning the puzzle would
  mean either replacing the orbit controls (damping, zoom, pinch) or driving them on a hidden
  camera, and carrying every hit point and projection through the puzzle's rotation.

## 2026-11-09 — Satin plastic with a fine grain

The owner found the puzzles too shiny: glassy stickers (full clearcoat, roughness 0.3) on a
polished body read as a render, not as plastic in the hand.

- **Rougher materials with little lacquer**: the body at roughness 0.62 with a trace of
  clearcoat, the stickers at 0.48 with a quarter. Highlights spread instead of mirroring the room.
- **A procedural grain** (`render/src/grain.ts`): smooth noise of each piece's home position
  tilts the shading normal slightly and varies the roughness, about sixty grains across the
  smallest piece; the clearcoat keeps the smooth normal, as a lacquer over a textured surface
  would. Why procedural rather than a texture map: the meshes have no texture coordinates (they
  come straight from the engine's cells), there is no file to fetch, and noise of the home
  position stays on the piece as it turns. The grain fades out where it would be finer than about
  two pixels, so a 10×10×10 seen whole does not shimmer; it shows from close up.

## 2026-11-09 — Megaminx edge pieces as wide as on the real puzzles

The owner found the Megaminx's edge pieces too wide. Its cut crossed each edge at `cos 72°`
(0.309) from either corner, which left the middle edge piece 0.382 of the edge, wider than the
corner's 0.309. The bigger sizes divided the same stretch evenly, so their wings and middle
edges were wide too.

- **Cut `j` now crosses the edges leaving a face's corners at `2j / (4k + 1)` of their length**
  (`k = (n − 1)/2`). Each edge is crossed from both ends, so along it the corner piece takes
  `f_1`, each wing `f_j − f_(j−1)` and the middle edge piece `1 − 2 f_k`. These fractions make a
  corner and every wing the same length and the middle edge piece half of it, as the owner asked
  and as the real puzzles are cut: 0.4 / 0.2 / 0.4 on the Megaminx (cut at 0.694 of the
  inradius), 2/9 for the Gigaminx's corners and wings, 2/17 for the Petaminx's.
- **The pieces are the same.** The deepest crossing, the Petaminx's 8/17, is still below a half,
  so every cut stays above `1/φ` and the face keeps its grid. The group-order tests, the family
  tests and the bigger sizes' commutator solves pass unchanged.
- **The face-turning icosahedra keep the old rule.** They took it from the Megaminx for its
  geometry, not its looks, and there is no real puzzle to match; changing them was not asked for.

## 2026-11-10 — Phase 1 by the free turns: the shape is a group puzzle

The owner: the solver cannot solve the 4×4×6 nor WitEden's 3×3×9 II, both of which they own and
both of which people solve by hand; is there one algorithm for the whole class? There is, and it
is built. [m4-plan.md](m4-plan.md#seventh-slice-the-free-turns-2026-11-10) has the measurements.

- **The turns nothing ever blocks form a group, and restoring the shape is a group puzzle.**
  Measured first (`engine/core/examples/free_turns.rs`): on every cuboid tried, a set of
  block turns is never refused over random walks, and every other possible turn leaves the
  shape alone or leads to the shape one or two of those turns lead to, with two exceptions
  (below). So every shape a scramble reaches is the home shape moved by the free turns, which
  always work and therefore compose like an ordinary puzzle's. On a 4×4×6 they are the turns of a 4×4×4 (each cap turning with the layer under
  it); on a 5×5×7, of a 5×5×5; on the 3×3×9s, of the 3×3×3 their thirds make; on a 3×5×7,
  quarter turns of the 5×7 sides and half turns of the rest. Why this and not a better search
  (a bigger table, a pattern database, more restarts, the candidates the last entry listed): a
  search over shapes has dead ends because it does not know the shapes are a group's orbit; a
  group puzzle has none, and the engine already solves those. It is also what a person does
  ("a 6×6×6 with parts removed": solve the inside so that the bare faces are back under the
  caps).
- **The free turns are found by sampling, not derived** (`solve/free.rs`): per axis, the cuts
  whose block from the tip no state on the way of a few scrambles refuses, and by which step.
  Why sampling: it needs nothing per family, and a turn wrongly taken as free cannot give a
  wrong answer, only a refused turn, after which the search takes over. The states are the
  scrambler's own: a first version walked by any possible turn and took states with a 3×4 layer
  off the grid as normal, which left a 3×4×5 no free turn at all.
- **They are compiled as an ordinary puzzle** on the solid they sweep the puzzle through (a
  4×4×6 fills its 6×6×6 cube), the way the shape-keeping turns already are, and the scrambled
  shape is read as one of its states. So the group solvers apply as they are: two-phase where
  the free puzzle is a 3×3×3, the staged solver where it is a bigger cube, commutators
  otherwise, and word tables where the commutator solver cannot finish a group turned by
  halves. Each piece of the free puzzle holds a cluster of real pieces; what a cluster looks
  like at every place is found by following the free puzzle's own moves, so no convention of
  the compiler is relied on.
- **A state is read off a look with the stabiliser chain**
  (`StabiliserChain::element_where`): the chain is searched level by level for an element that
  puts, at every place, a piece that looks like what is there. Why not assign alike pieces any
  which way: the result is seldom in the group (wrong parity, wrong twist), and on a group
  turned by halves the rules are finer than a parity. Random restarts alone failed too often
  there, so the search steps back, and the chain's base lists the pieces fewest others look
  like first, so that alike pieces, chosen last, take up whatever the rest leaves. This is also
  the membership test for scanned states the design asks for.
- **Phase 1 brings home, piece for piece, everything the free turns carry rigidly.** A turn
  that is not free (a cap alone) moves what *rides* (the caps) against what it rides on.
  Which pieces are which is asked of the group, per state: every clustered piece is pinned to
  the pose it is in; where no element does that, one piece per cluster is, its *bearer*, the
  member nearest the middle of the puzzle. Why: phase 2 by long random loops gave answers of
  2 700 to 5 000 moves on a 4×4×6; with the inner 4×4×4 home with its colours, phase 2 has
  only the caps, and a scramble that never turned a cap alone is solved by phase 1 outright.
  Tried first and kept only as the last resort: letting go of whole classes of pieces from the
  outside in. "Outside" was distance from the middle, and a cap's centre is nearer the middle
  than the inner cube's corners, so on a 6×8×10 it let go of 47 classes of 75 where the caps
  are a dozen, and what was left unpinned came home scrambled.
- **Rider loops replace the random loops where there are free turns.** Wherever a turn that is
  not free is possible, it and the free turn to the same shape (its twin, chosen to move the
  bearers alike) differ by a loop that moves only riders. A twin can only be the block of free
  layers just round the turn's block or just inside it, which leaves two candidates to try
  instead of every free turn of the axis: that took a 6×8×8's tables from 38 s to 11 s. The
  loops are looked for at every shape within two free turns of home and on random walks of
  growing length, with every block of layers, the middle ones too: a walk found a turn of
  everything between a 3×5×7's caps, thirty free turns from home, that nothing near home does. What a loop does is worked out by
  making it from the solved puzzle; taking it from the walk's own state, which earlier turns had
  already moved riders in, gave wrong permutations, which the check by look caught.
- **Every way of solving the colours is now checked before it is taken**, made with the full
  rules from the state at hand, and passed over for the next if it does not end looking solved.
  The check at the end of the solve stays.
- **The free turns are trusted only if they bring three scrambles home** when the solver is
  built. A 2×4×6 has two kinds of states, its thin side along one axis or the other, each with
  its own free turns, and the turns free in both are only the shape-keeping ones; there the
  search does phase 1, as before.
- **Still open: shapes the free turns do not reach.** Beside the 2×4×6, a 3×5×7's cap,
  emptied in part, can turn by a quarter onto cubes it does not belong on (ten of 307 turns
  that were not free in the spike; one walk of forty by any turns; no scramble of the sweep).
  Phase 1 then falls back to the search, which gives up there. The way through is to take
  such a shape as a second home for the free puzzle, solve to it and make the turn back; it
  is not built, since no scramble has needed it and it wants a design of its own (how many
  such homes there are, and how they are found).
- **The shape-keeping puzzle may stand in where parts are cut their own way.** The 3×3×9 II's
  centre strips are regions, so its shape-keeping turns did not compile and its colours had no
  solver. The ordinary puzzle leaves such a part whole and has one sticker where the jamming
  puzzle has three; it is taken as H as long as its moves agree with the real turns on every
  sticker both have. The strips always travel together, so the one sticker stands for them.
- **Near home both ways are tried and the shorter kept**, and the last step down the table
  takes a move that leaves the puzzle solved where there is one: a side turned by a quarter was
  answered by another quarter the same way and then a hundred moves for the colours.
- **The table round home stops at the level that does not fit.** It used to finish that level
  before leaving it out, which on a 5×6×7 was 54 of the 56 seconds its tables took.
- **A bug in two-phase, found on the way:** a 3×3×3 whose first phase already ends solved (one
  quarter turn from solved) indexed an empty second phase and panicked. Fixed, with a test.

## 2026-11-11 — Jamming scrambles mix every layer: keep it open, then pull neighbours apart

The owner: the scrambles of the 3×3×9s (I and II) and, less so, the 3×3×5 do not scramble them
properly. On the real puzzles one scrambles the thin layers first, without the moves that block
them; on the II the top and bottom centres (three strips each) must first be brought into the
thin middle layers to be mixed with them: three steps.

- **Measured by bonds** (`Jamming::bonds`, `engine/core/examples/scramble_bonds.rs`): pairs of
  pieces with stickers that touch face to face at home. Every turn is a rotation about the
  centre, so a pair keeps its home arrangement exactly while its two poses are equal, and a
  scramble that never pulled a pair apart left that part as it was. Over 20 seeds the old
  scrambler left 44 of the 3×3×9's 144 bonds whole, 50 of the II's 188 (its centre strips in
  every scramble) and 15 of the 3×3×5's 80. A random state leaves about one pair in 24 together
  by chance (24 poses), so the count to look at is the bonds *never* broken during a scramble.
- **Why the old scrambles fell short.** Each move was drawn evenly from the turns allowed then,
  and a side's quarter turn blocks the thin layers until the side comes back in line; the
  thin layers turned only in the moments everything happened to be lined up. No block from an
  end is a slice, so the II's centre strips, which only a slice carries into the thin middle
  layers, never came apart.
- **A scramble now goes in four parts** (`jam::scramble`), with nothing per puzzle:
  1. *Hard bonds first*: the bonds no single turn from home breaks are broken by a short
     search, while the puzzle is still lined up. On the II that is one run, the slice through
     both centres, the middle thin layer, the slice back (`S' 5U S`, or the same with `M`),
     which splits both centres' middle strips and leaves open everything that was.
  2. *Mixing*, `length` less a third: moves that close no block open before them (judged by
     what lies across the cuts), where there are any; else any move, as before.
  3. *Breaking bonds*: up to half of `length` more, found by the same search, for the bonds
     the mixing never broke. The search looks at single turns and, only when none of those
     breaks a bond without closing a block, at runs of two and at setup–split–undo runs of
     three, over the scramble's blocks and every single layer (slices included). It takes the
     runs that break the most bonds per move, those that close nothing first, at random among
     equals, and checks the chosen run against the full rules. When nothing in reach breaks a
     bond it makes up to three more mixing moves and looks again: the II's centres can be
     turned crosswise to each other by the thin top and bottom layers, so that no slice lines
     both up.
  4. *Shape*, a third of `length`: moves drawn from every possible turn, so that a
     shape-shifting cuboid ends in a random shape and a 3×3×9 with its sides out of line.
- **Results** (40 seeds): bonds never broken, old → new: 3×3×9 about 44 → 0, II about 50 → 0
  (the centre strips in every scramble → in none), 3×3×5 about 15 → 0. A scramble is a few
  moves longer than `scrambleLength` (the 3×3×9s about 46 for 40), and takes 2–10 ms for the
  cube-shaped ones, 0.27 s for a 10×10×9 (about 0.1 s before; the open-block checks while
  mixing are most of it).
- **What did not work on the way.** Fixed phases alone (keep everything open, then shape)
  mixed the thin layers but never split the II's centres. Ranking runs by bonds broken per move
  over *every* intact bond spent the budget on pairs that had come back together by chance.
  Runs of two cost some sixty times as much as single turns, so they are looked at only where
  single turns do not reach; checking the full rules (holding together, faces from inside) for
  every run looked at, rather than the one chosen, made a 10×10×9 take a second.
- **Scrambles change for every seed of every jamming puzzle**, and are no longer exactly
  `length` long: from `length` to `length` and three quarters. The owner's bandaged cube still
  scrambles from the moves it can make, backing out of dead ends now across the parts.
- **The solver had to follow (the owner chose: solver first).** With the old scrambles the
  II's centre strips never came apart, and the cuboid solver relied on it: two release tests
  failed on the new scrambles. What was missing was not the strips but the core. The free
  turns' puzzle F has no piece for a 3×3×9's core, which a slice turns with it and a thin
  middle layer turns round (as a column): once scrambles turn slices, F brings everything
  that shows home and leaves the core across the thin layers, a shape the table round home
  does not reach (3 moves) and "home" did not include. Two changes, both from "solved is
  defined by appearance":
  - `Jamming::looks_solved` leaves out pieces without stickers. No one sees them; the pieces
    that show fill the solid round them as at home.
  - Phase 1 by the free turns ends at the home shape *of what shows*
    (`Model::visible_shape`, `ShapeSolver::home_visible`), and phase 2 starts from there.
    The core is left out there only. A piece inside can lie across a cut, so the shape that
    keys the legal turns and the table round home still counts it, and every turn is still
    made with the full rules.
  With those, the II's new scrambles (strips apart) are solved, and its free turns are trusted
  again (they are checked by bringing scrambles home when the solver is built).
- **Loops from scrambles** (`ShapeSolver::scramble_loops`). The 3×3×5 solved 12 of 12 old
  scrambles (often in 20 moves: they hardly mixed it) and 9 of 12 new ones: "the colours are
  beyond the loops found at home". Its G\* had come out an eighth of what the new scrambles
  reach; the edges round home and short walks found the missing loop only by luck (one of
  32 turns, with ten times the rider walks). Now, for every puzzle whose table does not hold
  every shape, four scrambles are brought home by phase 1 when the solver is built, and each
  scramble with its way back is a loop, kept where it adds to the group: the scrambles' own
  colourings are what phase 2 is asked to solve. 12 of 12 for the 3×3×5, the 3×3×9 and the II
  each; 5–15 % more build time (a 6×8×10: 11.1 s → 11.9 s). Tried first and dropped: every
  setup, turn and setup undone from home (nothing new), and more rider walks (3.4 s to build
  a 3×3×5, and luck).
- **The 2×4×6's open gap is unchanged, and now has a test of its own.** About one 2×4×6
  scramble in five ends with colours beyond the loops found at home or with a shape the
  descents do not bring back: seeds 8, 12, 15 of 16 with the old scrambler, 2, 8, 12, 15 with
  the new. The solver test used seeds 0 to 3, so it now leaves out seed 2, and
  `some_two_by_four_by_six_colourings_are_beyond_the_loops_found` asserts that seed 2 still
  fails, so that closing the gap shows. Tried and dropped: loops from a few scrambles walked
  home by the old sampling (all already in the group); the scramble loops above do not
  close it either.
- **Not changed: a shape-shifting cuboid's caps.** On a 4×4×6 about 21 of 156 bonds (a cap and
  the layer under it) still come through most scrambles whole, as before. Every piece of a
  cuboid is a whole cube, so nothing ever lies across a cut and "closes no block" cannot see
  what blocks a cap turn there (holding together, faces from inside). Whether a real 4×4×6
  scramble splits them, and how to judge openness there cheaply, is left open.

## 2026-11-12 — A drag turns the block the gripped piece fills; the notation drawn on the puzzle

The owner, after scrambling the 3×3×5 cube: `U` was blocked, though the 3×3×3's turns must always
work. In the engine they do: after the owner's scramble `Uw`, `Dw`, `R`, `L`, `F`, `B`, `M`, `S`
all turn, and `U`, `2U`, `D`, `E` are blocked, as the puzzle itself blocks them (`U` is the thin
top slice, `Uw` the top third). Asked whether `U` should mean the top third instead, the owner
kept the notation and named the two real problems:

- **The mouse could not make the turn.** A drag picked the one layer the touched piece lies in,
  and a thin piece stood upright lies in none, so the drag was refused even on a piece where no
  thin slice can be gripped. Now a drag (and a click on a centre) turns the fewest whole layers
  that hold the piece (`layersOf` in `packages/runtime`): one layer as before, or on a jamming
  puzzle every layer a piece across cuts reaches into. Whether that block can turn stays the
  rules' question, so a block cut by another piece is still refused. On a shape-shifting cuboid
  this also lets a drag on a piece half off the grid turn the two layers it spans where they can
  turn, which is what a hand gripping it would do.
- **What a name means on a given puzzle was unclear.** The engine now lists, with every compiled
  puzzle, the moves a person reads its notation by (`notation.guide`: each face letter; on axes
  of four or more layers `2U` and `Uw`, of six or more `3Uw`; a Pyraminx's `R` beside its tip
  `r`; the slices and rotations), each named and as a turn. The Play page's Show notation draws
  each face letter on the puzzle as an arc round its layers, bent round the puzzle's outline on
  the side the viewer sees, with an arrowhead the way it turns; a chip per guide move shows that
  move alone, its layers as a translucent band, and plays it when clicked. The names and turns
  come from the engine, so the page works no notation out itself and every family gets it.
  Slices and the deeper moves are left out of the overview: drawn together they were unreadable.

## 2026-11-14 — Six more puzzles; the Skewbs first, one family with two models

The owner asked for Meffert's Pocket Cube (Justin Eplett's), QiYi's Mirror Blocks, the Skewb,
Meffert's Ghost Hedgehog, the Square-2 and Meffert's Skewb Ultimate. They were sorted by what the
engine already has (the plan and its open questions are at the end of docs/m4-plan.md), and the
owner chose to start with the Skewbs.

- **One family, `skewb`, with a model** (`skewb`, `ultimate`), as the bandaged and cube-shaped
  families have: the two are the same mechanism in two shells, and neither has sizes.
- **WCA notation and scrambles.** The axes point at the corners WCA turns (`R` `DRB`, `U` `ULB`,
  `L` `DLF`, `B` `DLB`) and scrambles turn only those, so `UFR` stays and solutions read in the
  same four letters. The Skewb Ultimate uses the same letters, since it is the same mechanism.
- **Solved optimally by its own search** (`solve/skewb.rs`), recognised by structure like the
  Pyraminx's, because the commutator solver cannot solve the mechanism (an orbit without pure
  3-cycles, too big to search). Iterative deepening bounded by a table per orbit rather than one
  table of the whole Skewb: the whole one would be 38 million entries and seconds to build in a
  browser; the per-orbit tables build in milliseconds and the search still takes about 2 ms (10 ms
  for the Ultimate). The Skewb Diamond is solved by it too, optimally now instead of by
  commutators.
- **Orientation that does not show is not solved.** The tables ignore a one-sticker piece's
  spin unless the appearance shows it, as "solved by look" requires.

## 2026-11-14 — A notation arc is one circle

The owner: the notation arrows were made of two arcs instead of one bigger one. Each arc followed
the outline of its layers point by point, which round a polygon is a chain of small circles, one
per corner, with a kink where they meet. Now each arc is one circle about the axis, as far out as
the outline reaches anywhere along its span plus the same gap (`shapeGuide` in
`packages/render/src/guides.ts`). It clears the puzzle the same way and sits a little further out
in the middle of a face.

Then, the same day, the owner asked for the arrows to look like **thin metal bands**: flat, but
with some thickness. Each arc is now a band about the axis, wide along it (5% of the puzzle's
radius) and thin outwards (1.2%), in a polished gold metal lit by the room environment like the
pieces are, ending in a flat arrowhead in the band's own surface that narrows from barbs 2.3 band
widths across to a point. It replaces the round tube and cone.

## 2026-11-14 — Mirror Blocks: bare faces may show anywhere

Mirror Blocks are the next of the six puzzles the owner asked for (docs/m4-plan.md). They are
built as a jamming puzzle, the 3×3×3's cuts in a cube off its centre, one colour.

- **Jamming, not a group puzzle.** A turn is not a symmetry of what it turns (a thick layer
  stands where a thin one was), so pieces carry their poses, as on the cuboids; it simply never
  jams. The alternative, a permutation puzzle whose "colours" are piece sizes, would need the
  compiler to accept turns that change the outline, which is what `jamming` already means.
- **Where bare faces may show is the definition's** (`BareFaces`): the cuboids keep the owner's
  rule (only on the side of a piece sticking out), Mirror Blocks show them anywhere, as the real
  puzzle does. A rule in the geometry could not tell the two apart: both are a mechanism in a
  box. The cuboids' default is unchanged, and the wire field is absent for them.
- **The offsets are a guess** (a sixth, a third and a half of the centre layer), to be measured
  on the owner's puzzle; the model, the solver and the tests do not depend on their values, only
  on no two axes being alike.
- **One family, `mirror`, with a model** (`3x3x3`), so the 2×2×2 Mirror Blocks can join it.

## 2026-11-14 — Meffert's Pocket Cube: layers s, s, 2s, four colours, paints

The plan left the Pocket Cube's geometry and colours to confirm (docs/m4-plan.md). No page found
gives measurements; the shops say it looks like a 2×2×2, is "centre-shifted" so the small 2×2
block turns with the rest, and is a bandaged 3×3×3. Asked, the owner chose:

- **The geometry: a 3×3×3 mechanism with layers s, s and 2s along every axis**, seven big cubes
  of side 2s fused from the cells they cover, one corner made of eight small cubes of side s.
  Built so, with the small corner at `UFR` (`pocket.rs`).
- **The 4-colour edition**: big cubes purple; small cubes blue, green and yellow, **one colour
  per direction** (every small-cube face looking along `x` blue, `y` green, `z` yellow). A review
  says only "purple for the main cube, blue green yellow for the smaller cubies"; the layout
  per direction is the owner's pick between the readings offered.

And, building it:

- **Part of a face may have its own colour** (`paints` on a definition), compiled into faces of
  their own on the same plane rather than a colour per sticker: everything downstream already
  reads a sticker's colour off its face, so nothing else changed. Jamming puzzles only, for now.
- **A family of its own, `pocket`, with a model** (`four-colour`), so the 2-colour edition can
  join it; not a model of `bandaged`, whose models are coloured 3×3×3s.
- **Solved by the complete table**, as the bandaged cubes are: it holds 41 760 states.

## 2026-11-14 — Pocket Cube: colours turned round, fused squares drawn whole

The owner, looking at the Pocket Cube in the app:

- **The small cubes' colours turned round**: what was green is yellow, yellow is blue and blue
  is green. Now green looks along `x`, yellow along `y`, blue along `z` (`POCKET_SMALL`).
- **No holes in the big cubes.** Each big cube fused from four cells showed a small black square
  in the middle of its face, which the real puzzle does not have. The renderer bridged each two
  fused neighbours, and the four bridges of a 2×2 square left the point where they meet bare
  between their stickers' insets. Bridges that face each other are now bridged too
  (`fusedBridges` in `packages/render/src/mesh.ts`), which fills the middle; a bridge found twice
  is kept once. Only the drawing changed: what is fused, and the turns, are as before.
- **A hand turns a layer with what is fused to it.** The owner: after a few turns `R` was
  refused where the real puzzle turns the plane that holds every small cube. The engine blocked
  exactly the turns the mechanism blocks (a random walk of 200 000 turns against the bandaged
  3×3×3 by places agreed everywhere, now a test, `tests/pocket.rs`); what it lacked was the hand.
  Gripping a face whose big cube reaches into the next layer turns that layer with it, as a
  bandaged cube does. So `make` (and the runtime's `makeTurn`, which drags and clicks use) now
  widens a turn refused as fused to the smallest block that takes every group it touches whole
  (`PoseState::whole_groups`), and refuses it only when that is the whole axis or the wider block
  is blocked itself. `R` at home is `Rw`; after `L B'`, `F` is `Fw` and `R` stays refused.
  This replaces the 2026-11-09 rule that a hand never widens past a fused group, for every
  family: on the owner's bandaged cube `M` at home is now `Lw`, `D` is `Dw`. Scrambles, solvers
  and tables still turn blocks as they are (`turn`), so nothing they count changed.

## 2026-11-14 — The Square-2: in scope, read as Jaap Scherphuis describes it

The owner asked for the Square-2 ("start with the square-2"), which settles the open question
in docs/m4-plan.md: Square-1-type puzzles, out of scope in design.md, are in now, the Square-2
first.

- **The geometry is Jaap Scherphuis's description** (his Square-2 page): a cube of three layers,
  the top and bottom cut like a pie into twelve wedges of 30° (the cuts through the cube's
  corners too, so each side of a layer shows an edge between two half corners), the middle cut
  once, from front left to back right, into two halves. The slice's plane is one of the six
  wedge planes, so every turn of `U` and `D` by a twelfth keeps the slice open: it never jams,
  unlike a Square-1's. The middle layer's height is a third of the cube's, *to confirm* on the
  owner's puzzle (`SQUARE2_MIDDLE`).
- **A jamming puzzle, nothing new in the model**: an axis of order 12 (`U`, `D`), one of order
  2 (the slice), the wedges as regions cut by planes that are no axis's. Its poses are the 24
  rotations of a dodecagonal prism. Its cells are not boxes, so it has no grid: no checks for
  holding together or bare faces, which no turn of it can break.
- **Jaap's notation, not the Square-1's** `(x,y)/`: `U` and `D` clockwise by a twelfth seen
  from their face (`U6` a half turn), `R` the slice (the right half turned over), `y` the whole
  puzzle. It needed nothing in the parser. `(x,y)/` is not read; whether to read it is open.
- **Scrambles turn `U`, `D` and `R` only** (`ScrambleBlocks::FaceLetters`, a new choice for any
  puzzle: the outer layer each face letter names), never the left half, which is the slice with
  the puzzle turned over and would read `2R`.
- **Solved by swapping wedges two pairs at a time** (`solve/square.rs`), a solver for this
  mechanism, recognised by its axes, behind the look check like every other. The slots the
  wedges lie in are permuted by each turn the same way whatever lies in them, so the puzzle is
  a permutation group on 24 slots and a flip of the middle; its order is 2 · 24!, Jaap's count,
  checked by Schreier–Sims in the tests. No sequence `R (a,b) R (c,d) R (e,f) R` cycles three
  wedges alone, but some swap two pairs, which conjugated by the shortest setup over ordered
  quadruples of slots solve any even arrangement. Correct first: about 150 turns. Shorter
  solutions (a two-phase search through the shapes, as for the Square-1) are for later.

## 2026-11-14 — The Ghost Hedgehog: a cylinder solved off the grid, and a fine axis

The owner asked for Meffert's Ghost Hedgehog ("implement the barrel ghost cube now"), the shop's
"Ghost Hedgehog Cylinder" (Adam G. Cowan and Benjy Oliver). This settles both open questions in
docs/m4-plan.md about it.

- **The shell comes forward from M7, as facets.** The outline is a cylinder as high as it is
  across (68.5 mm each way, as the shop gives it; the plan's 59 × 60 mm barrel was wrong, and a
  first build with a bulging barrel was replaced at the owner's word). A definition's outline
  stays a convex polyhedron: the side is 24 planes. No curved surfaces in the model. The
  renderer joins a piece's facets of one colour into one sticker (`joinedEdges` in
  `packages/render/src/mesh.ts`), so the side reads as round and only real cuts show as lines.
- **The geometry is the owner's description.** A plain 3×3×3 core. `x` is square to the
  cylinder's axis and to the straight cuts on its end; `y` and `z` are square to it and tilted
  against the cylinder's axis (25°, *to confirm*). In the solved state the planes do not line up:
  `y`'s outer layers are turned off the grid by about 10° and 20°, so only `y`'s three layers
  turn. Turning those two back gives the 3×3×3 state where all nine layers turn. Which way each
  outer layer is turned, and the tilt, are *to confirm* on the owner's puzzle (`GHOST_TILT`,
  `GHOST_OFFSETS` in `ghost.rs`).
- **Layers off the grid when solved** (`PuzzleDefinition::offsets`). The compiler cuts those
  layers' cells from the solid turned back onto the grid, so every compiled cell lies on the
  grid; pose zero is the *grid state*, and the solved state is those layers turned out again
  (`Jamming::solved`, `PoseState::solved`; `PoseState::grid` is pose zero). "Solved" is compared
  against the solved poses. The wire carries them as `jamming.solved` (absent when all zero), and
  the runtime and renderer start from them.
- **A fine axis.** `y` turns by tenths of a quarter (order 36). Jamming axes may now have any
  order (only permutation puzzles need it to divide `SPIN_UNITS`). With quarter turns of the
  others that generates no finite group, so where the axes' steps do not, one axis may be
  *fine*: the poses are its turns after the group the others generate with its coarse step (a
  quarter), `F^j · g`, 9 · 24 = 216 for the Ghost Hedgehog (`jam::pose_list`, `jam::Fine`). The
  product of two of them may be no pose (`NO_POSE`, 255 on the wire): a quarter turn of `x` or `z`
  on a piece `y` has turned off the grid. Such a turn is blocked, which is the physical rule
  (that piece lies across the turn's cuts). The limit: a whole-puzzle turn about `x` or `z` is
  blocked off the grid too, though a hand could make it; the camera turns the view instead.
- **Scrambles and the free turns stay on the grid.** A scramble starts with the turns that bring
  the layers onto the grid (`U' D2` in tenths) and then turns the fine axis by quarters only, so
  it is a 3×3×3 scramble (`jam::scramble_amounts`). The free-turn sampler measures turns on the
  grid alone, and a fine axis's free step is a whole coarse step.
- **Solved through the grid state** (`Solvers::solve_off_grid`): its layers turned onto the grid,
  the shape solver (whose home is now the grid state, the same as solved on every other puzzle)
  to the grid state, any whole turn taken back, and the layers turned out. The free puzzle F is
  a 3×3×3 whose every piece and centre's spin shows. F's solid, where the puzzle's faces are not
  carried onto faces by the turns, is a cube square to the axes (`free::mechanism_box`, listed
  `U D F B R L` so two-phase's orientation convention holds). Two-phase does not track centre
  spins, so what it leaves is finished by a library of identity words (`solve/spins.rs`: on a
  3×3×3 a word's centre spins are its per-face turn sums, so pairs of short words that do the same
  to corners and edges give spin fixes, combined by a shortest-path search over the 4⁶ spin
  patterns). Words up to ten turns only reach half-turn spins, so where the quarter part is wrong,
  two-phase runs again after short prefixes until what is left is a half-turn pattern. About 36
  turns, every answer checked by look.

## 2026-11-15 — The Ghost Hedgehog's geometry, measured on the owner's photos

The owner tested the first build against the real puzzle: the geometry was wrong. Eleven photos
(`photos/ghost_hedgehog`: ten of the solved state, one of the grid state) and the owner's
description of the axes replace the guesses of 2026-11-14 (`x` level, 25° tilt, 10° and 20°
clockwise).

- **The axes.** `z` runs from back to front and dips to the front by `GHOST_TILT` (25°). `y` (the
  free axis) and `x` are square to it and rolled about it by `GHOST_ROLL` (48°): seen from the
  front, `y` runs from the top left to the bottom right, `x` from the top right to the bottom
  left. No axis is level; the first build had `x` level and only one slanted pair.
- **The layers' turns.** Solved, `y`'s top-left layer is 10° and its bottom-right layer 30°
  anticlockwise of the middle one, seen from the top left: `GHOST_OFFSETS` is one and three steps
  short of a whole turn, and `U D3'` (tenths) brings them onto the grid. Both the same way, as the
  owner says (the top-left layer clockwise by 5–10°, the bottom-right one by 20–30° the same way).
- **How it was measured.** The cut lines on the two end photos (`top.jpg`, `bottom.jpg`), read
  off by eye as angles and distances from the middle of the disc, ten lines in all, fitted by
  least squares to a centred mechanism with cuts at a third: tilt, roll and the two turns. Free,
  the fit gives tilt 28°, roll 46°, turns 16° and 36°, every line within 0.06 of the radius; so
  the mechanism is centred and plain, as the owner says. The turns must be whole tenths of a
  quarter (the pose table holds at most 254 poses, so no finer step), and with 10° and 30°,
  the nearest pair inside the owner's ranges, the fit gives tilt 25° and roll 48°, lines within
  0.11 of the radius. 20° and 40° fits the photos slightly better but is outside the owner's
  ranges; the constants are two lines in `ghost.rs` if the puzzle says otherwise.
- **Nothing else changed**: the fine axis, the layers off the grid, the scrambles and the solver
  take the definition as it is. The tests name the new turns onto the grid.

## 2026-11-15 — Curved stickers: the facets of a surface are one inset, bevelled tile

The owner: the Ghost Hedgehog's rendering had ugly artifacts along its straight edges, and should
look as slick as a 3×3×3, with inset stickers and tapered edges, and more facets round the curve.

- **What was wrong.** Each facet of the cylinder was a sticker tile of its own that reached its
  neighbours (`joinedEdges`, 2026-11-14): every tile rounded its own corners, which left a notch
  at every facet along a cut, and nothing was inset. The style was scaled to the smallest cell, a
  sliver 0.15 wide, so gaps and edge radii were hairlines. The join also took any two stickers of
  one colour that share an edge, so it had joined Mirror Blocks' stickers round their edges.
- **A curved sticker is a body, not a polygon** (`curvedTile` in `packages/render/src/mesh.ts`).
  The facets of one surface (`surfaces`: one colour, a shared edge, normals within about 25°, so
  the cylinder's flat end and Mirror Blocks' square faces stay apart) are raised to the sticker's
  top; every other face of the cell is pulled in by the inset; the corners of that outline are
  rounded by planes laid between the two cuts that meet there; the whole is rounded by the bevel,
  with the code that rounds piece bodies (`rounded`, split out of `roundedCell`). Only the skin
  over the facets is drawn. It is convex throughout, so the facets meet exactly and no outline
  has to be unrolled or offset. The inset is measured in space, as the body's rounding is, so
  where a cut meets the surface at a slant the black rim is wider, on the body and the sticker
  alike.
- **Lit as one surface** (`smoothShade`): two facets share the mean of their normals where they
  meet and the normal runs steadily across each, so the side shades as a cylinder. The body
  under it keeps flat facets; only its black rim shows.
- **72 facets** (`CYLINDER_SIDES`, from 24): one every 5°, for the silhouette. The engine's tests
  take as long as before.
- **The style's size** (`styleSize`): still the smallest cell's width, but where the axes are
  three and square to each other and the smallest cell is under a third of the thinnest layer (a
  sliver the outline left), the thinnest layer: the Ghost Hedgehog is styled as the 3×3×3 it is
  (2/3). Measured on every family: no other puzzle's size changes (a test holds five of them to
  that). No rule on widths alone separates the Ghost Hedgehog from, say, a vertex-turning
  icosahedron, whose cells differ nineteenfold; hence the condition on the axes. A sliver too
  thin for the style gets a sharp-edged body and no sticker, and a flat sticker too small for
  its corners gets them halved (`stickerTile`).

## 2026-11-15 — Two-phase brings a 3×3×3's centres' spins home in its own search

The owner asked why the Ghost Hedgehog, mechanically a 3×3×3, solved so much slower and longer
than one (measured, native: first solve 8.6 s against 0.2 s, later ones 0.5–0.7 s against
0.02–0.1 s, 36–44 turns against 20–21). The centres' spins were fixed after two-phase, from a
library of identity words (`solve/spins.rs`, 2026-11-14): a dozen turns or more on top of the
solve, a library that took seconds to build, and two-phase run again after short prefixes where
the library had no fix.

- **The spins are coordinates of the search now** (`solve/twophase.rs`, `CubeParts::centres`,
  `SpinTables`). A face turn of a 3×3×3 never moves a centre and spins its own, so the spins add
  along a word. Phase 1 must also leave each side centre turned by a half or not at all (`G1`
  turns the side faces by halves only): four parities, pruned against the twist and the flip.
  Phase 2 must also bring every spin home: U's and D's quarters and the side centres' halves
  (256), pruned against the corner permutation (40 320 · 256, 10 MB) and the slice permutation.
  Every table is made from the compiled turns, as the others are.
- **Not every `G1` position with even side centres can be finished in `G1`.** The first build
  never returned: phase 2 deepened without end. `G1`'s moves generate
  `{(c, e, s) ∈ S8 × S8 × S4 : sign c = sign e · sign s}` on corners, U/D edges and slice edges,
  whose abelianisation is `Z2 × Z2`; the spins a word leaves when it brings every piece home
  are the kernel of the map onto it, so two conditions and no more: U's and D's quarters match
  the corners' parity (always true on entering `G1`), and the side centres' halves match the
  slice edges' parity (a side half turn swaps two slice edges), which is not implied. Half the
  phase-1 solutions end where phase 2 cannot finish; the slice table has no distance for those
  and turns them away at once.
- **Measured** on six scrambles of the Ghost Hedgehog (native, release): 26–29 turns with the
  two that turn its layers out, the first solve 2 s, later ones 0.03–0.2 s. On the cube itself
  with every centre's spin showing, ten random states average under 27 turns
  (`brings_the_centres_spins_home_too_in_a_few_moves_more`). A plain 3×3×3 uses the tables it
  always did and is unchanged.
- **`solve/spins.rs` is removed**, with the prefixes and `finish_spins`: nothing reaches them.
  The answer goes through the check by look as before, and a failure there still falls back to
  the commutator solver.

## 2026-11-15 — Mirror Blocks: the owner's puzzle's layers, in gold

The owner gave the puzzle's measurements, which the first build (2026-11-14) had left *to
confirm* with guessed offsets of a sixth, a third and a half of the centre layer, in silver.

- **Gold** (`MIRROR_GOLD`, `#d4af37`), drawn flat as the silver was.
- **The layers in millimetres** (`MIRROR_LAYERS` in `mirror.rs`): 57 each way round a 19 mm
  centre. Seen from the front: bottom, middle, top 9 / 19 / 29; left, middle, right 12 / 19 / 26;
  front, middle, back 21 / 19 / 17. So `U`, `R` and `F` are the thick layers as before, by
  different amounts: the outline sits off the centre by 7/19, 10/19 and 2/19 of the centre
  layer along `x`, `y` and `z` (`mirror_offsets`, half the difference of the two outer layers).
  The six outer layers are all different, so every piece still has its own size.
- The definition states the layers, not the offsets, so the numbers in the code are the ones
  read off the puzzle. The icon's cuts follow them.

## 2026-11-15 — True reduction for the 4×4×4, finished by sequences

The plan (m3-plan.md, "Plan: true N×N reduction") began with the 4×4×4. Pairing by search alone
did not finish (below), and the owner chose between finishing the last edges as people do and
searching from both ends on the server. **The owner chose the sequences.**

- **`solve/reduce.rs`, `Method::Reduction`**, picked by `Auto` for the 4×4×4. A failure falls
  back to the staged solver, then to commutators. The staged solver stays, asked for by name.
- **Each wing is first put into its set of twelve** (the face turns, with `z`'s by halves, split
  the wing places in two, as edge orientation does on a 3×3×3), so pairing never leaves an edge
  flipped alone.
- **Eight edges paired by search, four at a time,** over a table of four edges' wings with the
  labels forgotten (5.9 M states). A table over three edges was too weak: steps keeping six
  pairs while pairing three ran past tens of millions of nodes.
- **The last edges by `Uw' R U R' F R' F' R Uw`,** turned all 24 ways and inverted, after setups
  of up to three face turns, the most edges paired at each step. Rejected: a search for them
  (10–12 moves deep with eight pairs kept, never in time, even with weighted bounds); an exact
  table over the last four edges in one ring (its turns reach 3 456 of 2.8 M states).
- **The centres after the pairing,** by face turns and the 47 sequences of up to four turns that
  keep every pair, down an exact cost table built on first use. Those sequences reach 58 800 of
  343 000 centre states (five-turn ones add none: an invariant), so the step that leaves the
  last edges ends inside that set.
- **OLL parity as well as PLL**, since the finishing sequences move wings between sets. Both
  sequences, and the reading as a 3×3×3, are checked on the solved cube when the tables are
  built, or the solver does not offer itself.
- **Measured**: 88.0 HTM mean and 107 at most over 30 scrambles (release), against 232 staged;
  60 more all solved by reduction. Tables about 2.3 s native, then a median of 160 ms a solve.
  In the browser: 4.2 s for the first solve, 0.8 s after.
- **Open**: a meet-in-the-middle search for the last edges on the server could reach 65–75; the
  5×5×5 and up are still staged.

## 2026-11-15 — True reduction for the 5×5×5, finished by pure 3-cycles

The second step of the reduction plan (m3-plan.md, "The 5×5×5, built"), on the owner's go-ahead
after the 4×4×4.

- **`solve/reduce5.rs`, the same `Method::Reduction`**, picked by `Auto` for the 5×5×5, with the
  same fallback (staged, then commutators). What the two reductions share moved into
  `reduce.rs` (`Skeleton`, the reading as a 3×3×3; the tables; the search, now over any move
  type).
- **The last wings by pure 3-cycles, not the 4×4×4's sequence.** On a 5×5×5 the last-two-edges
  sequence cycles three wings and cannot finish two swapped ones. The 3-cycles are commutators
  found when the solver is built and conjugated by turns until every 3-cycle of wing places is
  covered, or the solver does not offer itself.
- **OLL parity in phase 2**, the last phase with wide quarter turns, where it is cheap; the
  parity sequence otherwise.
- **The centres after the pairing, the t-centres first**: the sequences that keep the x-centres
  move no t-centre, while those that keep the t-centres reach every x-centre arrangement. The
  t-centres' solution is chosen, within two turns of the shortest, for the x-centres' cost.
- **Measured**: 146.8 HTM mean, 189 at most over 30 scrambles (release), against 373 staged.
  Tables 2.5 s native, then about 1.2 s a solve. In the browser: 7.4 s for the first solve,
  1.3 s after.
- **Open**: short of the plan's 120; the x-centres and the last wings are where it is lost.

## 2026-11-16 — The centres from 6×6×6: one orbit a ring by search, the rest by 3-cycles pure on the centres

The third step of the reduction plan was a spike (m3-plan.md, "Spike: the centres from 6×6×6,
measured"; `engine/core/examples/big_centres.rs`), and the owner chose among the routes it left.

- **Rejected by measurement: orbit by orbit with the solved orbits kept by the search**, the
  plan's method. One orbit alone takes 5–7 turns a phase in about 100 nodes; with one orbit kept
  the next takes 9 turns and 6 million nodes; with two kept nothing is found in 300 million, nor
  with a ring's orbits searched together, nor bounded by the sum of their distances.
- **Chosen by the owner: the first orbit of each ring by search, the others by 3-cycles that are
  pure on the centres only.** Over centres by bars (probably shorter, the most new code, not
  measured) and staged centres with reduction for the edges only (the smallest gain).
- **`solve/centres.rs`.** Rings deepest first; a ring's turns are no deeper than it, so deeper
  rings stay solved. The searched orbit is the one of its ring whose 3-cycles are longest. The
  3-cycles are commutators `[x y x⁻¹, z]` of outer blocks and single inner slices (an odd
  cube's middle slice included, which the commutator turns back) whose halves meet in one
  centre place, closed under conjugation by block turns, cheapest first.
- **Wing parity in phase 2 of each ring's search**: only a quarter turn as deep as the ring
  moves that ring's wings oddly, so each ring settles one wing orbit and no parity stage is
  needed, whose inner slice turns would undo the centres.
- **The frame is the centres'**: an odd cube turned so its middle centres are home; an even
  cube as it is, its reference corner then brought home by face turns for the corner table.
- **`Method::Reduction` from 6×6×6 means the centres only, for now**, and `Auto` picks it: the
  corners (and middle edges) follow by table or two-phase and the wings by pure 3-cycles, as
  staged. Pairing the edges is the next step. `Staged` stays, by name, and as the fallback.
- **Measured** (release, HTM, 10 scrambles for 6 and 7, 3 above): 449 against 683 staged on the
  6×6×6, 639 against 905 on the 7×7×7, 970 against 1 348, 1 234 against 1 707, and 1 644
  against 2 210 on the 10×10×10. The first solve with its tables takes 0.6 s (6×6×6) to 2 s
  (10×10×10) native. Not measured: the browser (WASM).

## 2026-11-16 — The edges from 6×6×6: paired with the centres kept, from a library of effects

The owner's go-ahead after the centres ("Pair edges next"). m3-plan.md, "The edges from 6×6×6,
built".

- **The centres stay solved while the edges are paired**, the other way round from the 4×4×4
  and the 5×5×5, whose centres are finished after the pairing by sequences that keep the pairs:
  with four to sixteen centre orbits there are no such sequences to enumerate (the spike).
- **`solve/edges.rs`: face turns, and one orbit's own slices under a rule that keeps the
  centres.** While a slice is turned away, the four faces round its axis must each be back
  where they were before a slice turns again. One wing orbit at a time, which leaves the other
  orbits' pairs alone. A wing is paired against an anchor: an odd cube's middle edge piece; on
  an even cube the first orbit's wing on the same side, and within the first orbit the edge's
  other wing.
- **A library of effects, not a search per step.** A sequence under the rule is an effect on
  this orbit's wings followed by face turns, which change no pair; a face turn before it
  conjugates the effect at one turn more. Sequences up to 9 turns are enumerated once, kept by
  effect (up to 6 wings moved), and closed under one face turn before them, 3-cycles until all
  4 048 are there. A step takes the effect that pairs the most wings for its length.
  Rejected by measurement: a search at every step (the same sequences found again each time:
  6 s a solve, and 2 scrambles in 10 past 200 million nodes on the last wings).
- **Library size chosen by measurement** (6×6×6, mean HTM): two face turns before, 699 190
  effects an orbit, 303; one, 118 834, 309 (chosen: a sixth of the memory and the time); none,
  15 934, 321; effects of at most 4 wings, 27 070, 327. Sequences of 8 turns leave 528
  3-cycles missing.
- **The 3×3×3 by the reductions' `Skeleton`**, whose reading now takes each sticker from a
  piece of the same kind: on a 6×6×6 a centre's sticker is as near an edge's as a wing's is.
  On an even cube the edges may be odd against the corners; `r2 U2 r2 Uw2 r2 u2` with every
  inner layer of a half swaps two edges, checked on the solved cube when the solver is built.
  No edge is ever flipped alone, since the centres leave every wing orbit even.
- **Fallback**: where the edges solver has no answer, the corners and then the wings by pure
  3-cycles, as before; then staged, then commutators.
- **Measured** (release, HTM, 10 scrambles for 6 and 7, 3 above): 309 on the 6×6×6 (449 with
  the centres only, 683 staged), 517 on the 7×7×7 (639, 905), 775 (970, 1 348), 1 037 (1 234,
  1 707), 1 390 on the 10×10×10 (1 644, 2 210). The first solve with its tables takes 1 s
  (6×6×6) to 3 s (10×10×10) native, later ones 0.2 to 0.5 s. In the browser pane (WASM): 2.1 s
  then 0.4 s on the 6×6×6, 1.5 s then 0.2 s on the 7×7×7, 3.4 s then 0.3 s on the 10×10×10,
  each played to "Solved". Not measured: the worker's memory, a real phone.

## 2026-11-16 — Centres several at a time: commutators whose halves meet in more than one place

On the owner's "continue" after the reduction from 6×6×6 was committed, where the centres had
become the longest part. m3-plan.md, "Centres several at a time".

- **A commutator `[x y x⁻¹, z]` whose halves meet in up to four centre places is kept whole**
  (`solve/centres.rs`, `Combined`): a 3-cycle at each place, in one orbit or several, for the
  length of one. With wide turns that is a bar of centres moved at once, which is what
  "centres by bars" was after, without a method of its own.
- **One loop over every orbit instead of orbit after orbit**: each step takes, of every
  3-cycle and every combined commutator, the one that puts the most centres on their faces
  for its length, a centre taken off its face counting against it. The 3-cycles are all
  there, so a step always exists.
- **A commutator of two middle slices of an odd cube is left out.** They do not commute on
  the middle centres, which such a commutator leaves turned: the frame every later stage
  reads. Found when the 7×7×7 fell back to commutators; the centres' test now checks the
  middle centres too.
- **Up to four places by measurement** (mean HTM, 6 to 10): four, 285, 445, 637, 877, 1 134;
  eight, 281, 435, 619, 821, 1 126 at up to twice the time; sixteen, 277, 435, 622, 847,
  1 109 at 17 s for the 10×10×10's first solve.
- **Measured** (release, HTM, 10 scrambles for 6 and 7, 3 above), against 3-cycles only: 285
  against 309 on the 6×6×6, 445 against 517, 637 against 775, 877 against 1 037, 1 134
  against 1 390 on the 10×10×10. First solves 2 to 4 s native with the tables. Not measured
  again: the browser (WASM).

## 2026-11-16 — The cuboid gaps: puzzles turned whole, the 2×4×6's missing loop, twist-locked orbits

On the owner's "continue" (their pick of what next: close the cuboid gaps). m4-plan.md, "The
cuboid gaps".

- **A puzzle its layers have turned whole is turned whole first, then read.** A 3×5×7 walk
  that was thought a cap turned onto the wrong cubes had every piece carried a quarter round
  its long axis; the free turns cannot turn it back, and nothing they reach looks like it. It
  looks solved in that orientation too, and a turn of the whole puzzle is never blocked, so
  where the free turns cannot read a shape, it is turned whole by each rotation and read
  again; likewise the descent of phase 1 starts again from the shape turned whole, one
  orientation per value of its estimate, a quarter of the descents each, where it fails from
  the shape as it is. Alternatives tried and dropped: a turn that is not free before the free
  turns, a search lowering the pieces that lie where no cluster does, and a larger budget for
  the descent (ten times the descents and shapes, a best-first escape of 60 000 shapes: one of
  two 2×4×6 dead ends after 143 s).
- **Scramble loops until they settle, cheaply.** The 2×4×6's group from four scrambles' loops
  was half of what one scramble in five needs; the half is a property of the state, not of the
  way home (from the puzzle turned whole the colouring lands in the same half). Now scrambles
  are brought home until 24 in a row add nothing (at most 40), each with two descents and no
  escape searches, so that a scramble phase 1 cannot bring home costs little. Where phase 1 is
  the free turns, four in a row as before: the scrambles' loops there only cover what rides,
  and twenty-four took a 3×3×9 II's build from 4.6 s to 10.7 s for nothing. The 2×4×6 builds
  in 10.8 s instead of 2.5 s. Not chosen: a second way home at solve time when the colours are
  beyond the loops (it lands in the same half).
- **The commutator solver puts twist-locked orbits home in its parity stage.** An orbit whose
  twist shows, whose 3-cycles never twist a piece, and whose moves twist pieces in a way their
  places do not decide (a 9×10×10's four middle edges along its odd side, which its
  shape-keeping turns flip only together) is placed whole by the parity stage, as a rigid
  orbit, where it is small enough to search. Orbits whose twists follow from their places (a
  big cube's wings) are not: the parity stage would only grow. This changes the generic solver
  for every puzzle with such an orbit, and none of the other families has one (cubes 2 to 7,
  Megaminx 3, 5, 7, Pyraminx 3 to 6, the octahedra, icosahedra 2 to 5, looked at); the full
  engine tests pass, the slow ones included.
- **Still open**: the 2×4×6's real dead ends (two of 48 scrambles), and whether any other
  puzzle has an orbit too big for the parity stage that is twist-locked the same way.

## 2026-11-16 — M5 started: the optimal 3×3×3, phase 1 seen three ways, on the server

On the owner's "start M5". docs/m5-plan.md.

- **The estimate is Kociemba's phase-1 distance seen along each axis, and the corners.** IDA\*
  over the eighteen face turns; at each node the largest of four exact lower bounds: the
  distance to `⟨U, D, R2, L2, F2, B2⟩` and to the same subgroup along R–L and F–B (one table,
  the state conjugated by a whole-cube rotation, the moves relabelled), and the corners'
  permutation × twist. Why: it mixes corners and edges in one coordinate and uses it three
  times, where Korf's edge tables are weaker per byte; H48 is stronger and more intricate, and
  is what to reach for where this falls short. Not chosen: Korf-style tables (the old solver's).
- **Folded by the eight rotations that keep U–D**, into 127 166 classes of flip × slice: 278
  million entries, 139 MB at 4 bits, where unfolded it would be 1.1 GB. The reflections that
  would halve it again are not compiled turns, so they wait. Conjugating by a rotation is done
  on the engine's own orbits (the inverse turn, the state as a transform, the turn), and every
  relabelling and conjugation table is checked, so nothing assumes a cube model.
- **Oracle**: the corner table's distribution is Korf's, exactly; the phase-1 table read back
  over all 2 217 093 120 coordinates gives Kociemba's published distribution, exactly.
- **The core stays without threads.** A `threads` feature (on for the service and the CLI, off
  for WASM) splits each depth into its two-move beginnings and runs them on every core; the
  answer is the first in that order, so it is the single-threaded answer whatever the timing.
  One optimal search at a time per process, since each takes every core; others wait, still
  cancellable.
- **Tables are files; the core reads and writes bytes.** A header (what, format, class count,
  checksum); a file that does not match is refused and built again. The service reads them from
  `TWISTFORGE_TABLES` at start or builds and saves them there once (25 s on the development
  machine), and answers "unavailable" meanwhile; `GET /health` says which. Docker keeps them in
  a volume. `twistforge tables <dir>` builds them ahead.
- **Optimal 3×3×3 solves are server jobs.** The Play page has an "Optimal" button for the 3×3×3
  that runs on the service, showing the length being tried; "Solve" stays two-phase in the
  browser. 180 MB of tables and minutes of search are not for a browser tab.

## 2026-11-16 — The strong optimal table: the slice edges' order too, 3.4 GB, the server's default

On the owner's "build it" (the standard table left random states at minutes). m5-plan.md, "The
strong table".

- **The phase-1 table also knows the order of the four slice edges** (11 880 slice values instead
  of 495): 3 044 504 classes, 6.66 billion entries, 3.3 GB at 4 bits. 18-movers on 16 threads
  went from minutes to 16–60 s (median about 35 s), 16-movers on one thread from 11–16 s to
  under a second. Kept at 4 bits, not 2: simpler, and the memory is there on the server.
- **Both strengths stay** (`Strength::Standard`, `Strength::Strong`); the service and the CLI
  use `strong` unless `TWISTFORGE_OPTIMAL=standard`. Docker's limit for the solver goes from 2 GB
  to 5 GB by default (`SOLVER_MEMORY_LIMIT`), and `SOLVER_OPTIMAL=standard` keeps a small machine
  working. Why both: the hosting decision is open, and a 4 GB Pi holds only the standard ones.
- **Tables fill on every core**, as atomic bytes set only where unset, and are streamed to and
  from files (format 2, the strength in the header and in the file name). Conjugation by a
  rotation is precomputed as arrays, checked against conjugating by the turns.
- **Not yet**: the "seconds" target for random states. Next, by gain per effort: the inverse
  state's bounds, the reflections, H48's coordinates.

## 2026-11-17 — The optimal search also bounds by the inverse state (dual lookup)

On the owner's pick of the first M5 speed step. m5-plan.md, "The dual lookup".

- **The inverse is carried whole**, as arrays in each of the three frames, and looked up only for
  a child the state's own bounds keep; at the leaves the state alone decides. No new table, no
  change to the file format. `Optimal::set_dual(false)` (`DUAL=off` in the example) leaves it out,
  for measuring only; the service and the CLI always have it on.
- **Kept although the gain is a fifth, not the half the nodes suggest** (random 18-movers 14–48 s
  on 16 threads, from 16–58 s): it costs no memory and nothing measurable when it does not cut, and
  it is checked by its own tests. The search's cost is its lookups, so the next steps are the ones
  that make each lookup stronger (the reflections, H48's coordinates), not ones that cut nodes.

## 2026-11-17 — The Rust toolchain is pinned (1.100.0), the same locally, in CI and in Docker

CI had failed on `main` since 2026-11-15: it installed the current stable, 1.100.0, whose clippy
flags `needless_range_loop` where the index is also used otherwise (three loops in
`solve/reduce.rs` and `solve/reduce5.rs`), while the development machine was still on 1.99.1,
where the same `cargo clippy -D warnings` passed. Clippy is the second step of the engine job, so
for five merges none of the engine's tests ran in CI.

- **`rust-toolchain.toml` pins 1.100.0** with clippy, rustfmt and the WASM target; rustup installs
  it on first use. CI asks for the same version (`dtolnay/rust-toolchain@1.100.0`) and both
  Dockerfiles build on `rust:1.100-slim-trixie`.
- **Why pin rather than follow stable:** a new stable must not fail `main` on code that passed on
  the owner's machine, and a lint that changes is a change to review, not a surprise. The cost:
  upgrading is by hand, in this file, the workflow and both Dockerfiles, with an entry here.
- The three loops iterate their arrays with `enumerate` instead of a range; nothing they compute
  changed.

## 2026-11-17 — The optimal table is folded by reflections too: sixteen symmetries, half the memory

On the owner's choice (memory, knowing it would not bring speed). m5-plan.md, "The reflections".

- **Sixteen symmetries keep the U–D axis**: the eight rotations, each with or without the
  reflection in a plane through it. The strong tables go from 3.4 GB to 1.7 GB, the standard from
  180 MB to 115 MB; the distances are the same (a single-threaded search visits exactly the same
  nodes), so the search is as fast as before.
- **The reflection is found from the compiled puzzle, not written by hand**: positions from the
  pieces' layers, the twist and flip offsets as the one way that takes every face turn to a face
  turn. It keeps "nothing here is a hand-written cube", and its oracle is Kociemba's 64 430 classes
  and that reflecting a state is making the reflected moves.
- **Table format 3** (`optimal333-*-v3.bin`): format-2 files are refused and built again at the
  service's next start, a minute for the strong ones. The Docker volume's old file stays beside
  the new one until removed.
- **Docker's default memory limit for the solver: 3 GB** (was 5 GB), since the strong tables need
  about 2 GB while they are built.
- Why it matters: the hosting decision. The strong tables now fit a 4 GB Pi, not yet measured there.

## 2026-11-17 — M6 is planned: a scanned state is read by the engine from labels and returned as a setup

On the owner's "plan M6", after they declared the Square-1 not needed and the optimal solver fast
enough. [m6-plan.md](m6-plan.md) has the plan; nothing is built yet.

- **The browser sends one colour label per sticker, not colours.** Its labels are its own colour
  clusters; the engine finds which label is which of the puzzle's colours from the pieces (a
  corner's labels must be some corner's colours in its cyclic order). So a real puzzle with another
  colour scheme reads, a mirrored scheme is reported as such, and the browser never has to name a
  colour. Pixels and colour work stay in the browser (principle: camera images never leave the
  device); judging a state stays in the engine, with tests.
- **A state is read with the stabiliser chain** (`StabiliserChain::element_where`), as the cuboid
  solver already reads a shape: one search that respects parity and alike pieces, on the same chain
  the group-order tests build. No per-puzzle reader.
- **The read state is returned as a setup** (the inverse of a fast solve, checked by look), not as
  orbits on the wire. The Play page then holds a scanned puzzle as it holds a scrambled one, and
  `SolveRequest`, history, undo and the optimal jobs stay as they are. Revisited if the fast solve
  is too slow on the big cubes.
- **Hand entry (a net editor) comes before the camera**: useful alone, testable without a device,
  and it is the correction screen the camera needs.
- **Jamming puzzles are not scanned in M6**: their look depends on a shape that a face-by-face
  overlay cannot see.
- **Left open for the owner**: keeping some photos in the repository for tuning, the user's own
  colours in Play, and whether Scan is a page or a button on Play.

## 2026-11-17 — M6: the owner's three decisions

- **Photos of real puzzles are kept in the repository, downscaled** (640 px on the long side,
  JPEG), beside the sampled colours and the truth, for tuning the sampling. The app itself still
  sends no image anywhere.
- **The Play page shows a scanned puzzle in its real colours**, the ones the camera saw, not the
  app's palette. So `ReadLook` answers with the colour each label stands for, and the Play page
  takes face colours from the scan.
- **Scan is a page of its own**; a scanned puzzle is *sent to Play*, where it is solved like any
  scrambled one.

## 2026-11-17 — M6, steps 1 to 6 built: what changed from the plan

m6-plan.md, "Built so far".

- **No `Mirrored` problem.** Labels are matched to colours freely, and the mirror image of a state
  with two opposite colours swapped is itself a state, so a scan taken in a mirrored order cannot
  be told from a real puzzle. It reads, as the mirror image; the plan's promise to report it was
  wrong.
- **The read turns the puzzle whole** by each rotation until the reference piece is home: on a
  4×4×4 renaming colours is not enough, since its wings are mirror pairs.
- **One result shape on the wire** (`valid`, `moves`, `turns`, `faceLabels`, `problems`) rather
  than two: `faceLabels` is what a page needs to draw the scanned colours, and one shape is simpler
  to mirror in TypeScript.
- **The balanced assignment is exact** (successive shortest paths over the colour clusters): the
  first version, greedy then pair swaps, stopped short of the best on small cases checked by brute
  force.
- **No frame worker and no scan lab yet**: a face is read from one captured frame on the page,
  which is cheap; the worker is for work on every frame (steady-frame capture, detection), not yet
  built. The Scan page with **Keep for the test set** stands in for the lab.
- **`pnpm dev:https`** (`vite --mode https`, `@vitejs/plugin-basic-ssl` 2.3.0, a new dev
  dependency) serves the dev server over https on the LAN, since a phone on plain http gets no
  camera. The `/__scans` endpoint that keeps test scans exists on the dev server only.
- **Not yet tried on a device**: the camera has been checked in pieces only.


## 2026-12-25 — The host moves to .NET 11

- **Everything .NET moves together**: the target framework, CI's SDK, both Docker images,
  `Microsoft.AspNetCore.Mvc.Testing` and Npgsql, and the build output path in `tools/run/common.ps1`.
  A newer runtime image alone fails: an app built for .NET 10 does not start on .NET 11.

## 2026-12-26 — The licence: PolyForm Noncommercial 1.0.0

- **[LICENSE.md](../LICENSE.md), the same as GrooveVault**, so that the repository can go public. Why
  (owner's choice): anyone may use, change and share it for non-commercial purposes. It makes the
  source available but is not an open-source licence in the OSI sense, since it rules out commercial use.
- **The dependencies allow it**: permissive, but for one MPL-2.0 build tool (lightningcss) and CC-BY
  browser data (caniuse-lite), both used unmodified and only to build.
- **CI's token is read-only**, since a public repository also runs CI on outside pull requests.

## 2027-01-02 — Rust 1.101.0

- **The pinned toolchain moves from 1.100.0 to 1.101.0** everywhere at once: `rust-toolchain.toml`,
  both jobs in CI and both Dockerfiles. Why (owner's choice): Dependabot offered the new base image
  for each Dockerfile on its own, which would have built the images with another Rust than the one
  CI tests with.
- **No code changed**: rustfmt and clippy, with warnings denied, pass as they are.

## 2027-01-02 — M6: the camera capture covers the whole window and never scrolls

- **The picture and the button that takes it are always in view together.** Why (the owner's first
  try): the capture used the Scan page's layout, a tall picture with a panel under it, so the button
  was below the fold. The controls now take the room they need and the picture what is left, and the
  app's header is hidden until the capture is done or cancelled.
- **The outline stays wholly visible**: the picture is fitted, not cropped to fill the screen, at the
  cost of black bars, since a cropped picture could cut the outline off on a screen of another shape.

## 2027-01-02 — M6: a cube's faces are found while it is turned, and the engine puts them together

On the owner's wish for a scan where the user only turns the puzzle. m6-plan.md, "Automatic capture".
It was listed as not in M6.

- **Written from scratch, no vision library**: patches and grids are a few hundred lines that run in
  10 to 20 ms, where OpenCV's WASM build is several megabytes to download. A trained model would need
  pictures we do not have.
- **The engine judges which face is which** (`assembleFaces`), not the browser: it is the compiled
  puzzle's rotations and the group that say so, for any puzzle with alike faces. The user does not
  have to turn the puzzle in any order, and a misread face is caught because it fits nowhere.
- **The usual colour scheme is preferred, not required**: without it a few scrambled cubes fit
  together in two ways. A cube with another scheme still reads, when no usual one fits. When several
  ways remain, the user is shown them rather than given one in silence.
- **Cubes only, by the shape of the faces** (square grids), and the side-by-side capture stays: for the
  other puzzles, and for when the automatic one fails.

## 2027-01-02 — M6: every look at a side has light of its own

After the owner's first automatic scan: a side was listed several times, and red came out as two.

- **Light is evened out per side**, when views are compared and when colours are classified, because a
  phone sets exposure and white balance anew as the cube turns. Bounded, the tint most, or orange
  would pass for red.
- **On an odd cube the centre says which side it is.** Readings are grouped for counting and showing,
  none is thrown away: red and orange centres can be taken for one, and the engine still decides.
- **The dev server builds the engine when its sources are newer.** The page and the engine change
  together, and only one of them was in git.
