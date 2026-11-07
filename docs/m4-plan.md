# M4 plan — all families (so far: every Pyraminx and Megaminx)

**Status: 2026-11-07, two slices built.** Milestone M4 of [design.md](design.md#milestones) is "all
families": cuboids, Pyraminx sizes, Megaminx sizes, bandaged cubes. The first slice (2026-11-06)
was the classic **Pyraminx** and the classic **Megaminx**, through the engine, both bridges, the
renderer and the solvers. The second ([below](#second-slice-every-size-2026-11-07)) is every size
of both: the **Pyraminx from 3 to 10 layers** and the **Megaminx, Gigaminx, Teraminx and
Petaminx** (3, 5, 7, 9). Cuboids and bandaged cubes are still to come (see the end).

The point of the slice is the one the design is built on: neither family has a code path outside
its generator. Each is a few dozen lines that *describe* a solid, axes and cuts; the compiler,
states, notation, group counts, renderer, drag-to-turn and the generic solver took them as they
are. Only four small generalisations were needed, and each is stated as such below.

## What the slice delivers

| Where | What |
| --- | --- |
| `engine/core/src/pyraminx.rs` | The generator: a tetrahedron, four axes of order 3 through its vertices, `n` equal slabs per axis. Offered at `n = 3`. |
| `engine/core/src/megaminx.rs` | The generator: a dodecahedron, six axes of order 5 through opposite faces, the cuts placed symmetrically. Offered at `n = 3`. |
| `engine/core/src/definition.rs`, `compile.rs` | Two new fields on a definition: `notation.style` (how letter case and layer numbers are read) and `scramble_blocks` (which blocks of layers a scramble may turn). Both are data, read by the generic parser and scrambler. |
| `engine/core/src/notation.rs` | WCA Pyraminx notation (`U`, `u`, `2R`, `1-2L`), and `++` / `--` for a fifth-turn pair (`R++ D--`). |
| `engine/core/src/solve/table.rs` | *Pinned* positions: a piece that never changes place but twists. |
| `engine/core/src/solve/mod.rs` | The Pyraminx's optimal solver and its random states. |
| `engine/core/src/solve/commutator.rs` | A second search for 3-cycles of the form `[x y x⁻¹, z w z⁻¹]`, for orbits the first leaves empty (the Megaminx's edges). |
| `engine/core/src/protocol.rs` | `PuzzleSpec::Pyraminx` and `::Megaminx`. |
| `ui/` | A puzzle picker on the Play page (Cube, Pyraminx, Megaminx), the keys and notation hint from the puzzle's own notation, bridge-check samples. The renderer and drag-to-turn needed no change. |
| `engine/core/tests/families.rs` | Move algebra, notation, scrambles and solvers on both. `group_orders.rs` has their state counts. |

## The oracle

Both counts are the published ones, computed by Schreier–Sims on the compiled moves and compared
with closed formulas:

- **Pyraminx: 75 582 720** states: 6!/2 edge arrangements, 2⁵ flips, 3⁴ axial twists (933 120), and
  3⁴ for the tips.
- **Megaminx: 100 669 616 553 523 347 122 516 032 313 645 505 168 688 116 411 019 768 627 200 000 000 000**:
  corners 20!/2 · 3¹⁹, edges 30!/2 · 2²⁹. A face turn is a 5-cycle of corners and a 5-cycle of
  edges, both even, so each parity holds on its own. The test also checks the formula against the
  figure as quoted everywhere.

The compiler gives the shapes the real puzzles have, without being told: the Pyraminx has 36
stickers on 14 pieces (four tips, four axial pieces, six edges) and 12 rotations; the Megaminx
132 stickers on 62 pieces (12 centres, 30 edges, 20 corners) and 60 rotations.

## The four generalisations

1. **Notation style.** WCA reads a Pyraminx's `R` as the two upper layers and `r` as the tip,
   where SiGN reads `R` as the outer layer and `r` as two. A definition now says which
   (`NotationStyle::Sign` or `::Pyraminx`); the parser and printer branch on that, not on the
   family. `R++` and `R--` are read for any axis of order five or more.
2. **Scramble blocks.** A cube is scrambled with blocks from either end (a Megaminx's caps are
   the same). A tetrahedron's base layer is not a turn hands make (it is the rest of the puzzle
   against the upper two layers), so a Pyraminx scrambles with blocks from the tip. A definition
   says which (`ScrambleBlocks`).
3. **Spins only where they mean something.** The compiler measured every sticker's spin and
   rejected a turn whose spin was not a whole unit. A Megaminx's kite- and trapezoid-shaped
   stickers have no spin: the first vertex of one need not correspond to the first of its image.
   Spin is now measured for stickers of one-sticker pieces only, which is the only place it is
   used.
4. **Pinned table positions.** The Pyraminx's axial pieces twist but never change place (hands
   never turn the base). Without this, the table over them would have 24 times too many
   arrangements, none reachable.

## The solvers

**Pyraminx: optimal in its eight turns** (the four vertices' two upper layers and the four tips,
both ways each: the WCA move set). The edges and axial pieces form a table of 1 866 240 indices
(933 120 reachable) at four bits each. The tips twist apart from everything else, so the search
is iterative deepening over states made of a table index and four tip twists, with two lower
bounds: the table's exact distance, and the number of wrong tips (a turn fixes one at most).
Every step is integer arithmetic on the table's move rows. The state is first turned as a whole so
that the axial pieces are home (a rotation, renamed away afterwards, as for the cubes). God's
number for the classic Pyraminx is 11 without tips and 14 with them; random states solve in about
9 moves on average. The same table gives uniformly random states, so scrambles are random-state
scrambles, as WCA's are.

**Megaminx: commutators.** The first search (`[x y x⁻¹, b]` with `b` a single layer) finds the
corners' 3-cycles but none for the edges; there is no 3-cycle of edges alone that has that form.
The second search takes both halves as conjugates and finds them (32 480 with twists). It runs only
for orbits the first left empty, and only where the pairs stay under 40 million, so the cubes
(whose odd middle centres are legitimately rigid) pay nothing. The centres never move apart from
the rest, so they stay rigid and the parity stage looks after them. Solutions are about 560 turns
(a Megaminx has 62 pieces and a 3-cycle costs eight moves or more); the solver says
"efficient", as it does for any commutator answer.

## Measurements

Native release build on the development machine (`cargo bench -p twistforge-core`).

| | Pyraminx | Megaminx |
| --- | --- | --- |
| compile | 148 µs | 2.1 ms |
| count states (Schreier–Sims) | 93 µs | 1.1 ms |
| solve, tables and solve | 84 ms | 345 ms |
| solve, tables kept | 87 µs | 0.84 ms |
| solution length | 9.3 turns mean over random-move scrambles, 13 at most | 564 turns mean, 613 at most |

In the browser (checked in the app's own browser pane) both scramble, solve and play their
solutions through to "Solved": the Pyraminx in 10 moves on the run checked, the Megaminx in 517.

## What is not done, and why

- **The Kilominx (2) cannot be described this way.** Its face is five corner stickers meeting in
  the centre. The lines between them run from a face's centre to the middles of its edges, which
  are the intersection of that face with planes through its axis and an edge midpoint, and no face
  axis is perpendicular to such a plane. Cuts perpendicular to the face axes either leave a centre
  piece and edge pieces (a cut at the edge middles, which is what was built and compiled: it is
  the Megaminx's shape) or split each corner into two pieces by how many neighbours' caps cover
  it (a cut through the face centre). It needs axes of another kind (through the edges), which
  is the studio's "new mechanisms" and belongs with the richer definitions of M7/M8.
- ~~Master (4) and Professor (5) Pyraminx and the Gigaminx (5)~~: built in the second slice,
  against a published closed formula for every size.
- **Whole-puzzle slab moves** (a Pyraminx's base layer alone, a Megaminx's middle band) are legal
  turns in the model, as a cube's slices are. The solvers use them where they help, and a drag on
  such a piece turns that slab. The Pyraminx's drag does not yet prefer the two-layer turn a real
  hand makes.
- **Cuboids and bandaged cubes**, the rest of M4.
- **Not verified:** a real phone, the Compose smoke test, CI (this slice was built and tested
  locally).

## Second slice: every size (2026-11-07)

The first slice left the bigger sizes out for want of an oracle. A closed formula per family
settles that: Michael Gottlieb's "Number of Positions of Generalized Twisty Polyhedra" (2008)
derives both families orbit by orbit, and the same counts follow from the geometry by hand (below).
Every size offered now has its Schreier–Sims count compared with that formula, exactly
(`tests/group_orders.rs`).

| Family | Sizes | Largest |
| --- | --- | --- |
| Pyraminx | 3 (Pyraminx), 4 (Master), 5 (Professor), 6 … 10 | 10: 400 stickers, 294 pieces, 4.97 × 10¹⁵⁶ states |
| Megaminx | 3 (Megaminx), 5 (Gigaminx), 7 (Teraminx), 9 (Petaminx) | 9: 1 212 stickers, 962 pieces, 3.16 × 10⁹⁹⁶ states |

The Pyraminx goes as far as the cube does. The Megaminx stops at the Petaminx: four cuts below each
face, which is the classic's one plus three. The Examinx (11) compiles and counts correctly, but
its solver tables would take tens of seconds in a browser.

### The oracle

**Pyraminx, `n` layers.** Cuts parallel to the faces split the tetrahedron into small tetrahedra
and octahedra, and every one that shows is a piece. With `g = n − 2` twistable slices (Gottlieb's
`n`):

- 4 tips and 4 axial pieces that twist in place: 3⁴ · 3⁴;
- 6 middle edges, flipping: 6!/2 · 2⁵ (a middle tetrahedron for odd `n`, a middle octahedron for even);
- `g − 1` orbits of 12 wings, mirror images of each other along each edge: (12!/2) each;
- ⌊(g−1)²/3⌋ orbits of 12 face centres, three alike of each colour: 12!/3!⁴ each;
- where `(g−1)² mod 3 = 1`, an orbit of 4 centres, one per face, on the face axes: 4!/2.

Every turn has order three, so it is a product of 3-cycles on every orbit and every orbit's
permutation stays even by itself. Gottlieb's figure leaves out the tips, which is where the three
figures quoted for the Master Pyraminx come from: **2.68 × 10¹⁵ without tips, 2.17 × 10¹⁷ with
them** (the count here, 217 225 462 874 112 000). The third figure, 4.33 × 10¹⁹, matches no
counting of the puzzle found here, with or without tips or centre spins.

**Megaminx, `n = 2k + 1` layers** (`k` cuts below each face, Gottlieb's `n`):
`30! · 20! · 60!^(k² − 1) · 5!^(−12k² + 12k) · 2^(28 − k) · 3¹⁹`. Orbit by orbit, the corners and
middle edges as on the Megaminx, `k − 1` orbits of 60 wings (60!/2 each) and `k² − k` orbits of 60
centres, five alike of each colour (60!/5!¹² each). The Gigaminx comes to 3.648 × 10²⁶³, the
figure quoted for it. (A comment under the article says the wings have no parity, which would
double the count; Schreier–Sims says they do, as every face turn is a 5-cycle.)

### The geometry

- **The Megaminx's cuts had to change** (for sizes past 3; the classic is unchanged). The first
  slice stepped each cut down by `√5 − 2`, which for the Gigaminx put the second cut below
  `1/φ = 0.618` of the inradius. There, two non-adjacent neighbours' cuts overlap on a face, which
  leaves no middle edges and makes pieces no real Gigaminx has; for 9 the cuts would even pass the
  corners. Now cut `j` crosses the edges leaving a face's corners at `j · 3 cos 72° / n` of their
  length: the classic's `cos 72°` for `n = 3`, and always below a half, so every cut stays above
  `1/φ`. The faces then show the pentagonal grid of the real puzzles: `1 + 5k(k + 1)` stickers.
- **Even Megaminx sizes are rejected.** A Master Kilominx (4) has no face centre: its centre
  pieces meet in the middle of the face. Cuts perpendicular to the face axes cross a face in lines
  parallel to its edges, and the only way to remove the centre is to pass those lines through it,
  which (as for the Kilominx) splits pieces instead. The even sizes wait with the Kilominx for
  other kinds of axes.

### Two more generalisations

5. **A sticker's spin is measured from a vertex chosen by its shape.** The Gigaminx's centres are
   kites and parallelograms, the first one-sticker pieces without full symmetry. Their first
   vertex depended on how the clipping happened to run, so spins came out as fractions of a unit
   and the compile failed. The frame vertex is now the one from which the outline (side lengths
   and corner angles) reads first. Congruent stickers get corresponding vertices, and regular
   polygons tie and keep vertex 0, so no cube, Pyraminx or Megaminx changes.
6. **Frames are aligned along the moves.** Corresponding vertices are still only defined up to the
   shape's symmetry (a parallelogram's two sharp corners look alike), so a turn could appear to
   spin a centre by half a turn, and its orbit got two orientations it never shows. Per orbit, the
   compiler now walks the places from the first piece along the moves and turns each newly reached
   place's frame so that the move reaching it spins nothing. What is left is what a piece can carry
   round a loop back to where it started: a cube's centres keep their quarter turns, and a
   Gigaminx's centres have one orientation, as they should. Group orders are unchanged; only how
   twists are written.

### The solver

Bigger sizes are solved by the generic commutator solver, as the Megaminx is. Three changes made
it work and fast, and none changes a cube's answer (every cube solution length is as in
[m3-plan.md](m3-plan.md), and the Megaminx's 564 turns mean is as above):

- **Orbits carried by the frame** (every move moves their places as some whole-puzzle rotation
  does: a Megaminx's face centres, a Pyraminx's tips and axial pieces, the four on-axis centres)
  get no 3-cycle search; the parity stage puts them home, as it did.
- **The second search scales.** It used to be skipped past 40 million pairs, which left the
  Gigaminx's middle edges and one centre orbit without a single 3-cycle. It now applies only pairs
  whose one shared position lies in an orbit still without cycles, and, past 40 million pairs,
  stops once each has 64 seeds (conjugation makes the rest). A dense array replaces the hash map
  of found cycles where the orbit is small enough (a 60-piece orbit has 216 000 triples).
- **Lone twists are left to the end.** A Pyraminx's tip turns alone. The parity stage's search no
  longer carries the tips' twists (81 times fewer states, 12 s → 70 ms on the Master Pyraminx),
  and each is twisted home at the end.

### Measurements

Native release build (`cargo test --release -p twistforge-core --test families -- --include-ignored
--nocapture`), three random-move scrambles each. "First" is the first solve, tables included.

| Puzzle | Turns, mean | Turns, max | First solve | Later solves |
| --- | --- | --- | --- | --- |
| Master Pyraminx (4) | 84 | 89 | 0.1 s | 30–80 ms |
| Professor Pyraminx (5) | 170 | 186 | 0.07 s | 30–120 ms |
| Pyraminx 6 | 305 | 319 | 0.04 s | under 10 ms |
| Pyraminx 7 | 387 | 393 | 0.3 s | 60–150 ms |
| Pyraminx 8 | 562 | 583 | 0.26 s | 30–130 ms |
| Pyraminx 9 | 729 | 744 | 0.18 s | under 20 ms |
| Pyraminx 10 | 905 | 970 | 0.42 s | 0.2 s |
| Gigaminx (5) | 1 455 | 1 488 | 0.7 s | 4 ms |
| Teraminx (7) | 2 648 | 2 670 | 2.6 s | 10 ms |
| Petaminx (9) | 4 195 | 4 250 | 5.8 s | 20 ms |

The later solves vary with the parity stage's search, which on a Pyraminx with four on-axis
centres also places those. Counting states takes 26 ms for the 10-layer Pyraminx and 1.4 s for
the Petaminx (Schreier–Sims on 1 212 points).

In the browser (the app's own pane, WASM): the Professor Pyraminx scrambled, solved in 49 moves
(88 HTM) and played through to "Solved in 49 moves"; the Petaminx compiled and drew in 0.3 s (962
pieces, 360 000 triangles, 3 ms a frame), solved in 8.6 s the first time and 0.19 s the next,
4 116 and 4 199 moves, both jumped to the end and "Solved". A drag on a Gigaminx wing turned its
inner slice and was recorded as `2R'`.

### Still not done

- The even Megaminx sizes and the Kilominx (see above), and the Examinx (11) and bigger.
- Big-Pyraminx notation is the WCA style extended: `R` is everything but the base, `r` the tip,
  `3R` one layer and `2-4R` a range. There is no settled notation for these puzzles to follow.
- Solutions are long (commutators only, about four turns per sticker on the Petaminx). A reduction
  solver, like the cubes' missing true N×N reduction, would shorten them.
- **Not verified:** a real phone, Docker Compose, CI.
