# M4 plan — all families (so far: every Pyraminx and Megaminx, the octahedra and icosahedra)

**Status: 2026-11-07, three slices built.** Milestone M4 of [design.md](design.md#milestones) is "all
families": cuboids, Pyraminx sizes, Megaminx sizes, bandaged cubes. The first slice (2026-11-06)
was the classic **Pyraminx** and the classic **Megaminx**, through the engine, both bridges, the
renderer and the solvers. The second ([below](#second-slice-every-size-2026-11-07)) is every size
of both: the **Pyraminx from 3 to 10 layers** and the **Megaminx, Gigaminx, Teraminx and
Petaminx** (3, 5, 7, 9). The third ([below](#third-slice-the-octahedra-and-icosahedra-2026-11-07))
adds the two Platonic solids that were missing, the **octahedron** and the **icosahedron**, each
turned about its faces and about its vertices; the octahedra are solved, the icosahedra not yet.
Cuboids and bandaged cubes are still to come.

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

## Third slice: the octahedra and icosahedra (2026-11-07)

The tetrahedron, cube and dodecahedron had their puzzles; this slice adds the other two Platonic
solids, each turned **about its faces and about its vertices**: four families, every one a
generator of a few dozen lines, as before.

| Family | Generator | Sizes | Classic | Largest |
| --- | --- | --- | --- | --- |
| Face-turning octahedron | `octahedron::face_octahedron` | 2 … 10 | 2 the Skewb Diamond, 3 the FTO | 10: 800 stickers, 686 pieces |
| Vertex-turning octahedron | `octahedron::vertex_octahedron` | 3, 5, 7, 9 | 3 Trajber's Octahedron | 9: 488 stickers, 386 pieces |
| Face-turning icosahedron | `icosahedron::face_icosahedron` | 2 … 5 | | 5: 980 stickers, 722 pieces |
| Vertex-turning icosahedron | `icosahedron::vertex_icosahedron` | 2 … 9 | | 9: 1 220 stickers, 962 pieces |

Each is in the protocol (`faceOctahedron`, `vertexOctahedron`, `faceIcosahedron`,
`vertexIcosahedron`), in the Play page's picker and in the bridge check's samples. The renderer and
drag-to-turn took them unchanged.

### The geometry

- **Face-turning octahedron.** Four axes of order 3 through opposite faces, the distance between
  two opposite faces cut into `n` equal slabs. An octahedron is a tetrahedron with its corners cut
  off at the middle of its edges, so these are the Pyraminx's cuts and every face shows the same
  grid of `n²` triangles. The faces are named as an FTO's (`U F BR BL` round the top, `D B L R`
  opposite), `BR` and `BL` typed `G` and `H`, the Megaminx's letters for them.
- **Vertex-turning octahedron.** Three axes of order 4: a cube's mechanism, cut at
  `±c·R·(1 − 2k/n)` with `c = n/(3n − 4)`. On a face, the three axes' cuts are lines parallel to
  its edges; this `c` spaces them evenly, the triangle in the middle of the face included, keeps
  every one of the cube's outer pieces on the surface (its corners become the face centres) and
  lets no three lines meet in a point. Equal slabs between the vertices (`c = 1`) shrink the face
  centres to points (Jaap Scherphuis's "corner-turning octahedron"). **Even sizes are rejected**:
  their middle cut contains four of the solid's edges, so every piece would show one sticker.
  Letters, slices and rotations are the cube's.
- **Face-turning icosahedron.** Ten axes of order 3. Along a face axis the vertices lie in rings at
  1, φ⁻³, −φ⁻³, −1 of the inradius, as along a dodecahedron's face axis, and the Megaminx's rule
  carries over with its reason: cut `j` crosses the edges from the face to the second ring at
  `j · 3 cos 72° / n` of their length, always below a half. At a half, the three edge neighbours'
  cuts meet at the middles of the face's edges and the middle edges vanish; deeper, the cuts
  cross into pieces no grid has. Even sizes add a cut through the centre. The six faces that touch
  `U` at a vertex only have no usual names and get `A C E I J K`, their opposites `M N O P Q S`.
- **Vertex-turning icosahedron.** The Megaminx's six axes and letters (an icosahedron's vertices
  are a dodecahedron's face normals; `megaminx::axes_and_turns` is shared). Measured as the
  fraction `t` of the way from a vertex down to its five neighbours, a cut makes a puzzle only for
  `2/3 < t < 1`: above, it passes above the centres of the faces round the vertex, the caps never
  overlap and everything but the tips is one piece; below, it cuts the neighbours off their tips.
  Inside, every depth gives the Megaminx's pieces on the dual solid (62, 242, 542, 962 for 3, 5,
  7, 9). The cuts are `t = 2/3 + 2j/(3(n + 1))`; even sizes add the centre cut and count it as
  half a step. Spacing every size in `k + 1` steps put the 8-layer puzzle's first cut at
  `t = 3/4`, where two vertices' cuts and the centre cut cross a face in one point and a sticker
  vanishes: 1 100 stickers instead of 1 160.
- **Colours.** The octahedra have eight. The icosahedra have twenty in ten pairs: each face axis
  of the face-turning puzzle has a hue, a darker shade on one face and a lighter one opposite.
  Opposite faces never touch, so no two faces that meet are the same hue.

`tests/polyhedra.rs` nudges every cut of every size by 0.3 % both ways and requires the same
stickers and pieces: no cut rule may leave a coincidence. The face-turning octahedron is left out
on purpose: its triangular grid has three lines through every grid point, which is what makes an
FTO's nine triangles.

### The oracle

There is no published closed formula for any of these families past their classic size, so each
has one derived orbit by orbit, the way Gottlieb's are, and checked against the compiled count for
every size offered (`tests/group_orders.rs`). Where a figure is published it is matched too (Jaap
Scherphuis's tables: the Skewb Diamond's 138 240, the FTO's 31 408 133 379 194 880 000 000 and
Trajber's Octahedron's 40 503 019 070 029 824 000).

- **Face-turning octahedron**: corners 6!/2 · 2⁵ (a turn's rotation about a corner is a half
  turn, so corners show two of four orientations); `n − 2` orbits of 12 edge pieces that never
  flip, 12!/2; orbits of 12 centres, three alike on each of four faces, 12!/3!⁴; for `n` not a
  multiple of 3, two orbits of four on-axis centres, 4!/2; the 12 rotations counted once.
- **Vertex-turning octahedron**: the odd cube's count with what shows changed. Corners (the face
  centres) 8!, no twist; middle edges 12!·2¹¹, parity tied to the corners'; the vertex pieces
  (the cube's middle centres) show their quarter turns, 4⁶/2; wings 24!; centres three alike on
  each face, 24!/3!⁸.
- **Face-turning icosahedron**: corners 12!/2 · 5¹¹; middle edges 30!/2 · 2²⁹ for odd `n`; wing
  orbits 60!/2 (the two on an edge look alike but sit mirrored); centre orbits, three alike on
  each face, 60!/3!²⁰; the 20 face centres hold the frame for `n = 3` (they move only with the
  middle slab) and otherwise move as pieces, 20!/2, with the 60 rotations counted once. The orbit
  counts per size are read off the faces' grids (10, 16, 37, 49 stickers a face).
- **Vertex-turning icosahedron**: face centres 20!/2; middle edges, `m − 1` wing orbits and
  `m(m − 1)` centre orbits with `m = ⌊n/2⌋`; tips 5¹² for odd `n` (they never move, and the rest
  of the group is perfect, so every twist occurs), 12!/2 · 5¹² / 60 for even `n`. At 3 that is the
  Megaminx's count with the corners' 3¹⁹ hidden and the centres' 5¹² shown.

### The solver

The octahedra are solved by the generic commutator solver, and needed one change; the icosahedra
were not solved in this slice (they are now: see
[Solving the icosahedra](#solving-the-icosahedra-2026-11-07)).

- **The parity stage works in stages.** The FTO's corners and the 4-layer FTO's two sets of four
  on-axis centres have no pure 3-cycle of the forms the library finds, so they are *rigid*, and
  the parity stage searched their product: 11 520 corner arrangements times 144, about 20 s a
  solve. It now places the rigid orbits in turn (`place_rigid` in `solve/mod.rs`), each search
  using only the moves that leave the orbits already placed alone (an FTO's inner slices never
  touch its corners). Where an orbit cannot be placed that way it is searched together with the
  next ones, and where even all the rest cannot, everything at once, as before. A puzzle with at
  most one rigid orbit (every cube, Pyraminx and Megaminx) runs the same search as before.
- **The icosahedra say at once that they are out of reach.** Their five-sticker pieces (the
  face-turning puzzle's corners, the vertex-turning puzzle's tips) show their twist and get no
  pure 3-cycle or lone twist from either search, and neither do several of the face-turning
  puzzle's 60-piece orbits: with ten axes, two turns' footprints almost never meet in a single
  piece. A breadth-first search over 12!·5¹¹ or 5¹² arrangements cannot work, so the parity stage
  now estimates the rigid orbits' arrangements first and, past eight times its limit, returns
  `OutOfReach`, which the solver reports as *unavailable* ("this puzzle needs a stronger solver
  than commutators"), instead of failing after 10 to 40 s of search. The 3-cycle library is still
  built first (0.1 s to 24 s natively, the vertex-turning 8 the slowest). Tried and dropped:
  commutators `[x, y]` as building blocks of the second search, which found one more orbit on one
  size and made the build several times slower.

### Measurements

Native release build, three random-move scrambles each
(`cargo test --release -p twistforge-core --test polyhedra -- --include-ignored --nocapture`).

| Puzzle | Turns, mean | Turns, max | First solve | All three |
| --- | --- | --- | --- | --- |
| Skewb Diamond (face, 2) | 42 | 51 | 2 ms | 2 ms |
| FTO (face, 3) | 125 | 136 | 13 ms | 16 ms |
| Face-turning octahedron 4 | 196 | 202 | 0.17 s | 0.26 s |
| Face-turning octahedron 5 | 377 | 387 | 73 ms | 0.18 s |
| Face-turning octahedron 6 | 611 | 624 | 0.10 s | 0.12 s |
| Face-turning octahedron 7 | 844 | 856 | 0.16 s | 0.17 s |
| Face-turning octahedron 8 | 1 164 | 1 189 | 0.26 s | 0.27 s |
| Face-turning octahedron 9 | 1 469 | 1 510 | 0.44 s | 0.49 s |
| Face-turning octahedron 10 | 1 865 | 1 888 | 0.70 s | 0.86 s |
| Trajber's Octahedron (vertex, 3) | 123 | 147 | 31 ms | 36 ms |
| Vertex-turning octahedron 5 | 365 | 402 | 1 s | 3 s |
| Vertex-turning octahedron 7 | 742 | 781 | 8 s | 12 s |
| Vertex-turning octahedron 9 | 1 265 | 1 301 | 0.8 s | 5 s |

Before the staged parity stage, the face-turning octahedra from 4 layers took 2 to 43 s a solve.
The vertex-turning octahedra spend their time in the parity stage too: their vertex pieces show
their quarter turns and are searched together with every wing orbit's parity, one to a few
seconds a solve. Every other family's solutions are unchanged (the Megaminx's 564 turns mean, the
Petaminx's 4 195).

In the browser (the app's own pane, WASM): the FTO scrambled, solved in 107 moves and jumped
to "Solved in 107 moves"; Trajber's Octahedron and the face-turning icosahedra of 3 and 5 layers
drew as expected, and a key turned a 5-layer cap; the vertex-turning icosahedron scrambled and
Solve answered "Could not solve: … this puzzle needs a stronger solver than commutators". The
5-layer face-turning icosahedron's slivers (0.024 thick) make the view's bevels and gaps finer
on every piece, since the style follows the thinnest piece: its seams are hairlines.

Counting states takes under 0.2 s for every octahedron, 0.5 s for the 5-layer face-turning
icosahedron and 1.1 s for the 9-layer vertex-turning one.

### Still not done

- ~~Solving the icosahedra.~~ Done, [below](#solving-the-icosahedra-2026-11-07).
- Even vertex-turning octahedra (every piece one sticker) and the corner-turning octahedron with
  equal slabs (its face centres are points) are not offered.
- **Not verified:** a real phone, Docker Compose, CI.

## Solving the icosahedra (2026-11-07)

Every face-turning (2 … 5) and vertex-turning (2 … 9) icosahedron is now solved by the generic
solver and checked by look, with no code for either family: the new part,
`solve/commutator/relative.rs`, works from the compiled moves like the rest of the library.
`Solvers::solve` no longer reports them unavailable.

### What was missing

Measured per orbit with the existing library (the slice above): the orbits without a pure
3-cycle, and too big for the parity stage to place by search.

| Puzzle | Orbits | Without pure 3-cycles |
| --- | --- | --- |
| Face-turning 2 | 3 | all three: 20 face centres, 60 two-sticker pieces, 12 corners |
| Face-turning 3 | 5 | corners, 30 middle edges, one 60-centre orbit (the 20 face centres are carried by the frame and placed by the parity stage) |
| Face-turning 4 | 10 | corners, the 20 face centres, two 60-centre orbits, one wing orbit |
| Face-turning 5 | 14 | corners, the 30 middle edges, one 60-centre orbit |
| Vertex-turning 2 | 2 | both: 12 tips, 20 face centres |
| Vertex-turning odd | 3 … 18 | the 12 tips only |
| Vertex-turning 4, 6, 8 | 5, 10, 17 | the tips, the 20 face centres (4, 6) or a 60-centre orbit (8), one wing orbit |

The tips of the odd vertex-turning puzzles are not fixed in place, as the slice above assumed:
the middle slab holds the ten tips round its axis (a cut lies between `2/3` and `1` of the way
from a vertex to its neighbours, so the neighbours sit inside the slab) and moves them as a
rotation would. So they are carried by the frame, and their twist shows.

### Relative purity

An orbit's 3-cycles only have to leave alone the orbits solved *before* it; whatever they do to
the orbits solved after it is put right there. The orbits that have pure 3-cycles are solved last,
so the hard orbits only have to protect each other and the orbits the parity stage places. The
same overlap argument as for pure 3-cycles applies orbit by orbit: if the footprints of `A` and
`B` meet in one piece of orbit `o` and not at all in the orbits to protect, `[A, B]` is a 3-cycle
in `o` that leaves them alone, since moves keep each orbit to itself. Conjugates keep that
property, so the conjugation closure works unchanged. Every seed is commutator-shaped, so it keeps
the parity and twist sums the parity stage sets; each is still applied and checked before use.

- **First tier**: `A`, `B` among single-layer turns and their conjugates `x y x⁻¹` (`B` a single
  turn where the pairs pass the second search's limit), overlap counted per orbit. That gives
  every size but the two 2-layer puzzles an order, with seeds of 8 to 12 turns.
- **Second tier**, only where the first leaves no order: `A = Y = wᵐ`, a power of a short word
  (`x y` or `[x, y]`) whose exponent is a multiple of the word's order on each orbit to protect,
  so `Y` vanishes there (the power trick), and `[Y, z]` vanishes there too. On the 2-layer
  puzzles, whose every turn is half the puzzle, this gives seeds of 22 to 86 turns where the
  plain power trick (`[A, B]ᵐ`) needed 420.
- **The order** is chosen by branch and bound over the hard orbits: each needs seeds that leave
  alone every orbit before it, and the order with the least sum of orbit size times shortest seed
  wins. There are at most five hard orbits on any size offered, so every order is looked at.
- **Twist pairs** for orbits carried by the frame whose twist shows (the odd tips): the parity
  stage places their positions and gives them the solved twist sum (5¹² arrangements are
  otherwise far too many to search); commutators that twist two of them in place, found by the
  first tier and closed under conjugation, fix the rest. Pairs join only tips at the same
  distance (a rotation keeps distances), never opposite ones, so the tips are fixed leaves first
  along a breadth-first tree of the pairs, the root last by the sum.

The suggested twist macros with a linear solve over ℤ₅ were not needed: the tips move, so
commutators twist them in pairs. Only orbits that would otherwise make the parity stage give up
take part (more than eight times its limit of arrangements), so every other puzzle builds and
solves exactly as before: their libraries, parity stages and solutions are unchanged.

### Measurements

Native release build, three random-move scrambles each
(`cargo test --release -p twistforge-core --test polyhedra -- --include-ignored --nocapture`).
"First solve" includes building the library.

| Puzzle | Turns, mean | Turns, max | First solve | All three |
| --- | --- | --- | --- | --- |
| Face-turning icosahedron 2 | 1 740 | 1 822 | 0.30 s | 0.31 s |
| Face-turning icosahedron 3 | 1 181 | 1 275 | 0.51 s | 0.52 s |
| Face-turning icosahedron 4 | 3 199 | 3 216 | 3 s | 3 s |
| Face-turning icosahedron 5 | 4 141 | 4 188 | 4 s | 4 s |
| Vertex-turning icosahedron 2 | 356 | 397 | 0.22 s | 0.22 s |
| Vertex-turning icosahedron 3 | 501 | 550 | 0.33 s | 0.33 s |
| Vertex-turning icosahedron 4 | 1 280 | 1 307 | 0.93 s | 0.93 s |
| Vertex-turning icosahedron 5 | 1 472 | 1 530 | 0.79 s | 0.80 s |
| Vertex-turning icosahedron 6 | 2 691 | 2 759 | 8 s | 8 s |
| Vertex-turning icosahedron 7 | 2 828 | 2 901 | 3 s | 3 s |
| Vertex-turning icosahedron 8 | 4 381 | 4 399 | 48 s | 48 s |
| Vertex-turning icosahedron 9 | 4 627 | 4 651 | 7 s | 7 s |

The solutions are as long as the commutator solver's elsewhere for the same number of pieces
(the vertex-turning 3 has the Megaminx's pieces: 501 turns against 564; the 9 the Petaminx's:
4 627 against 4 195). The 2-layer face-turning puzzle is the odd one out: 92 pieces, 1 740 turns,
because its wings' seeds are second-tier (38 turns before conjugation). Of the vertex-turning
8's 48 s, 32 s are its library's first two searches, measured before this change too.

### Still not done

- Shorter solutions. No commutator solution is simplified yet (two turns of one layer in a row are
  not merged), on any puzzle; doing it would change every family's solutions, so it is a task of
  its own.
- **Not verified:** the icosahedra solved in the browser (WASM); the bigger ones' library builds
  take seconds there too.
