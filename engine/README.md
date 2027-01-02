# engine/

The Rust engine and everything built from it, as one Cargo workspace (root `Cargo.toml`).

| Crate | Builds to | What it is |
| --- | --- | --- |
| `core/` (`twistforge-core`) | library | The engine: the geometry compiler, states, notation, Schreier–Sims, the solvers (`solve/`), and `protocol.rs`, the JSON every bridge speaks. No web, no threads, no clock. |
| `wasm/` (`twistforge-wasm`) | `cdylib` → WASM | Two exports for the browser worker, `engineInfo()` and `runJob(json, onProgress)`, JSON strings in and out. |
| `service/` (`twistforge-service`) | binary + Docker image | The solver service (axum): `GET /health`, `POST /solve`, `GET /jobs/{id}/events` (SSE), `DELETE /jobs/{id}`. Internal only: no auth, no published port. |
| `cli/` (`twistforge`) | binary | `twistforge info`, `twistforge run <request.json \| ->`, `twistforge tables <dir> [standard \| strong]` (builds the optimal 3×3×3 tables). |

## Commands (from the repository root)

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo fmt --all
```

```bash
cargo bench -p twistforge-core
```

```bash
cargo test -p twistforge-wasm --target wasm32-unknown-unknown
```

The last one runs the WASM smoke tests in Node through `wasm-bindgen-test-runner`
(`.cargo/config.toml`). It needs the `wasm32-unknown-unknown` target, which rustup installs with
the pinned toolchain, and the wasm-bindgen CLI at exactly the version pinned in `wasm/Cargo.toml`:

```bash
cargo install --locked wasm-bindgen-cli --version 0.2.130
```

Run the service locally on the port the host's Development settings expect. The second argument
is the directory of the optimal 3×3×3 tables (`TWISTFORGE_TABLES` in the container): read at
start, or built there once if missing. `TWISTFORGE_OPTIMAL` picks their strength: `strong` (the
default: 1.7 GB, about a minute to build on every core, 4 s to read) or `standard` (115 MB, a few
seconds). `GET /health` says `optimal: loading`, `ready` or `unavailable: …`:

```bash
cargo run --release -p twistforge-service -- 127.0.0.1:8091 target/tables
```

Build the optimal tables ahead, for a machine that should not build them itself (the file is
`optimal333-strong-v3.bin` or `optimal333-standard-v3.bin`, the one the service reads):

```bash
cargo run --release -p twistforge-cli -- tables target/tables strong
```

The optimal solver's measurements (tables, their distributions, seeded scrambles solved on
`THREADS` threads; see [docs/m5-plan.md](../docs/m5-plan.md)):

```bash
STRENGTH=strong THREADS=16 cargo run --release -p twistforge-core --features threads --example optimal -- target/tables/optimal333-strong-v3.bin 3 40
```

`DUAL=off` leaves out the inverse state's bounds (the dual lookup), to measure what they gain.

The core is built without threads for WASM; the `threads` feature (on for the service and the
CLI) lets the optimal search use every core.

Try a job without a browser or a server:

```bash
echo '{"kind":"enumerate","generators":[[1,2,3,0],[1,0,2,3]]}' | cargo run -q -p twistforge-cli -- run -
```

```bash
echo '{"kind":"algorithm","puzzle":{"family":"cube","size":3},"moves":"R U R'"'"' U'"'"'"}' | cargo run -q -p twistforge-cli -- run -
```

The shape-graph spike for jamming and bandaged puzzles (not part of the engine's API; see
[docs/m4-plan.md](../docs/m4-plan.md#spike-the-shape-graph-2026-11-09)):

```bash
cargo run --release -p twistforge-core --example shape_graph -- bandaged --list
```

The cuboid solver's measurements (build time, shapes round home, the orders of H and G\*, and
seeded scrambles solved; see
[docs/m4-plan.md](../docs/m4-plan.md#sixth-slice-the-cuboid-solver-2026-11-09)):

```bash
cargo run --release -p twistforge-core --example solve_cuboids -- 2 2 4 3 3 5 n5
```

The spike that measured the free turns (which turns a jamming puzzle never refuses, and where
every other turn leads; see
[docs/m4-plan.md](../docs/m4-plan.md#seventh-slice-the-free-turns-2026-11-10)):

```bash
cargo run --release -p twistforge-core --example free_turns -- 4 4 6 3 5 7 n9ii
```

How well jamming scrambles mix (`jam::scramble`): over seeded scrambles, how many pairs of pieces
that touch at home are still together at the end, how many no move ever pulled apart, and how
long a scramble takes; see [docs/decisions.md](../docs/decisions.md) (2026-11-11):

```bash
cargo run --release -p twistforge-core --example scramble_bonds -- n9 n9ii n5 4 4 6
```

## What is in `core/`

Read [docs/m1-plan.md](../docs/m1-plan.md) for how the pieces fit together,
[docs/m2-plan.md](../docs/m2-plan.md) for what M2 added for the renderer, and
[docs/m3-plan.md](../docs/m3-plan.md) for the solvers, and [docs/m4-plan.md](../docs/m4-plan.md)
for the Pyraminx, Megaminx, octahedron and icosahedron families, the shape-shifting cuboids, the
bandaged cubes and the Skewbs.

| Module | What it does |
| --- | --- |
| `definition.rs`, `cube.rs`, `pyraminx.rs`, `megaminx.rs`, `octahedron.rs`, `icosahedron.rs` | A puzzle definition (solid, axes, cuts, move names, how notation reads and how a scramble turns) and the generators: the N×N×N cube (2–10), the Pyraminx (3–10 layers), the Megaminx (3, 5, 7, 9: up to the Petaminx), the face-turning octahedron (2–10: Skewb Diamond, FTO, …), the vertex-turning octahedron (3, 5, 7, 9: Trajber's, …), the face-turning icosahedron (2–5) and the vertex-turning icosahedron (2–9, the Megaminx's axes). `cuboid.rs`: the shape-shifting x×y×z cuboid (2–10 per side) and the cube-shaped cuboids (3×3×9, 3×3×9 II, 3×3×5), the families with `jamming` set; a definition's `regions` cut parts of the solid their own way (the II's centre strips). `bandaged.rs`: bandaged 3×3×3s, groups of pieces fused together (`bandages`, written by face letters such as `BL+L+B`), jamming too; the owner's cube with one free corner. `skewb.rs`: the Skewb mechanism (four corner axes, each cut through the centre, turned as WCA names them: `R`, `U`, `L`, `B`) in a cube and in a dodecahedron (Meffert's Skewb Ultimate). `mirror.rs`: Mirror Blocks, the 3×3×3's mechanism in a cube off its centre, one colour, a jamming puzzle that never jams whose bare faces may show anywhere (`bare_faces`). `pocket.rs`: Meffert's Pocket Cube, the 3×3×3's mechanism in a cube off its centre with layers s, s, 2s, its cells fused into seven big cubes round a corner of eight small ones; a definition's `paints` give the stickers of part of a face their own colour (jamming puzzles only), here the small cubes' green, yellow and blue among purple. `square2.rs`: the Square-2, a Square-1 with its corners cut in half, `U` and `D` turning by twelfths and the slice by a half, the top and bottom layers regions cut into twelve wedges; scrambles turn the notation's face letters only (`ScrambleBlocks::FaceLetters`). `ghost.rs`: Meffert's Ghost Hedgehog, a 3×3×3 core in a cylinder (24 facets) with `y` and `z` tilted, solved with `y`'s outer layers turned off the grid by tenths of a quarter (`offsets`: their cells are cut from the solid turned back, pose zero is the grid state), so only `y` turns until they are turned back. |
| `geometry.rs` | Vectors, planes, polygon clipping, rotations, with the tolerances in one place. |
| `compile.rs` | Definition → compiled puzzle: stickers, pieces (with their cells), orbits, layer moves, rotations. A one-sticker piece's spin frame comes from its shape and is aligned along the moves, so spins count only what a piece can come back turned with. A shape-shifting definition gets every cell as a piece, the inside ones too, and pose data instead of orbits and moves. |
| `jam.rs` | Jamming puzzles (a fine axis, such as the Ghost Hedgehog's `y` by tenths, makes its poses its turns after the group the others generate, and a turn that would give a piece no pose, `NO_POSE`, is blocked; a puzzle solved off the grid has its own solved poses, `Jamming::solved`, and `PoseState::grid` for pose zero; turns that are not symmetries of what they cut: shape-shifting cuboids, cube-shaped cuboids with squashed layers): each piece's pose; pieces across a cut that make a column round the axis stay while the rest turns round them; no turn may leave pieces hanging free (`holds_together`) or turn an inside face outward (`shows_inside`), unless the pieces it would strand are held only through its block, which then carries them along as the wider block made (`PoseState::make`); no turn may split a group of pieces fused together (`Why::Fused`), and a hand that tries turns the smallest wider block that takes every group it touches whole, short of the whole axis (`PoseState::whole_groups`: a Pocket Cube's `R` at home is `Rw`); (one of the rotations the axes generate), which pieces a turn moves or which piece blocks it (a piece across one of its cuts), "solved" by look up to a whole-puzzle turn, and scrambles that only make possible turns and never jam the puzzle. |
| `appearance.rs`, `state.rs` | What the puzzle looks like; states, applying moves, "solved" by look. |
| `notation.rs` | WCA/SiGN parse (WCA Pyraminx style, `R++` for fifths), print, invert, simplify, metrics, the canonical name of any turn, and the guide: the moves a person reads a puzzle's notation by (`guide`), which the compiled puzzle carries for the Play page to draw. |
| `scramble.rs` | Random-move scrambles, seeded by the caller, their length from the definition. |
| `group.rs`, `count.rs`, `bigint.rs`, `rng.rs` | Schreier–Sims, state counts, big integers, seeded randomness. |
| `read.rs` | Reading a state off a look (M6, [docs/m6-plan.md](../docs/m6-plan.md)): one label per sticker (a camera's colour groups, a net painted by hand) matched to the puzzle's colours by the pieces (the reference piece pins its labels, the rest by a vote of the pieces that could stand at each place), the puzzle turned whole by each rotation until the reference piece is home, then a state found on the stabiliser chain of the moves that keep it still (`StabiliserChain::element_where`), or what is wrong: unread stickers, a colour's count, a piece that does not exist or shows twice, the twists of one kind of piece (found by letting that kind turn freely), else two pieces swapped. `setup` turns a state into moves from solved (the inverse of a fast solve, checked by look). Group puzzles only. |
| `enumerate.rs`, `perm.rs` | The M0 brute-force enumeration and its permutation type. |
| `solve/mod.rs` | Which solver runs, big cubes in stages, the check that every answer looks solved, the fallback to commutators, random states, and the rigid orbits placed one after another (`place_rigid`). |
| `solve/reduce.rs` | True reduction for the 4×4×4 (`Method::Reduction`, `Auto` there): one pair of centres onto an axis, the others onto the other two, each wing into its set of twelve (so no edge is ever flipped alone), eight edges paired four at a time over a table of four edges' wings with their labels forgotten, the last edges by the last-two-edges sequence turned every way after face-turn setups, the centres by sequences that keep every pair down an exact cost table, OLL and PLL parity, then the cube read as a 3×3×3 and solved by two-phase. About 88 HTM. The sequences and the reading are checked on the solved cube when the tables are built. |
| `solve/reduce5.rs` | True reduction for the 5×5×5 (`Method::Reduction`, `Auto` there): both centre orbits onto their axes (the middle centres never move, so the goals are the solved cube's), the wings into their sets and the middle edges oriented, wings onto middle edges four at a time over the 4×4×4's four-wing table (one table for both sets, through a whole-cube turn), the last wings by pure 3-cycles (commutators conjugated until every 3-cycle of wing places has its shortest), the t-centres then the x-centres by tredge-keeping sequences down exact cost tables, then two-phase. OLL parity is settled in phase 2. About 147 HTM. |
| `solve/commutator.rs` | The generic solver: pure 3-cycles as commutators (a second search, with both halves conjugated, for orbits the first leaves empty), closed under conjugation; the parity stage, which also places orbits carried by the frame, and says at once when a rigid orbit is too big to search (`OutOfReach`); orbit by orbit; pieces a move twists alone, last. |
| `solve/commutator/relative.rs` | For orbits with no pure 3-cycle and too big to place by search (the icosahedra's): 3-cycles pure only relative to the orbits solved before them, from commutators of turns and of powers that vanish on those orbits, and the order to solve them in; twist pairs for orbits carried by the frame whose twist shows. |
| `solve/poses.rs` | Optimal solving of small jamming puzzles (the bandaged cubes, the 2×2×3) from a complete distance table over their states, by look and up to a turn of the whole puzzle, which turns are possible worked out once per shape; refused past 3 million states. `Model`, what both jamming solvers share: moves, frame symmetries, placements, shapes, which moves are allowed. |
| `solve/free.rs` | The free turns of a jamming puzzle: the turns nothing ever blocks, found by sampling scrambles, form a group (a 4×4×6's are a 4×4×4's, a 3×3×9's a 3×3×3's). They are compiled as an ordinary puzzle; a scrambled shape is read as one of its states (`StabiliserChain::element_where` in `group.rs`) and solved by the group solvers by look, which brings the shape home and, piece for piece, everything those turns carry rigidly. No dead ends; where the free turns do not reach a shape, `shapes.rs` searches. |
| `solve/shapes.rs` | The cuboid solver (`Method::Shape`): the shape restored first (a table of the shapes round home; beyond it the free turns of `free.rs` where they are trusted, else a descent led by how far each piece is from a home placement, with commutators of two moves and random restarts out of dead ends), then the colours: the shape-keeping turns compiled as an ordinary puzzle (H) and solved by the group solvers, after a short product of loops (turn sequences that leave the shape and come back) moves the colouring into H. Loops from a breadth-first search round home, as rider loops where there are free turns (a turn that is not free and the free turn to the same shape differ by a loop that moves only what rides, a 4×4×6's caps), and from random walks otherwise. Each colour answer is checked by look before it is taken. |
| `solve/words.rs` | Minkwitz's word tables over a stabiliser chain: a solver for any group given by generators with move sequences, the fallback where the commutator solver cannot finish (a 2×3×4's half-turn group). |
| `solve/square.rs` | The Square-2, recognised by its axes (12 and 2, three and two layers): its wedges read as a permutation of 24 slots and the middle layer's flip, in the frame of the middle's left half; solved by `R` for the flip, `U` for parity, then double swaps (the shortest `R (a,b) R (c,d) R (e,f) R` that swaps two pairs) conjugated by the shortest setups over ordered quadruples of slots. About 150 turns. |
| `solve/skewb.rs` | Optimal solving for the Skewb mechanism (the Skewb, the Skewb Ultimate, the Skewb Diamond), recognised by its four order-3 axes of two layers: iterative deepening in the eight turns that leave a piece in no named layer alone (the Skewb's `UFR`), bounded by a distance table per orbit; orientations only where they show. |
| `solve/table.rs` | Optimal solving from a complete distance table (the 2×2×2, an even cube's corners, the Pyraminx's edges and axial pieces). |
| `solve/twophase.rs` | Kociemba's two-phase, from the engine's own orbits (the 3×3×3, an odd cube's corners and middle edges). Where a 3×3×3's centres show their spins (the Ghost Hedgehog's free puzzle), the same search brings them home: phase 1 also leaves the side centres at halves, phase 2 also brings every spin home, each pruned by its own tables. |
| `solve/moves.rs`, `solve/coord.rs` | Precomputed turns, whole-puzzle rotations and renaming through them; permutation and combination ranks. |

The tests that matter most are `core/tests/group_orders.rs` (every size of every family against
its closed formula: published for the cubes, Pyraminx and Megaminx, derived orbit by orbit for the
octahedra and icosahedra and matched to the published figures where there are some),
`core/tests/move_algebra.rs`, `core/tests/families.rs` (the same, and notation, scrambles and
solvers, for every Pyraminx and Megaminx), `core/tests/polyhedra.rs` (the same for the octahedra
and icosahedra, and that nudging any cut changes no piece), `core/tests/cuboids.rs` (the
shape-shifting cuboids, which have no group order: a cuboid with equal sides must show what the
cube shows after the same turns, and the blocking and shapes worked out by hand),
`core/tests/bandaged.rs` (the owner's bandaged cube: the turns its fused groups allow, and a
distance table of exactly the 1 108 800 states the shape-graph spike counted),
`core/tests/skewb.rs` (the Skewbs: pieces, WCA notation, every state up to four turns solved in
exactly its distance, scrambles solved optimally), `core/tests/mirror.rs` (Mirror Blocks against
the 3×3×3 they are: the same poses after the same turns, solved exactly when the 3×3×3 is, no turn
ever jammed, the free group the supercube's times 24, scrambles solved), `core/tests/pocket.rs`
(the Pocket Cube: its cells, groups and paints, the turns open at home and after a thick turn
worked out by hand, look-alike big cubes trading places, and the oracle: painted apart, it has
exactly the 250 560 states of the bandaged 3×3×3 with its groups, and as sold a sixth of them;
scrambles solved optimally, every move replayed), `core/tests/square2.rs` (the Square-2: its
wedges, the slice that never jams, its group of exactly 2 · 24! by Schreier–Sims, Jaap's
notation, scrambles of `U`, `D`, `R`, and states from any turns solved), `core/tests/ghost.rs`
(the Ghost Hedgehog: solved, only `y` turns; `U D3'` in tenths gives the grid state where all nine
layers turn; quarter turns on the grid never jam and a tenth of `y` locks the rest; every piece
shows its turn; scrambles start onto the grid and are solved), `core/tests/cuboid_solver.rs` (the cuboid solver: the groups of loops at home have the orders
the spike measured, H is the cube's group where it must be, and every solution replays), and
`core/tests/solvers.rs` (every
solver on every cube size, checked by look, with bounds on length). The biggest cubes, and the
bigger Pyraminxes, Megaminxes, octahedra and icosahedra, are `#[ignore]`d in debug builds; CI runs them in
release:

```bash
cargo test --release -p twistforge-core --test solvers --test families --test polyhedra --test bandaged --test pocket --test cuboid_solver -- --include-ignored --nocapture
```

## The protocol

A request is tagged by `kind`. There are eight:

| `kind` | Request | Result |
| --- | --- | --- |
| `enumerate` | `generators`, `maxStates?` | `order`, `distances`, `complete` (M0's bridge check) |
| `compile` | `puzzle` | the compiled puzzle: `faces`, `stickers`, `pieces` (each with its `cell`, the convex solid the renderer meshes), `orbits`, `axes`, `moves`, `referencePiece`, `notation` (with `guide`, each move a person reads the notation by, named and as a turn), `scrambleLength` |
| `countStates` | `puzzle`, `visibleSpins?`, `seed?` | `order` and `distinct`, as decimal strings |
| `algorithm` | `puzzle`, `moves?`, `turns?` | `moves`, `simplified`, `inverse`, `metrics`, `simplifiedMetrics`, `solved`, `state`, `turns` (every move as a turn with its name) |
| `scramble` | `puzzle`, `seed`, `length?` | `moves`, the same as `turns`, and `randomState` |
| `solve` | `puzzle`, `moves?`, `turns?`, `method?` | `method`, `optimal`, `moves`, `turns`, `metrics` |
| `readLook` | `puzzle`, `labels` (one per sticker, `null` where unseen) | `valid`, `moves` and `turns` (the setup: moves from solved that show the scan), `faceLabels` (the label each face shows after the setup), `problems` (each a `kind`, `unreadable`, `counts`, `piece`, `duplicate`, `orientation` or `parity`, and its `stickers`) |
| `assembleFaces` | `puzzle`, `faces` (each face's labels in the order of face 0's stickers, in any order and held any way round), `scheme?` (the label expected on each solved face), `limit?` | `ways` (each way they fit: per sticker, which of the given stickers lies there, counted through `faces`), `complete`, `inScheme` |

A turn is `{"axis":0,"layers":[0,1],"amount":3}`: `amount` steps clockwise seen from the axis tip,
of the layers counted from the tip. The `algorithm` job applies `turns` after the text `moves`, so
a front end that only handles turns (a drag, a history) gets them named in the puzzle's notation.
The last puzzle compiled is cached per thread, so a stream of small requests for one puzzle does
not recompile it each time.

`solve` solves the state that `moves` then `turns` reach from solved. `method` is `auto` (the
default: `optimal` for the 2×2×2, `twoPhase` for the 3×3×3, `staged` for bigger cubes), or one of
those, or `commutator` (any puzzle). A named method that does not apply fails. Every answer is
checked to look solved before it is sent, and `optimal` is true only when it is known to be as
short as possible. `scramble` without a `length` scrambles the 2×2×2 and 3×3×3 from a uniformly
random state (`randomState: true`), everything else by random moves. Solver tables are built the
first time a puzzle is solved and kept for the life of the process.

`assembleFaces` puts a puzzle together from faces seen on their own (M6, a camera watching the
puzzle being turned): a seen face can lie on the puzzle as the whole-puzzle rotations carry face 0,
and the search keeps the placements whose pieces can exist and that read as a state. Ways that keep
`scheme` come first, others only when there are none; more than one way means the faces alone do not
say (about one scrambled 3×3×3 in forty).

`readLook` reads a scan (M6). A label is any number the caller uses for one colour it saw; the
engine matches labels to colours by the pieces, so a puzzle with another colour scheme reads, and
turns the puzzle whole when it was held with its reference piece elsewhere. A state comes back as a
setup the page holds like a scramble, so every other request works on it unchanged. Jamming
puzzles are refused (their shape is part of their state). Readers are kept per puzzle like the
solver tables: about a millisecond to build for a 3×3×3, a tenth of a second for a 10×10×10.

A puzzle is named by family: `{"family":"cube","size":3}`, sizes 2 to 10.

A job answers with events tagged by `type`: any number of `progress`
(`{"type":"progress","depth":3,"nodes":40,"elapsedMs":7}`), then exactly one of `done` (with a
`result`), `failed` (with a `message`) or `cancelled`. The service sends each as a server-sent
event named after its `type`; the WASM build passes each to the callback as a JSON string. The
tests in `core/src/protocol.rs` pin the format; `ui/packages/engine/src/protocol.ts` mirrors it.

## Windows: `LNK1104: cannot open file 'msvcrt.lib'`

Rust uses the first Visual Studio install that claims to have the C++ tools. If that one's MSVC
toolset lacks the x64 libraries (seen with VS 2026 Community next to Build Tools 2026), every link
fails. Fix it in the Visual Studio Installer: add "MSVC x64/x86 build tools" to the install Rust
picked, or remove its C++ workload so Rust finds the complete one. As a stopgap, run cargo from a
"x64 Native Tools" prompt of the complete install (`vcvars64.bat`).
