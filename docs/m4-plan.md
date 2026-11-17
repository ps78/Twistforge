# M4 plan — all families (so far: every Pyraminx and Megaminx, the octahedra and icosahedra, the shape-shifting cuboids and their solver, the owner's bandaged cube)

**Status: 2026-11-09, six slices built.** Milestone M4 of [design.md](design.md#milestones) is "all
families": cuboids, Pyraminx sizes, Megaminx sizes, bandaged cubes. The first slice (2026-11-06)
was the classic **Pyraminx** and the classic **Megaminx**, through the engine, both bridges, the
renderer and the solvers. The second ([below](#second-slice-every-size-2026-11-07)) is every size
of both: the **Pyraminx from 3 to 10 layers** and the **Megaminx, Gigaminx, Teraminx and
Petaminx** (3, 5, 7, 9). The third ([below](#third-slice-the-octahedra-and-icosahedra-2026-11-07))
adds the two Platonic solids that were missing, the **octahedron** and the **icosahedron**, each
turned about its faces and about its vertices; the octahedra are solved, and the icosahedra since
the same day ([below](#solving-the-icosahedra-2026-11-07)).
The fourth ([below](#fourth-slice-shape-shifting-cuboids-2026-11-08)) is the **shape-shifting
cuboids**, 2 to 10 cubes per side, played but not yet solved, and the cube-shaped cuboids with
squashed layers. The fifth ([below](#fifth-slice-bandaged-cubes-2026-11-09)), after a spike on how
to solve such puzzles, is the owner's **bandaged 3×3×3**, solved optimally. The sixth
([below](#sixth-slice-the-cuboid-solver-2026-11-09)) is the **cuboid solver**: the shape first,
then the colours, for 129 of the 165 cuboid sizes and the cube-shaped 3×3×5.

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
  (Since 2026-11-09 the fraction is `2j / (4k + 1)`: along an edge a corner and each wing take
  the same length and the middle edge piece half of it, as on the real puzzles. Same pieces; see
  decisions.md.)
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

## Fourth slice: shape-shifting cuboids (2026-11-08)

The owner asked for cuboids of x × y × z cubes, each side from 2 to 10, whose layers all turn by a
quarter: a 2×4 layer turned by a quarter stands 4 high where it lay 2 high, and the outline
changes. design.md had put that out of scope; [decisions.md](decisions.md) (2026-11-08) records the
change and the model.

### What the slice delivers

| Where | What |
| --- | --- |
| `engine/core/src/cuboid.rs` | The generator: a box of x × y × z unit cubes, the longest side spanning [-1, 1], the cube's three axes of order 4 and a cut between every two cubes, `jamming: true`. The cube's notation (`R U F`, `Rw`, `M E S`, `x y z`). |
| `engine/core/src/definition.rs` | `jamming`: whether a turn can jam (it need not be a symmetry of what it turns). False for every earlier family. |
| `engine/core/src/compile.rs` | For a shape-shifting definition: every cell is a piece, the ones inside without stickers; no orbits, no layer moves, the identity as the only rotation; and the pose data. |
| `engine/core/src/jam.rs` | Poses (the rotation group the axes' steps generate, with its composition table), each piece's reach along each axis in each pose, which pieces a turn moves or which piece blocks it, the solved check by look, and scrambles that only make turns that are possible. |
| `engine/core/src/protocol.rs` | `PuzzleSpec::Cuboid { size: [x, y, z] }`; the compiled puzzle's `jamming` (poses, composition, steps); `algorithm` answers with `poses`, takes `from` (the turns made before its moves) and names a blocked move; `countStates` and `solve` refuse a shape-shifting puzzle. |
| `ui/packages/runtime` | The state as poses, the same blocking rule from the cells' vertices, the layer a piece lies in now (`layerOf`), `isBlocked`. Tested against the WASM engine. |
| `ui/packages/render` | Drag and click use where a piece is now; a blocked drag or click moves nothing and tells the page; queued turns that are blocked are dropped; `firstBlocked` checks a sequence after what is queued. |
| `ui/apps/twistforge` | "Cuboid · shape-shifting" on the Play page with a size row per axis; typed moves, drags and clicks that are blocked are refused with a message; Scramble starts from solved; Solve is disabled with a tooltip. |
| `engine/core/tests/cuboids.rs` | The oracle and the geometry below. |

### The model

Every turn is a rotation about the centre, so a piece's place follows from its pose, the rotation
that took it from home: one of the 24 rotations of a cube. A turn of a block of layers turns every
piece that lies wholly inside the block, and is blocked while some piece lies across one of its
two cuts (its cell, in its pose, reaching past the cut on both sides). Nothing can overlap: the
block is rigid, and everything else lies outside its slab. A whole-puzzle rotation is never
blocked, and a turn just made can always be turned back.

**And no turn may leave pieces hanging free** (added after the owner scrambled a 2×2×6 into
pieces floating in the air). On a cuboid of one parity nothing ever lies across a cut, but a
block that holds only part of a layer's section (one half of a shape-shifted 2×2×6's front
layer, say) swings round the centre axis, and can come to rest touching nothing. So after every
turn the pieces must still make one thing, joined face to face (`Jamming::holds_together`: every
piece laid on a grid fine enough for all of them in every pose, neighbouring cells of different
pieces joined, one group left). Every state a turn reaches holds together, so a turn whose pieces
fill exactly the cells they filled before (a half turn, a square layer's quarter turn) needs no
check; the scramble draws a candidate first and checks only that one, so it stays as fast as
before. Random turns on a 2×2×6 do try to fall apart; every such turn is refused, and scrambles
of five cuboids hold together after every move (`tests/cuboids.rs`).

**And no turn may turn an inside face outward** (the owner, from their 4×4×6 scrambled by hand:
"The interior black faces only show when individual pieces protrude from a face", never on an
outer face; the app's scramble showed them there). A 2×2×4 and a 4×4×6 are a 4×4×4 and a 6×6×6
with parts removed, so every pose stays inside the smallest cube round the puzzle, and the faces
that were inside may show only on a piece on that cube's surface, facing across its way out (the
side of a piece sticking out), never along it (its top, or its foot) and never on a piece inside
(`Jamming::shows_inside`, on the same grid as holding together). It is checked after every turn,
since a turn into the same cells can still bring a bare face round. What follows from it:

- The owner's kind shape-shifts: short sides two shorter than the long one (2×2×4, 3×3×5,
  4×4×6) turn their long sides by a quarter, since the layer that stands up only bares the sides
  of the pieces that then stick out.
- Longer towers keep their shape, as real ones do: a quarter turn of a 2×2×6's, 2×2×10's or
  3×3×7's long side would bare the inner face of the layer beside it, so those sides turn by
  halves. That also ends the loose shapes a scrambled 2×2×10 made, and the hidden column of a
  3×3×7 can no longer come out.
- After `R` on a 4×4×6, the front layer misses a column, and no amount turns it: the gap would
  move and bare a face of the core. After `U` on a 2×2×4, `F` is blocked the same way.
- The scramble draws only turns that pass every rule; a 10×10×9 scramble takes 0.18 s (it was
  0.10 s).
- A test checks it apart from the engine, from the pieces' centres, after every move of
  scrambles and random turns of seven cuboids; with the rule switched off, it fails on the first
  4×4×6 scramble.

**But pieces held only through a block ride along with it** (2026-11-09, the owner, from their
2×2×4: the plane behind `F` turns, and the one cube left in `F` turns with it). Turning that plane
alone would leave the cube's bare foot showing, so it was refused; in the hand the cube has nothing
else to hold it. `PoseState::make` makes a turn refused for an inside face or for leaving pieces
hanging free with its block widened to the end of the axis, on whichever side lets it pass, short
of the whole axis (which would only turn the puzzle over), and only when exactly one side does.
The move is recorded as made (`R U 2F` comes back as `R U Fw`), so undo and the move list say
what happened. Over every state within five single-layer turns of solved on a 2×2×4 (four on a
3×3×5, three on a 4×4×6), every inner layer refused for an inside face was made this way, always
on exactly one side; over 100 000 random turns on five cuboids, both sides never passed. Scrambles
keep the strict `PoseState::turn`, since a wide block is a scramble turn of its own. The Play
page's runtime mirrors it (`makeTurn`): a drag carries the pieces from the start and commits the
wider turn.

The geometry decides the rest, with no special cases:

- **Sides of one parity never block.** When all three sides are even, every piece's centre has
  half-integer coordinates (in cubes), which every rotation about the centre keeps, and the cuts
  lie at whole numbers; all odd is the same the other way round. A 2×2×4 or a 3×5×9 changes shape
  freely.
- **A layer whose sides differ in parity comes out half a cube off the grid.** A quarter turn of a
  2×3×4's `R` (a 3×4 layer) blocks every turn of `U`, `D`, `F`, `B`, `E`, `S` until `R` (or `L`,
  making a whole-puzzle `x`) turns it back. Such a quarter turn therefore reaches nothing a half
  turn does not; the scramble avoids it (below).
- **A layer off the puzzle's centre turns about the centre, not its own middle.** After `U` on a
  2×3×4, the front layer is 2 wide and 2 high, centred half a cube below the middle; `F'` carries
  it half a cube sideways, and `R` is blocked. A hand on a real puzzle would feel the same jam.
- **The inside is solid.** A 3×3×5 has three pieces inside, a 10×10×9 has 512. They can lie
  across a cut, and a 3×3×7's middle slice turned by a quarter brings two of them to the surface.

### The oracle

There is no group order to compare with. Instead:

- **The cube.** A cuboid with three equal sides never changes shape, so after the same random
  turns (any block of layers, any amount) it must show, sticker for sticker, what the compiled cube
  shows, and agree with it on "solved": 20 rounds of 30 turns each for 2 to 6.
- **Counts.** x·y·z pieces, (x − 2)(y − 2)(z − 2) of them inside, 2(xy + yz + zx) stickers, 24
  poses, for every x and y from 2 to 10 with four values of z.
- **Geometry by hand.** The blocks after a 2×3×4's `R` (above); no blocking at all with sides of
  one parity, over 300 random turns of four puzzles; half turns and square quarter turns never
  block and keep every piece inside the cuboid's outline; a sequence and its inverse give back
  exactly the solved poses; `x`, `y`, `z`, `R L'` and `U D' E'` look solved on a 2×3×4, and so
  does a 3×3×5 with its F centre (on the square face) spun in place, while two corners swapped by
  the same half turn do not; after `U F'` or `U F` on a 2×3×4, `R` is blocked, after `U F2` not.
- **The runtime against the engine.** Random turns on four cuboids, each kept only if the
  TypeScript runtime says it is not blocked: the engine refuses the ones refused, accepts the rest,
  and reaches the same poses.

### Scrambles

Random turns, drawn evenly from the blocks (up to half the layers, from either end) and amounts
that are not blocked, no axis twice in a row. The first version drew any turn that was possible,
and a 10×10×9 scramble turned only `U`/`D` blocks for all its 160 moves: its first move was a
quarter turn of a 10×9 layer, which locked the other two axes. Now a turn is drawn only if every
other axis can still turn after it (falling back to any possible turn, then to another block of
the same axis, if there is none). So on a 2×3×4 the 2×4 layers shape-shift with quarter turns and
the others turn by halves; on a 10×10×9 the square 10×10 layers turn by quarters, the others by
halves. The length is the cube's for the longest side, at least 25.

### Measurements

Native release build on the development machine (`cargo bench -p twistforge-core -- cuboids`).

| | 2×3×4 | 10×10×9 |
| --- | --- | --- |
| compile | 0.49 ms | 19 ms |
| apply 6 turns | 31 µs | 0.86 ms |
| solved check (scrambled) | 0.9 µs | 1.0 µs |
| scramble | 1.4 ms (40 moves) | 177 ms (160 moves) |

(Measured again after the holding-together check: compiling now also lays out its grid, and a
turn that changes which cells are filled checks the whole puzzle. The first 10×10×9 scramble with
the check took 3 s, checking every candidate; drawing first brought it back.)

In the browser (the app's own pane): the 10×10×9 draws 900 pieces in 370 000 triangles at about
4 ms a frame; scrambling, typed moves, a blocked drag, a whole-puzzle `x` counting as solved, and
the cube unchanged were checked by hand.

### Still not done

- **No solver.** Plan: restore the outline by search, then solve with half turns and square
  quarter turns, which form a group the commutator solver handles. Open: whether every reachable
  state can be brought into that group, since shape-shifting can leave a sticker facing inwards.
- **Renamed after the owner's answer** (same day): the mechanism was called `shape_shifting` and
  is now `jamming` (`jam.rs`, the wire's `jamming`), since the cube-shaped cuboids use it without
  shifting shape.
- **Cube-shaped cuboids with squashed layers** (a 3×3×9 whose nine thin layers fill a cube's
  height, like WitEden's; a 3×3×5 whose two outer layers on each side are squashed into one
  regular layer). The owner confirmed how the real ones behave: they never change shape, every
  quarter turn of a regular layer is always possible, and the thin slices are blocked once the
  puzzle is scrambled. The jamming model gives exactly that with no change, only uneven cuts on
  one axis of the 3×3×3: `tests/cuboids.rs` turns the regular layers 400 times at random on both
  and never blocks, and after `R` on the 3×3×9 blocks `U`, `2U`, `Uw`, `4Uw`, `D` and `E` but not
  `3Uw`, `6Uw`, `F`, `M` or `y`. **Built the same day**, see
  [below](#the-cube-shaped-cuboids-2026-11-08).
- The 512 hidden pieces of a 10×10×9 are drawn although most can never show; drawing only the
  ones that can would save about half the triangles.
- **Not verified:** a real phone, the Compose smoke test, CI.

### The cube-shaped cuboids (2026-11-08)

Three models in a 3×3×3's outline, the thin layers running from `U` (white) to `D` (yellow), all on
the Play page under "Cuboid · cube-shaped":

| Model | Layers U to D | Pieces (hidden) | Stickers |
| --- | --- | --- | --- |
| **3×3×9** | nine equal thin layers | 81 (7) | 126 |
| **3×3×9 II** (WitEden's, the owner's) | the same, but the white and yellow centres are each three upright strips, a third of a cube wide and a whole cube deep, like the side centres; the other eight stickers of those faces are whole | 81 (3) | 130 |
| **3×3×5** (C4U's, the owner's) | a regular middle layer; the top and bottom thirds cut once each; standard top and bottom faces | 45 (3) | 78 |

Two generalisations, neither about these puzzles in particular:

- **Regions.** A definition can name parts of the solid that the turning cuts leave whole and
  that its own planes cut instead (`definition.rs`, `Region`). The II's white centre is the top
  third's centre column, cut by two planes across x into three strips. The jamming compile path
  now builds every cell from its bounding planes, so a region's pieces are cells like any other.
  This is also the first step towards building any such cube in the app: turning cuts per axis,
  plus regions.
- **Columns round the axis do not block** (`jam.rs`, `a_column`). The II's strips are as tall as
  three thin layers, so they lie across the cuts of `U`, `2U` and `Uw`; on the real puzzle those
  layers turn round them, as a cube's layer turns round its centre. So when the pieces lying across
  a turn's cuts make, seen along the axis, an outline the turn carries onto itself, and nothing the
  turn moves overlaps it, they stay and the rest turns. Pieces anywhere else across a cut still
  block. Outlines are measured along the two axes square to the turning one, which exists for
  every cuboid; a puzzle without them has no columns. The runtime mirrors the rule.

Behaviour, as the owner describes the real puzzles and the tests check: the regular layers (the
sides, and the thin layers a third of the cube at a time, `3Uw`, `Uw` on the 3×3×5) always turn
and never change the outline (400 random turns on each model); a quarter turn of a side stands its
thin slices upright and blocks every thin turn that cuts a third apart; on the II the thin top
layers turn round the strips at solved, the strips staying put, and are blocked after `R` or `M`.
Scrambles keep to turns that leave every axis free, so they are mostly regular turns.

In the browser: the II shows its white centre as three strips, turns `U` at solved, refuses `U`
after `R` with the message and turns `3Uw`; the 3×3×5 scrambles with upright thin pieces showing.
The 3×3×9 draws 81 pieces in 68 000 triangles at under 4 ms a frame.

Open: which way the strips of the yellow centre run relative to the white one's on the real II
(both are built across x, that is parallel to each other); a different choice changes which
states are reachable, not how the puzzle turns.

## Spike: the shape graph (2026-11-09)

The question: can one solver handle the shape-shifting cuboids and bandaged cubes, which are not
groups, by reusing what the group puzzles have (Schreier–Sims, the commutator solver)? The idea:

- **Legality depends only on the shape.** Every rule in `jam.rs` (a piece across a cut, the
  column exception, pieces left hanging free, inside faces turned outward, widened turns) and
  bandaging (a turn may not split a fused group) reads where pieces are, which faces carry
  stickers and which pieces are fused, never their colours. So a state splits into **shape ×
  colouring**.
- **The shape graph S**: a node per shape (identity-free: which kind of piece is where), an edge
  per legal turn. Restoring the shape is a search in S, which is far smaller than the puzzle.
- **G\***: at the home shape, any turn sequence that leaves it and comes back acts as a fixed
  permutation of the home stickers, since every turn on the way treats a piece by where it is.
  These loops form a group, and by Schreier's lemma the loops closed by the edges outside a
  spanning tree of S generate all of it. Schreier–Sims on G\* gives a count (an oracle again)
  and a membership test, and the commutator solver could take the loops as its moves.
- **Then every state is counted**: each node of S holds exactly |G\*| states, so the puzzle has
  |S| × |G\*| of them.

The spike is `engine/core/examples/shape_graph.rs` (outside the engine's API; nothing in the
engine changed). It searches S breadth-first on every core, computes each loop's permutation
without replaying paths (the loop's end state against its node's representative, piece by
piece), keeps a loop as a generator only if the chain so far does not contain it, checks the
claim on random states (their legal turns and next shapes must be those of their node's
representative), and can count every state outright to compare with |S| × |G\*|.

```bash
cargo run --release -p twistforge-core --example shape_graph -- cube
cargo run --release -p twistforge-core --example shape_graph -- cuboid 2 2 4 --cap 3000000 --full 20000000
cargo run --release -p twistforge-core --example shape_graph -- bandaged [--list] [--only 0] [--full 40000000]
```

Turns searched: every block of layers short of a whole axis, by every amount, so S is in a fixed
frame (a home shape turned over is a node of its own; "up to rotation" counts them once).
Bandages are applied outside the engine: the 3×3×3 is compiled with `jamming` set (every cell a
piece) and a turn that moves part of a fused group is refused. That handles any group, including
the owner's edge fused to its two centres, an L that the definition's convex `regions` cannot
describe.

### The owner's bandaged 3×3×3

The owner's cube: the `UFR` corner free, one edge fused with its two centres, every other visible
piece fused to exactly one neighbour, and at home exactly `U`, `F` and `R` turn (no slice).
Trying every such fusing: 1 980 have the corner, the triple and the pairs; **48** of them turn
exactly `U`, `F`, `R` at home (and the rest of the puzzle beyond each, the same motion). Up to the
three turns about the free corner that is **16**, in 8 mirror pairs (`--list` prints them). By
hand the same follows: `UFL+UF`, `UBR+UR` and `DFR+FR` are forced; `UBL`, `DFL` and `DBR` each pair
with one of their two edges inside a free face, and the other edge with that face's centre; the
triple is one of `DL`, `DB`, `BL` with its two centres, and `DBL` pairs with one of the two edges
left.

The owner's is **[6]**: `BL+L+B BR+R DB+D DBL+DL DBR+DR DF+F DFL+FL DFR+FR UBL+UB UBR+UR
UFL+UF UL+U`, with `UFR` free (the edge `BL` fused with the `L` and `B` centres).

All 16 measure the same:

| | |
| --- | --- |
| S | 10 560 nodes in a fixed frame, **440 up to rotation**; the home shape in 24 orientations; depth 10 to 14 from home (in turns of any block); 0.2–2 s |
| G\* | order **2 520 = 7!/2**: the seven corner+edge blocks, the only units alike, in even permutations; 2 to 4 generators from 61–94 distinct loops; under 1 s |
| States | 26 611 200 labelled, so **1 108 800 up to turning the whole cube** |
| Claim | 0 of 2 000 random states disagree with their node, for each of the 16 |

So the owner's cube is a small puzzle: a complete distance table of 1.1 M states (up to rotation)
gives optimal solutions outright, and the two-phase route (shape, then a 7-block permutation) is
not even needed for it.

### Cross-checks

- **3×3×3 (no bandages, as a jamming puzzle):** S is one node, G\* has order
  1 038 048 078 587 756 544 000 = 24 × 43 252 003 274 489 856 000 (the cube's order times its 24
  orientations, since slices move the centres). The claim holds on 2 000 random states.
- **2×2×3:** S has 7 nodes (2 up to rotation), G\* order 1 935 360, |S| × |G\*| = 13 547 520, and
  **counting every state outright gives 13 547 520** (158 s).
- **The owner's kind of bandaged 3×3×3, fusing [0]:** counting every state outright gives
  **26 611 200 = 10 560 × 2 520** (437 s).

### The shape-shifting cuboids

Searched in a fixed frame; "≥" where the search stopped at its cap (checked after each
breadth-first level, so it overshoots).

| Cuboid | S (fixed frame) | S up to rotation | G\* order | \|S\| × \|G\*\| | S search |
| --- | --- | --- | --- | --- | --- |
| 2×2×3 | 7 | 2 | 1 935 360 | 13 547 520 (counted outright too) | 1 ms |
| 2×2×4 | 2 187 | 102 | 1 625 702 400 | 3 555 411 148 800 | 74 ms |
| 2×3×4 | 156 | 23 | 191 102 976 | 29 812 064 256 | 19 ms |
| 3×3×4 | 15 | 3 | 5 285 816 586 731 520 000 | 79 287 248 800 972 800 000 | 4 ms |
| 2×2×5 | 1 | 1 | 78 033 715 200 | 78 033 715 200 | < 1 ms |
| 2×2×6 | 1 | 1 | 65 548 320 768 000 | 65 548 320 768 000 | < 1 ms |
| 3×3×5 | ≥ 55 640 (level 4 alone 52 152) | ≥ 2 488 | – | – | 0.6 s to the cap |
| 3×4×5 | ≥ 251 530 (level 6 alone 216 938) | ≥ 31 724 | – | – | 11 s to the cap |
| 4×4×6 | ≥ 930 994 (level 4 alone 904 946) | ≥ 48 779 | – | – | 14 s to the cap |

The claim held wherever S was complete (0 of 2 000 random states disagreeing, every puzzle), and
no loop failed to match its node's representative piece by piece. The towers that keep their
shape (2×2×5, 2×2×6) have a single shape, so G\* is simply their group of legal turns.

What it means for a solver:

- **Small S (the owner's bandaged cube, 2×2×3 to 3×3×4):** a complete distance table over S, and
  G\* from every loop: exact counts, and phase 2 by the commutator solver on the loops (or, for a
  state space as small as the owner's cube, one optimal table over everything).
- **Large S (3×3×5, 3×4×5, 4×4×6, growing 10–30 times a level):** no complete table. Phase 1
  needs a heuristic search (IDA\* with an admissible estimate, such as each layer's shape on its
  own), and G\* has to come from loops found by a bounded search, extended until a membership test
  accepts every state phase 1 delivers. Neither is measured yet.
- Larger cuboids were not tried; the 10×10×9 is out of reach of anything complete.

### Still not done

- Fused groups of cells in the engine (the definition's convex `regions` cannot hold the L).
- The solver itself: phase 1 over S, phase 2 over G\*, behind the check by look.
- Phase 1 for the large cuboids (a heuristic), and how many loops G\* needs there.

## Fifth slice: bandaged cubes (2026-11-09)

The owner's bandaged 3×3×3, fusing [6] of the spike: the `UFR` corner free, the `BL` edge fused
with the `L` and `B` centres, every other visible piece fused to one neighbour, so that at home
only `U`, `F` and `R` turn. Played and solved optimally. The decisions and why are in
[decisions.md](decisions.md) (2026-11-09).

### What the slice delivers

| Where | What |
| --- | --- |
| `engine/core/src/definition.rs`, `compile.rs` | `bandages`: groups of cells fused together, each named by a point inside each cell, on a jamming definition. The compiler finds each point's piece and refuses a point on a cut or in no piece, a piece fused twice, a group of one, and bandages on a definition that does not jam. |
| `engine/core/src/jam.rs` | `Jamming::bandages`; a turn that would move part of a group is blocked (`Why::Fused`), and `make` never widens past one. Scrambles may turn every single layer (`ScrambleBlocks::EveryLayer`), and back out of dead ends: a move after which only its own block can turn is taken back and another tried, remembered per state, up to `MAX_BACKTRACKS`. |
| `engine/core/src/bandaged.rs` | The generator: the 3×3×3 with `jamming` set and groups written by face letters (`BL+L+B`); the owner's cube as `BandagedModel::OneFreeCorner`. |
| `engine/core/src/solve/poses.rs`, `solve/mod.rs` | The distance-table solver for small jamming puzzles (`PoseTable`, `Solvers::solve_poses`). |
| `engine/core/src/protocol.rs` | `{"family": "bandaged", "model": "one-free-corner"}`; the compiled puzzle's `jamming.bandages`; `solve` on a jamming puzzle, named turn by turn. |
| `ui/packages/runtime/src/state.ts` | The fused rule mirrored (`splitsGroup`). |
| `ui/packages/render/src/mesh.ts`, `view.ts` | `fusedBridge`: a cell across the gap between fused neighbours, so a group looks like one block with joined stickers. |
| `ui/apps/twistforge/src/play/` | The tenth icon, the model button, Solve enabled for bandaged cubes, a hint, the blocked message. |

### The solver

A breadth-first search from solved over every state, each stored once: by look (the colour at
each place a sticker can be, and where the pieces without stickers lie) and up to a turn of the
whole puzzle, the state first turned by the frame symmetry that gives a reference piece the least
pose. Which turns a state allows is asked of the full rules once per *shape* and reused for every
state of that shape; what a turn moves is a table per move, piece and pose. Moves are every block
short of a whole axis by every amount, except that where turning the whole axis is a frame
symmetry, of a block and the rest of the axis beyond it only the smaller is kept (`R`, not
`Lw'`). A solution steps from the state, with the full rules, to any neighbour one closer,
outer layers tried first, and is replayed and checked by look before it is returned.

### Measurements

| | |
| --- | --- |
| States in the owner's table | 1 108 800, the spike's count (`tests/bandaged.rs`) |
| Building it, native release | 12.9 s first; 2.9 s after dropping duplicate blocks, a cheaper hash, and a table of what each move turns |
| Building it, in the browser | about 3 s (917 504 states at 2.4 s), once per solver worker |
| A random 25-move scramble | solved in 14 moves in the browser, marked optimal; 10 seeded scrambles in the tests, each solved in no more moves than the scramble |

### Still not done

- More bandaged models, and building one in the app (the definition takes any groups).
- Merging the renderer's per-cell meshes of a group into one, rather than bridging them.
- A solver for jamming puzzles too big for a table (the cuboids): the spike's plan.

## Sixth slice: the cuboid solver (2026-11-09)

The owner asked, once the bandaged cube's solver had landed on `main`, for the solver to be
extended to the cuboids. Built on the spike's plan: the shape first, then the colours. The
decisions and why are in [decisions.md](decisions.md) (2026-11-09, "The cuboid solver").

### What the slice delivers

| Where | What |
| --- | --- |
| `engine/core/src/solve/poses.rs` | `Model`, what both jamming solvers share: the moves (`Blocks::UpToRotation` for the table, `Blocks::FixedFrame` for the shape solver: every single layer and every block from an end), the frame symmetries, each piece's placement in each pose, a state's shape, which moves the full rules allow, and a move made cheaply once it is allowed. The pose table keeps its behaviour (the owner's cube still has 1 108 800 states). |
| `engine/core/src/solve/shapes.rs` | `ShapeSolver`: the table of shapes round home, the loops, H as a compiled puzzle (`HomeGroup`), phase 1 (`restore`) and phase 2 (`solve_colours`); `merge_turns`. |
| `engine/core/src/solve/words.rs` | `Words`: Minkwitz's word tables over a stabiliser chain, a solver for any group given by generators with move sequences. |
| `engine/core/src/group.rs` | `StabiliserChain::levels`: each level's base point and orbit, which the word tables are filled against. |
| `engine/core/src/solve/mod.rs` | `Method::Shape`; `solve_poses` takes the table where it fits (bandaged puzzles, and a cuboid whose shapes are all known and whose states fit) and the shape solver otherwise, and checks both by look. |
| `engine/core/src/protocol.rs`, `ui/packages/engine/src/protocol.ts`, `job.ts` | The method `shape` ("shape first, then colours"). |
| `ui/apps/twistforge/src/play/PlayPage.tsx` | Solve offered for every puzzle; the hints say what the cuboid solver does and where it cannot yet. |
| `engine/core/tests/cuboid_solver.rs` | The oracle and the solves below. |
| `engine/core/examples/solve_cuboids.rs` | The measurements below. |

### The solver

**Phase 1, the shape.** A breadth-first search from home over shapes, in a fixed frame, kept in
whole levels up to 6 000 shapes, gives every shape near home its exact distance; a solution walks
down it. A shape outside it is walked in by a descent, led by an estimate: over the pieces, how
many moves each would need alone, nothing blocking, to reach a placement some piece has at home (a
breadth-first search over placements, done once). Each step takes the single move that lowers the
estimate most; where none does, a commutator `A B A⁻¹ B⁻¹` or conjugate `A B A⁻¹` of two moves;
where neither does, a best-first search of up to 4 000 shapes for anything lower. Why commutators:
a 3×3×5 is a 5×5×5's inner 3×3×3 and its F and B centres, and the pieces that stray behave like a
big cube's centres, which a single move cannot place without displacing others. The estimate does
not see every dead end (three corners sticking out and three edges with a sticker turned inward,
on a 3×3×5, needs more than any of these), so a failed descent is started again with a random
improving move at each step instead of the best, up to 16 descents and 150 000 shapes looked at
(fewer on puzzles of more than 64 pieces).

**Phase 2, the colours.** At the home shape a state is a permutation of the home stickers, and
every loop (a move sequence that leaves the home shape and comes back) is a fixed permutation, so
the colourings phase 1 can bring home form a group G\*. Its subgroup H, the moves that keep the
shape (half turns, and quarter turns of square layers), is compiled as an ordinary puzzle: the
same faces, axes and cuts, each axis turning by the step that keeps the shape. Each of its layer
moves is checked against the jamming puzzle's turn of that layer, sticker for sticker, before it
is used. The group solvers then apply as they are: a cuboid with equal sides is the cube, so it
gets two-phase or the staged solver; every other gets commutators. A colouring outside H is first
moved into it by a short product of loops (breadth-first over products, membership by
Schreier–Sims). Where that fails, or the commutator solver cannot finish (the half-turn groups of
a 2×3×4 or 3×4×5 have orbits of four with no pure 3-cycle and too many arrangements for its parity
stage), the word tables solve in G\* directly.

**The loops.** Breadth-first over shapes from home, every edge outside the search tree closes one
(the spike's Schreier generators); where the search reaches every shape all of them are looked at,
so G\* is exact. Where it cannot, random walks out past the table and phase 1 back home close the
long loops that colourings brought home from far shapes need: a 3×3×5's G\* is 16 × |H|, of which
the edges round home found only 2 ×. A walk that phase 1 cannot bring home counts as one that
added nothing, so the walks stop early on a puzzle phase 1 cannot handle.

### The oracle

- **The spike's group orders.** Where every shape is known, the loops generate exactly the G\*
  the spike measured: 1 935 360 (2×2×3), 1 625 702 400 (2×2×4), 191 102 976 (2×3×4),
  5 285 816 586 731 520 000 (3×3×4), 78 033 715 200 (2×2×5), 65 548 320 768 000 (2×2×6).
- **H is the cube where it must be.** A 3×3×3 cuboid's H has order 24 × 43 252 003 274 489 856 000
  (the cube's, times the 24 orientations slices make); a 2×3×4 turns every axis by halves, a
  2×2×4 its square layers by quarters.
- **Every solution solves**, replayed move by move with the full rules (`tests/cuboid_solver.rs`),
  on top of the solver's own check; through the protocol too, as a scramble and its solution
  played back by `algorithm`.
- **The word tables** solve 50 random elements of a group with two linked orbits, and refuse an
  element outside it (`words.rs`).

### Measurements

Native release build on the development machine, two seeded scrambles per size
(`examples/solve_cuboids.rs`); the first solve of a size includes building its tables.

| Puzzle | Shapes round home | \|G\*\| / \|H\| | Build | Moves, two scrambles | Route |
| --- | --- | --- | --- | --- | --- |
| 2×2×3 | 7 (all) | 1 | the table: 5–8 s | 9, 9 | optimal table |
| 2×2×4 | 2 187 (all) | 1 | 1.0 s | 45, 48 | H, commutators |
| 2×3×4 | 156 (all) | 72 | 0.1–0.2 s | 84, 129 | word tables |
| 3×3×3 | 1 | 1 | 3 ms | 21, 20 | H is the cube: two-phase |
| 4×4×4 | 1 | 1 | 10 ms | 172, 176 | H is the cube: staged |
| 3×3×5 | 3 488 | 16 | 7–11 s | 163, 118 | loops into H, commutators |
| 2×4×6 | 4 228 | 1 632 960 | 4.5–6.5 s | 473, 425 | |
| 3×3×5 cube-shaped | 3 488 | 32 | 10–17 s | 541, 416 | |
| 6×6×6 | 1 | 1 | 60 ms | 460, 453 | staged |
| 8×8×9 | 511 (all) | 32.8 | 13–27 s | 3 451, 969 | word tables, H |
| 10×10×10 | 1 | 1 | 1 s | 1 426, 1 478 | staged |

In the browser (the app's own pane, WASM, while the machine ran the sweep): a scrambled 2×2×4
solved in 71 moves, the 3×3×5 in 582 moves after 19 s (its first solve, tables included), each
played back to solved, no console errors.

**Coverage**: every shape-shifting cuboid size with x ≤ y ≤ z from 2 to 10 (165), two seeded scrambles
each, three minutes each at most, natively with six at a time. **129 solve both**, one (3×4×6)
one of the two. The other 35 are, but for one, the cuboids with two sides two apart and of one
parity that shift shape freely, from 3×4×5 and 4×4×6 up: 3×4×5, 2×5×7, 2×6×8, 2×7×9, 2×8×10,
3×5×7, 3×6×8, 3×7×9, 3×8×10, 4×4×6, 4×5×6, 4×5×7, 4×6×6, 4×6×8, 4×7×9, 4×8×10, 5×5×7, 5×6×7,
5×6×8, 5×7×7, 5×7×9, 5×8×10, 6×6×8, 6×7×8, 6×7×9, 6×8×8, 6×8×10, 7×7×9, 7×8×9, 7×8×10, 7×9×9,
8×8×10, 8×9×10, 8×10×10: phase 1 gives up, after up to a minute and a half (their tables take
up to two minutes to build, too). The one more is 9×10×10, whose H the commutator solver cannot
finish (a twist it cannot pair) and whose group is too big for the word tables. The smaller ones
of the free kind are solved: 2×2×4, 2×4×4, 2×3×5, 3×3×5, 3×5×5, 2×4×6. Of the cube-shaped
cuboids, the 3×3×5 is solved, the 3×3×9 and 3×3×9 II not (phase 1, as above; the II's centre
strips are regions, so its H cannot be compiled either).

### Still not done

- **Phase 1 for the cuboids with two sides two apart and of one parity** (done in the
  [seventh slice](#seventh-slice-the-free-turns-2026-11-10), as were the 3×3×9s): the 34 cuboids with two sides two apart and of one parity, from 3×4×5 and 4×4×6 up (the owner's
4×4×6 among them). The descent
  ends in dead ends its estimate cannot see, sixteen times over. A larger table round home (with
  frame symmetries, a level or two more), conjugated commutators, or a better estimate (a pattern
  database over the pieces that stray) are the candidates; the cost of checking which moves are
  allowed (about 10 µs a move on a 3×3×5) is what bounds every one of them.
- **The 3×3×9 and 3×3×9 II**: the same, phase 1 does not bring their thin slices back.
- **Lengths**: hundreds of moves on the bigger cuboids, mostly from the commutator solver on H;
  the word tables' solutions are longer still. The loops products that move a colouring into H
  are long too (a random walk and its way back).
- **Time**: building a free shape-shifter's tables takes seconds (a 3×3×5 7–11 s natively, its
  first solve 19 s in the browser), once per solver worker; the sizes that are not solved take up
  to two minutes to say so natively, longer in the browser (the job can be cancelled).
- **Not verified**: a real phone, the Compose smoke test, CI.

## Seventh slice: the free turns (2026-11-10)

The owner: the solver cannot solve the 4×4×6 nor WitEden's 3×3×9 II, both of which people solve
by hand; is there one algorithm for the whole class? There is. The decisions and why are in
[decisions.md](decisions.md) (2026-11-10, "Phase 1 by the free turns").

### The idea, measured

Phase 1 of the sixth slice treats the shapes as a graph and walks it by an estimate, which ends
in dead ends on the bigger cuboids. But the shapes are not just any graph. On every jamming
puzzle here some turns are possible in *every* state (**free turns**). Turns that always work
compose like an ordinary puzzle's, so they form a group. And every other possible turn either
leaves the shape alone or leads to a shape a free turn also leads to. So every shape the puzzle
reaches is the home shape moved by the free turns, and bringing it home is an ordinary group
puzzle with its pieces coloured by kind: no dead ends, and the engine already solves those.

The spike is `engine/core/examples/free_turns.rs` (outside the engine's API). It walks a puzzle
at random by any possible turn of any block of layers (20 walks of 60 turns), tries every turn
at every state, calls a turn free if no state refused it, and sorts every other turn, where it
was possible, by the shape it leads to.

```bash
cargo run --release -p twistforge-core --example free_turns -- 4 4 6 3 5 7 n9ii
```

```bash
WALKS=10 LENGTH=40 cargo run --release -p twistforge-core --example free_turns -- --open 3 4 5
```

| Puzzle | Free turns | They are the turns of | Other possible turns: shape unchanged / as one free turn / as two / none of these |
| --- | --- | --- | --- |
| 2×2×4 | 18 of 39 | a 2×2×2 (each cap with the layer under it) | 1 485 / 1 244 / 92 / 0 (813 not looked at two deep) |
| 3×3×5 | 45 of 72 | a 3×3×3 | 491 / 729 / 87 / 0 (203 not looked at two deep) |
| 4×4×6 | 81 of 114 | a 4×4×4 | 147 / 243 / 94 / 0 |
| 5×5×7 | 126 of 165 | a 5×5×5 | 162 / 62 / 15 / 0 |
| 3×5×7 | 43 of 138 | quarter turns of the 5×7 sides, half turns of the rest, caps fused | 122 / 175 / 0 / **10** |
| 3×3×9 | 45 of 162 | the 3×3×3 its thirds make | 2 548 / 0 / 0 / 0 |
| 3×3×9 II | 45 of 162 | the same | 2 751 / 32 / 0 / 0 |
| 3×3×5 cube-shaped | 45 of 72 | the same | 699 / 0 / 0 / 0 |
| 2×3×4 (`--open`) | 19 of 48 | quarter turns of the 2×4 layers, half turns of the rest | 121 / 14 / 0 / 0 |
| 3×4×5 (`--open`) | 37 of 84 | quarter turns of the 3×5 layers, half turns of the rest | 57 / 30 / 0 / 0 |
| 4×5×6 (`--open`) | 60 of 129 | quarter turns of the 4×6 layers, half turns of the rest | 88 / 0 / 0 / 0 |
| 2×4×6 | 20 of 93 | half turns only | 891 / 300 / 0 / **160** (4 436 not looked at two deep) |

What the table says:

- **A cap turns freely only with the layer under it.** The free turns of an N×N×(N+2) are those
  of the N×N×N inside it, the caps riding along. Seen that way a 2×2×4's 2 187 shapes are the
  3⁷ ways its eight inner cubes can be twisted, and a 4×4×6 comes home by solving a 4×4×4 whose
  top and bottom are one colour and whose four sides are another: what a person does with "a
  6×6×6 with parts removed".
- **The 3×3×9s are a 3×3×3 of stacks.** Their sides and thirds always turn; a thin layer turns
  only while its third's stacks stand upright, and then it changes no shape.
- **Sides of both parities** have free turns only among the states a scramble keeps to
  (`--open`: nothing across a cut). With the jammed states in, no turn is free.
- **Two exceptions.** A 2×4×6 has two kinds of states, its thin side along one axis or along
  another; quarter turns of the 4×6 sides are possible in one kind and those of the 2×6 sides
  in the other, and the turns free in both are the shape-keeping half turns, which reach
  nothing. And a 3×5×7's cap, emptied in part, can turn by a quarter onto cubes it does not
  belong on (the ten turns in bold): a shape the free turns do not bring home.

### What the slice delivers

| Where | What |
| --- | --- |
| `engine/core/src/solve/free.rs` | `FreeGroup`: the free turns found by sampling the scrambler's own states, compiled as an ordinary puzzle F on the solid they sweep the puzzle through; what each of F's pieces carries (its *cluster*) at every place and orientation, found by following F's moves; F's group as a stabiliser chain; `restore`, which reads a shape as a state of F and has the group solvers solve it. |
| `engine/core/src/group.rs` | `StabiliserChain::element_where`: an element of a group that looks a given way, found by a search down the chain that steps back. |
| `engine/core/src/solve/shapes.rs` | Phase 1 by the free turns where they are trusted (they must bring three scrambles home), the search otherwise; `solve`, which takes both ways home through phase 2 near home and keeps the shorter; rider loops (`shadowed`, `shadow_loops`) and word tables over them; every colour answer checked by look before it is taken; `HomeGroup` standing in for a puzzle with parts cut their own way; the table round home no longer finishing a level it will leave out. |
| `engine/core/src/solve/twophase.rs` | A panic fixed: a cube whose first phase already ends solved. |
| `engine/core/examples/free_turns.rs`, `solve_cuboids.rs` | The spike above; the measurements below (now with each phase's length and the free turns). |
| `engine/core/tests/cuboid_solver.rs`, `tests/solvers.rs`, `group.rs` | The oracle and the solves below; the two-phase regression; reading an element off a look. |
| `ui/apps/twistforge/src/play/PlayPage.tsx` | The hints say what the solver now does. |

### The solver

**The free turns** are found per axis: the cuts whose block from the tip no state on the way of
a few scrambles refuses, and by which step. A cut that some state refuses is dropped, which
fuses the layers beside it (a cap and the layer under it). They are compiled as an ordinary
puzzle **F**: those cuts and steps, on the solid the free turns sweep the puzzle through (a
4×4×6 fills its 6×6×6 cube, so F is a 4×4×4 with thick outer layers). Each piece of F holds a
**cluster** of real pieces that the free turns move as one.

**Reading the shape.** Every piece of F is followed through F's own moves to every place and
orientation it can take, with the rotation that brings it there, so what its cluster fills
there is known. A scrambled shape is then contents per place of F, and the stabiliser chain of
F's group is searched for an element that puts at every place a piece whose cluster looks like
what is there. Guessing among alike pieces would seldom give an element of the group (wrong
parity, wrong twist, and on groups turned by halves finer rules still); the chain knows.

**Pinning.** A turn that is not free moves what *rides* (a cap) against what it rides on. So
the element is first asked to have every clustered piece in the very pose it is in, which a
scramble that never turned a cap alone allows; then F is solved piece by piece and the puzzle
comes home solved. Where the group holds no such element, one piece per cluster is pinned, its
**bearer**, the member nearest the middle: the inner 4×4×4 comes home with its colours, and
phase 2 has the caps.

**Solving F** is the group solvers' work, unchanged: two-phase where F is a 3×3×3, the staged
solver where it is a bigger cube, commutators otherwise, each by look; and where the
commutator solver cannot finish a group turned by halves, word tables over F's group. The
turns are made on the real puzzle with the full rules, and the shape they reach is compared
with home. Anything that does not hold makes phase 1 fall back to the search.

**Rider loops.** Wherever a turn that is not free is possible, it and its *twin* (the free turn
to the same shape that moves the bearers alike: the block of free layers just round the turn's
block, or just inside it) differ by a loop that moves only riders. These loops generate what
pinned phase 1 leaves, and they are short. They are looked for at every shape within two free
turns of home and on random walks of growing length. Phase 2 solves a colouring in H by the
group solvers as before; one outside H by word tables over the rider loops.

### The oracle

- **The free turns' group has a cube's order where they are a cube's.** A 4×4×6's is
  16 972 688 908 618 238 933 770 849 245 964 147 960 401 887 232 000 000 000: the 4×4×4's with
  every centre told apart (7.07 × 10⁵³), times its 24 orientations. The 3×3×9s' and the
  cube-shaped 3×3×5's is 2 125 922 464 947 725 402 112 000: the 3×3×3's with every centre's
  spin told apart, times 24.
- **Each move of F is the real turn.** Made on the solved puzzle with the full rules, each of
  F's layer moves must give the shape F says it gives, or F is not used.
- **Every solution solves**, replayed move by move with the full rules (`tests/cuboid_solver.rs`),
  on top of the solver's own check and of the check each colour answer now passes before it is
  taken: on scrambles, and on walks of forty turns of any block, which turn caps alone.
- **An element read off a look** is in the group, puts every point where it was told, takes up
  an odd parity with alike points, and is not found where the group has none (`group.rs`).

### Measurements

Native release build on the development machine, four seeded scrambles per size, one size at a
time (`examples/solve_cuboids.rs`); the first solve of a size includes building its tables.

| Puzzle | F: layers / turns a round, per axis | Tables | Phase 1 turns | Phase 2 turns | Moves, four scrambles |
| --- | --- | --- | --- | --- | --- |
| 3×3×5 | 3/4 × 3/4 × 3/4 | 1.6 s | 20 | 44–171 | 160, 59, 166, 187 |
| 3×4×5 | 3/2 × 4/4 × 3/2 | 1.5 s | 105–139 | 0 | 110, 128, 136, 98 |
| **4×4×6** | 4/4 × 4/4 × 4/4 | 1.8 s | 186–203 | 0, 0, 331, 0 | 181, 199, 510, 187 |
| 4×5×6 | 4/2 × 5/4 × 4/2 | 3.4 s | 250–309 | 0, 241, 0, 80 | 243, 464, 300, 362 |
| 3×5×7 | 3/4 × 5/2 × 5/2 | 3.8 s | 205–316 | 0, 7, 0, 3 | 295, 316, 202, 200 |
| 5×5×7 | 5/4 × 5/4 × 5/4 | 3.9 s | 290–315 | 0, 0, 442, 0 | 305, 299, 707, 296 |
| 2×5×7 | 2/4 × 5/2 × 5/2 | 4.0 s | 166–190 | 0, 1 055, 0, 651 | 173, 1 182, 153, 798 |
| 7×7×9 | 7/4 × 7/4 × 7/4 | 9.7 s | 770–788 | 0 | 771, 752, 769, 751 |
| 3×3×5 cube-shaped | 3/4 × 3/4 × 3/4 | 1.1 s | 19–20 | 41, 0, 0, 144 | 58, 19, 20, 155 |
| 3×3×9 | 3/4 × 3/4 × 3/4 | 2.8 s | 157–201 | 80, 27, 0, 51 | 229, 191, 195, 209 |
| **3×3×9 II** | 3/4 × 3/4 × 3/4 | 2.7 s | 157–201 | 80, 27, 0, 51 | 229, 191, 195, 209 |

(A phase 2 of nothing is a scramble that turned no cap alone: every piece was pinned. The moves
are counted after turns of one block in a row are merged, so they can be fewer than the two
phases' turns. The 3×3×9s' phase 1 is long for a 3×3×3 because their stacks show their spin,
which two-phase does not solve; the commutator solver takes over.) After its tables are built a
solve takes 4 to 560 ms.

**Before and after**, on the sizes the sixth slice measured: the 3×3×5 was 163 and 118 moves
after 7–11 s of tables; the cube-shaped 3×3×5 was 541 and 416 after 10–17 s. The first version
of this slice, which solved the shape by kind and left all the colours to phase 2's random
loops, took 2 671 to 4 974 moves on a 4×4×6; pinning and rider loops brought that to the figures
above.

**Coverage**: every shape-shifting cuboid size with x ≤ y ≤ z from 2 to 10 (165), two seeded
scrambles each, three minutes each at most, natively with six at a time. **164 solve both**
(129 in the sixth slice); the one left, 9×10×10, solves one of the two: it has no trusted free
turns, and its group is too big for the word tables, as before. 37 sizes are solved by the free
turns, among them all 34 the sixth slice could not bring home: 2×5×7, 2×6×8, 2×7×9, 2×8×10,
3×3×5, 3×4×5, 3×4×6, 3×5×5, 3×5×7, 3×6×8, 3×7×9, 3×8×10, 4×4×6, 4×5×6, 4×5×7, 4×6×6, 4×6×8,
4×7×9, 4×8×10, 5×5×7, 5×6×7, 5×6×8, 5×7×7, 5×7×9, 5×8×10, 6×6×8, 6×7×8, 6×7×9, 6×8×8, 6×8×10,
7×7×9, 7×8×9, 7×8×10, 7×9×9, 8×8×10, 8×9×10, 8×10×10. Their answers are 19 to 1 983 moves
(median 465) and their tables took 2 to 75 s with six sizes building at once (median 11 s).
The sizes solved without free turns are as they were, apart from their tables, which build
faster now that the table round home stops at the level that does not fit (a 5×6×7's took
56 s, of which 54 s went into a level it then left out; now 6 s).

**Walks of any turns** (forty turns of any block of layers, which turn caps and inner layers on
their own): 40 of 40 solved on a 4×4×6 and a 5×5×7, 39 of 40 on a 3×5×7 (the one left is the
cap turned by a quarter, above).

**In the browser** (the app's own pane, WASM): a scrambled 4×4×6 solved in 522 moves within ten
seconds of pressing Solve, its tables included, and a 3×3×9 II in 247 moves after 3.7 s; each
played to its end and shown as solved, no console errors.

### Still not done

- **Shapes the free turns do not reach.** The 3×5×7's cap turned by a quarter (one walk in
  forty; no scramble of the sweep), and the 2×4×6's two kinds of states. Both are a turn that
  is not free leading out of the shapes the free turns reach. The way through: take such a
  shape as a second home for F (its clusters as they lie there), solve to it, and make the
  turn back. For those shapes phase 1 is the search of the sixth slice, which solves the 2×4×6
  and gives up on the 3×5×7.
- **Lengths.** Phase 2 is long where riders were moved and H is turned by halves, since the
  word tables then do it (a 2×5×7: 1 055 turns). Phase 1 is as long as the group solvers make
  it: no true N×N×N reduction yet (M3).
- **9×10×10**: no trusted free turns, a group too big for the word tables.
- **The free turns are sampled.** A turn wrongly taken as free cannot give a wrong answer (the
  turn is refused when made, and the search takes over), but nothing proves the sample saw
  every refusal.
- **Not verified**: a real phone, the Compose smoke test, CI.

## Plan: six more puzzles (2026-11-14)

**Status: all six built (2026-11-14): the Skewbs, Mirror Blocks, the Pocket Cube, the Square-2 and the Ghost Hedgehog.** The owner asked for six more puzzles. They fall into four
kinds by what the engine already has, and that sets the order. Facts below come from the shops'
pages, Jaap Scherphuis's pages, the Twisty Puzzles museum and Jim Storer's collection; where none
of them says, it is marked *to confirm*.

| Puzzle | Mechanism | Model | New in the engine |
| --- | --- | --- | --- |
| **Skewb** | Cube, 4 vertex axes of order 3, one cut through the centre each | Ordinary group puzzle | Nothing expected: the Skewb Diamond (face-turning octahedron 2) is the same mechanism on the dual solid |
| **Skewb Ultimate** (Meffert's) | Dodecahedron cut by the Skewb's 4 planes (4 of its 10 vertex axes, the ones of an inscribed cube); 6 large two-part pieces whose orientation shows, 8 corners | Ordinary group puzzle | Nothing expected; a generator choosing the inscribed cube's axes |
| **QiYi Mirror Blocks** 3×3×3 | A 3×3×3 mechanism in a box offset from it per axis; one colour, pieces told apart by size | Jamming (poses), outline off centre, never blocked | An outline off the centre; "solved" by size alone is already how `looks_solved` compares extents |
| **Meffert's Pocket Cube** (Justin Eplett, 2013) | A 2×2×2 look with off-centre axes and two sizes of cube; shape-shifts | Jamming + bandages, outline off centre | As Mirror Blocks, plus fused cells and part of a face in its own colour. Confirmed by the owner: a 3×3×3 mechanism with layers s, s, 2s, the big cubes fused from cells, one corner made of eight small cubes; the 4-colour edition |
| **Meffert's Ghost Hedgehog** (Ghost Barrel 2, Benjy Oliver, 2015, after Adam Cowan's Ghost Cube) | A 3×3×3 mechanism in a barrel (59 mm across, 60 mm high), the cuts tilted against the outline ghost-cube style; one colour | Ordinary 3×3×3 group with a new shell | A curved, tilted shell cut by the mechanism: the builder studio's "outer surface remodelling" (design.md §6), brought forward. *To confirm*: the exact tilt and offsets, which no page gives |
| **Square-2** (ShengShou Mr. M) | Square-1 with its corners cut in half: top and bottom each 12 wedges of 30°, a middle layer of two halves; U and D turn by 30°, the slice by 180° | Jamming (poses in the dihedral group of order 24) | Turns by 30°, radial cuts (regions), cells that are not boxes, the slice's own notation `(x,y)/`, a bare-face rule for the middle layer's top. Square-1-type puzzles are out of scope in design.md; this reopens that |

### Order

1. **Skewb, Skewb Ultimate.** Two generators, the group-order oracle (3 149 280 and
   100 776 960, Scherphuis), renderer and Play page as they are, and solvers: an optimal table
   for the Skewb (3.1 million states, like the 2×2×2's), commutators for the Ultimate.
2. **Mirror Blocks.** The cuboid model with the outline moved off the centre. Its oracle is the
   3×3×3 it is: every scramble of the 3×3×3's moves made on both, the Mirror solved exactly when
   the 3×3×3 with every piece and centre told apart is. Solved by the free turns (all of them
   are), as a supercube.
3. **Meffert's Pocket Cube.** The same plus fused cells, once its layers are confirmed; solved
   by the shape search then the colours, as the cuboids are.
4. **Square-2.** The first jamming puzzle whose cells are not boxes and whose turns are not a
   cube's: the grid that `shows_inside` and `bonds` rely on generalised to cells as polyhedra,
   or a rule of its own for which faces may show. Solved shape first (the cube shape), then the
   colours by the free turns.
5. **Ghost Hedgehog.** Needs shells: each mechanism piece intersected with an outer solid that
   need not be the one the cuts were made in, curved faces meshed for the renderer. Then the
   puzzle is a 3×3×3 whose every piece and centre is told apart (88 580 102 706 155 225 088 000
   states, as the Ghost Cube), solved by two-phase with centre orientation or by commutators.

### The Skewbs, built (2026-11-14)

`skewb.rs` describes the mechanism once and puts it in two shells: the cube `[-1, 1]³`, and a
dodecahedron with normals `(0, ±φ, ±1)` and their cyclic shifts, the one round that cube, at the
Megaminx's inradius. The axes point at `DRB`, `ULB`, `DLF` and `DLB` and are named `R`, `U`, `L`,
`B`, so the four turns of WCA's notation are the tip layers and never move `UFR`. Scrambles turn
only those (`ScrambleBlocks::FromTip`), as WCA's do. Nothing else in the engine, the bridges or
the renderer needed changing: both counts were right on the first compile (3 149 280 and
100 776 960), and the Play page draws both as they are. The Ultimate's six large pieces come out
with four stickers each, most of two faces and a sliver of two more, which is the geometry of
the four cuts; their half turn in place shows.

**The solver** (`solve/skewb.rs`) recognises the mechanism by its axes (four of order 3, two
layers each), so the Skewb Diamond gets it too. It holds a piece that lies in no named layer
(`UFR` on the Skewb), turns the other half of each axis, and searches by iterative deepening,
bounded by the largest of one distance table per orbit; the tables are a few thousand to a
few hundred thousand entries and build in milliseconds. Orientations are tracked only where
they show: the Skewb's centres come back turned by a half, which no one sees, and solving that
made one scramble 12 moves where God's number is 11. Checked against a breadth-first search: every
state up to four turns from home is solved in exactly its distance.

| Puzzle | Mean | Max | 20 solves (release) |
| --- | --- | --- | --- |
| Skewb | 8.6 | 10 | 47 ms |
| Skewb Ultimate | 10.2 | 11 | 203 ms |
| Skewb Diamond | 7.2 | 8 | 18 ms |

### Mirror Blocks, built (2026-11-14)

`mirror.rs` is the 3×3×3's mechanism (cuts at ±⅓, a centre layer ⅔ wide) in a cube of side 2
moved off the centre so that its layers are the owner's puzzle's (`MIRROR_LAYERS`, measured
2026-11-15, decisions.md): 57 mm each way round a 19 mm centre, 12 / 19 / 26 from `L` to `R`,
9 / 19 / 29 from `D` to `U`, 17 / 19 / 21 from `B` to `F`. Every face is one gold; the pieces
are told apart by size alone, which is how `looks_solved` already compared them. (The first
build guessed a sixth, a third and a half of the centre layer, in silver.)

What the engine needed:

- **Nothing for the outline off the centre.** A definition's faces could always sit at any
  distance; the jamming compile path, the poses, the grid and the solved check took it as it
  is. The grid's step is a ninth of the cube's half side (every reach is a multiple of it).
- **Bare faces anywhere** (`BareFaces` in `definition.rs`). The cuboids' rule that an inside
  face may show only on the side of a piece that sticks out refused most quarter turns here: a
  thick layer turned by a quarter leaves a neighbour standing above it, its bare side facing out
  from the middle of the puzzle. On real Mirror Blocks that is what a scrambled one looks like.
  So whether the rule holds is the definition's to say: `OnSides` (the cuboids, the default) or
  `Anywhere` (Mirror Blocks). The wire carries it as `jamming.bareFacesAnywhere`, and the
  runtime skips its `showsInside` check on it.
- **Phase 2 that has nothing to do.** The shape solver's colour phase refused with "no
  generators" when the shape was all there is: the loops at home are whole-puzzle turns only.
  It now returns no turns when the state already looks solved.

**The solver** is the cuboids' (`solve/shapes.rs`) with nothing added: every turn is free, so
the free puzzle is the 3×3×3 with every centre's turn told apart, and restoring the shape is
restoring that, by two-phase. Mean 20.5 turns (max 22) over 20 scrambles, 2.7 s in all,
of which 1.5 s builds the solver once (native, release).

**The oracle**: the same mechanism in a centred cube (the jamming 3×3×3 cuboid), turned alike:
after random turns of any block by any amount every piece has the same pose on both, and over
every sequence of three single-layer turns (19 683) the Mirror looks solved exactly when the
3×3×3 does. A centre spun in place looks solved on both, a corner turned about its own diagonal
does not. The free group's order is the supercube's times 24, 2 125 922 464 947 725 402 112 000.
Nothing jams over 2 000 random turns (`tests/mirror.rs`); the runtime agrees with the engine
on random turns and never refuses one.

In the browser: the Play page draws the uneven layers, a scramble shows the black sides of
pieces that stand out, and a solve of 20 turns plays back to a cube. One gold colour is drawn
flat, not as a mirror finish: a metal material for single-colour puzzles is left to the
renderer's later work.

### Meffert's Pocket Cube, built (2026-11-14)

The owner confirmed the reading of the shops' description ("centre-shifted so that the smaller
2×2 block can be turned with the rest"): a 3×3×3 mechanism whose layers along every axis are
`s`, `s` and `2s`, in a cube of side `4s` (`pocket.rs`, `s = ½` in a cube of side 2). The
`R`, `U` and `F` layers are the thin ones, so the eight small cubes sit at `UFR`, in view; the
other seven corners are big cubes of side `2s`, fused from the cells they cover: three of four
cells (each holds a centre of the mechanism: the 2×2 block of `L`, `D` or `B` round it towards
`UFR`), three of two (an edge and a corner), and the `DBL` cell alone. The innermost small cube
is the mechanism's core. Colours are the 4-colour edition's, as the owner chose: purple big
cubes, and on the small cubes green on the faces that look along `x`, yellow along `y`, blue
along `z` (rotated from the first build's blue, green, yellow at the owner's request; one review names the colours; the layout per direction is the owner's pick).

What the engine needed:

- **Part of a face in its own colour** (`paints` in `definition.rs`). A face had one colour,
  and the small cubes share their faces' planes with purple big cubes. A paint names a face,
  a colour and half-spaces, and every sticker on that face whose centre lies inside them takes
  it. The compiler makes each paint a face of its own on its face's plane, so the jam rules,
  the solved check, the distance table, both bridges and the renderer read the colour off the
  sticker's face as before, with nothing changed. Only for jamming puzzles: a group puzzle's
  orbits and sticker order would need checking with faces that share a plane, and nothing
  asks for it yet. The free-turn solver gives up on such a puzzle (it needs one face per
  direction), which costs nothing here: the table solves it.
- **Nothing else.** The outline off the centre and bare faces anywhere are Mirror Blocks'
  (`BareFaces::Anywhere`): a thick layer turns about the mechanism's centre, not its own, so a
  quarter turn stands it out by `s`, and its bare sides show. Fused groups are the bandaged
  cubes'. At home only `L`, `D`, `B` (and the rest of each axis) turn alone (`R` as a hand
  makes it is `Rw`, since 2026-11-14: decisions.md); after `L B'` the thin
  `U` layer turns alone.

**The solver** is the bandaged cubes' complete table (`solve/poses.rs`): 41 760 states up to a
turn of the whole puzzle, built in 0.13 s (native, release), optimal in block turns. Over 20
scrambles (up to 31 moves) the solutions average 13.7 moves, 22 at most, all 20 in 0.18 s
with the table. In the app a scramble of 25 moves was solved in 11, played back to a cube.

**The oracle** is the bandaged 3×3×3 it is: the same groups written by face letters on the
centred cube (`L+UL+FL+UFL`, `D+DR+DF+DFR`, `B+UB+BR+UBR`, `DL+DFL`, `BL+UBL`, `DB+DBR`), whose
table holds 250 560 states. The Pocket Cube holds exactly a sixth: its three big cubes of two
cells look alike and may trade places in a solved cube, the "several solved states" the shops
mention, in any of 3! ways. Painted apart (a test-only definition), it holds exactly the 250 560
(`tests/pocket.rs`). The tests also check by hand the cells, the groups' sizes, the paints, the
turns open at home, the outline after `L` and `L2`, and that a blocked turn says it is fused.

### The Square-2, built (2026-11-14)

In scope at the owner's request (decisions.md). Jaap Scherphuis's page fixes the mechanism:
the top and bottom cut into twelve wedges of 30°, the cuts through the cube's corners too, the
middle cut once from front left to back right, and 2 · 24! states. `square2.rs` describes it
as a jamming puzzle: the vertical axis of order 12 cut at ±⅓, the slice's axis of order 2 cut
through the centre (its normal 15° off `R`, so the cut leaves the front face between the front
edge and the half corner left of it), and the top and bottom layers as regions cut by the six
vertical planes at 30° from one another, the slice's among them.

What the engine needed:

- **Nothing in the model.** Regions cut the wedges; poses (24, a dodecagonal prism's
  rotations) and blocking by extents along the axes took them as they are. The cells are not
  boxes, so there is no grid, and the rules that rely on one (holding together, bare faces) do
  not run: no turn of the Square-2 could break them. The slice is never blocked by a wedge,
  since every pose keeps the wedge boundaries on the six planes; only the middle layer turned
  by itself blocks it.
- **Scramble blocks by the notation's letters** (`ScrambleBlocks::FaceLetters`): `U`, `D` and
  `R`, never the left half.
- **Notation**: Jaap's (`U6`, `D5'`, `R`), which the parser already reads with an axis of order
  12. The Square-1's `(x,y)/` is not read.

**The solver** (`solve/square.rs`): the wedges lie in 24 slots (twelve sectors, top and
bottom), each pose of a wedge its own slot, and each of `U`, `D`, `R` permutes the slots
whatever lies in them (checked for every wedge in every pose when the solver is built). In the
frame of the middle layer's left half (a middle layer turned out of line is turned back first):
`R` if the right half is flipped, `U` if the wedges are an odd arrangement, then double swaps,
the shortest `R (a,b) R (c,d) R (e,f) R` that swaps two pairs (no sequence of that form cycles
three) conjugated by the shortest setup over the 331 776 ordered quadruples of slots. Built in
about 20 ms (native, release); 300 states from any turns of any blocks, whole-puzzle turns and
middle-layer turns among them, all solved, about 145 turns on average. In the app a scramble
was solved in 157.

**The oracle** is the group: `U`, `D` and `R` as permutations of the 24 slots and the middle's
flip generate exactly 2 · 24! elements (Schreier–Sims, `tests/square2.rs`), Jaap's count. The
tests also check the cells (twelve wedges on top and below, four edges and eight half corners
in each, two middle halves of three stickers), that the slice never jams over 2 000 random
turns, that the middle layer out of line blocks it, that the slice trades six wedges, the
notation read and printed back, and scrambles of `U`, `D` and `R` only.

In the browser: the Play page draws it, typed moves change the outline, a sideways drag on a
top-layer sticker turns `U` by twelfths, and a scramble's solution plays back to the cube.

### The Ghost Hedgehog, built (2026-11-14)

The shop's "Ghost Hedgehog Cylinder" (Adam G. Cowan and Benjy Oliver): a cylinder as high as it
is across, 68.5 mm each way, not the 59 × 60 mm barrel in the table above. The owner described
the mechanism (decisions.md): a plain 3×3×3 core; `x` square to the cylinder's axis and to the
straight cuts on its end, `y` and `z` tilted against the cylinder's axis; solved, `y`'s outer
layers are turned off the grid by about 10° and 30°, so only `y` turns, and turning them back
gives the 3×3×3 state where all nine layers turn. `ghost.rs` describes it; the tilt (25°), the roll (48°)
and the layers' turns are measured on the owner's photos (`photos/ghost_hedgehog`, decisions.md,
2026-11-15), which replaced a first guess with `x` level.

What the engine needed:

- **A shell that is not the mechanism's**, brought forward from M7 as facets: the cylinder's
  side is 72 planes, so the outline stays a convex polyhedron. The renderer draws a piece's
  facets of one colour as one curved sticker (`curvedTile`), so only the cuts show as lines.
- **Layers off the grid when solved** (`offsets` in `definition.rs`): their cells are cut from
  the solid turned back onto the grid, pose zero is the grid state, and the solved state is
  those layers turned out (`Jamming::solved`, carried on the wire as `jamming.solved`, where the
  runtime and the renderer start).
- **A fine axis** (`jam::pose_list`): `y` turns by tenths of a quarter (order 36, which jamming
  axes may now have). The poses are `y`'s turns after the cube's 24 rotations, 216 of them, and
  a product that is none (`NO_POSE`) blocks the turn: a quarter of `x` or `z` on a piece off the
  grid.
- **Scrambles on the grid**: `U D3'` (tenths) onto it, then a 3×3×3 scramble with `y` by
  quarters (`U9`).

**The solver** brings the layers onto the grid, solves to the grid state by the shape solver
(the free puzzle is a 3×3×3 with every piece and centre's spin told apart, on a cube square to
the axes since the cylinder's facets are no cube's), and turns the layers out. Two-phase
brings the centres' spins home in the same search (`solve/twophase.rs`, decisions.md,
2026-11-15; a first build fixed them afterwards from a library of identity words, at 33 to 46
turns). Over six scrambles: 26 to 29 turns, 0.2 s each or less after the tables (about 2 s to
build, native, release), every answer checked by look.

**The oracle** is the owner's description (`tests/ghost.rs`): solved, only `y` turns, and one
layer back is not enough; `U D3'` gives the grid state, where all nine layers turn, which is not
solved, and from which the layers turned out are; 2 000 quarter turns on the grid never jam,
and a tenth of `y`'s middle locks `x` and `z`; no single quarter turn on the grid looks like the
grid state (every piece shows its turn); scrambles start onto the grid and are solved.

### Open

- The Ghost Hedgehog's tilt and which way each outer layer is turned, measured on the owner's
  puzzle; a whole-puzzle turn about `x` or `z` off the grid, which the poses cannot hold.
- Shorter Square-2 solutions; reading the Square-1's `(x,y)/`; the middle layer's real height.
- The Square-1 itself, now that its mechanism is in: a Square-2 with its corners whole, whose
  slice the top and bottom layers can block.
- The Pocket Cube's 2-colour edition (red small cubes, from one shop's description), as a
  second model of the `pocket` family, if the owner wants it.

## The cuboid gaps (2026-11-16)

On the owner's "continue", with M3's reduction done: the three cuboid gaps the seventh slice
left (the 2×4×6, a 3×5×7 walk, the 9×10×10). Each had a cause other than the one guessed.

### What the gaps were

- **A 3×5×7 "cap turned onto cubes it does not belong on"** was a puzzle turned whole. Its
  layers, a few turns that are not free at a time, had carried every piece a quarter round the
  long axis: it stood 5 wide and 3 high, and 92 of its 105 pieces lay where no cluster of the
  free puzzle ever does. One quarter turn of the whole (never blocked) leaves none astray. Such
  a puzzle looks solved in that orientation too, so phase 1 by the free turns now turns the
  shape whole first, by each rotation, wherever it cannot read it as it is
  (`ShapeSolver::free_way`, `FreeGroup::strays`). Tried first and dropped: one turn that is not
  free before the free turns (no turn makes the shape readable), and a best-first search that
  lowers the number of stray pieces (none lower it).
- **The 2×4×6's colours "beyond the loops found"** were half its colour group missing. The
  loops of four scrambles generate |G\*| = 3.2 × 10¹⁷; forty scrambles' loops give twice that,
  6.4 × 10¹⁷, and of the first forty only the eighteenth brings the loop that doubles it. The
  missing half is a property of the state, not of the way home: phase 1 from the shape turned
  whole leaves a colouring in the same half. So the scrambles' loops are now gathered until 24
  in a row add nothing (at most 40), each brought home with two descents and no searches out of
  dead ends, so that one phase 1 cannot bring home costs little; four in a row where phase 1 is
  the free turns, as before, since there more only cost time.
- **The 2×4×6's shapes too far from home** are of two kinds. Some come home only from the
  puzzle turned whole (a quarter round its long axis, the "other kind of state"): the descent
  now starts again from each orientation the estimate tells apart, a quarter of the descents
  each, when it fails from the shape as it is (`ShapeSolver::walk_in_turned`). The rest are
  real dead ends: ten times the descents and shapes did not bring them home, and a
  best-first escape of 60 000 shapes brought one of two home after 143 s.
- **The 9×10×10** is a colour problem, not a shape one: its 511 shapes are all known and its
  G\* is 32.8 times H, as an 8×8×9's. H (quarter turns of the 10×10 sides, half turns of the
  rest) flips the four middle edges along the odd side only together, by a quarter turn of the
  middle slice, and no 3-cycle of H flips any of them. The commutator solver had no pair of
  3-cycles to flip them with, and the word tables over G\* were too big to take over. Now an
  orbit whose 3-cycles never twist a piece, though its moves' twists do not follow from where
  they take it (`twist_follows_place`: a big cube's wings never flip in place, and their
  twists do), is put home whole in the parity stage, as a rigid orbit is
  (`commutator.rs`, `Library::is_rigid`). Tried first: letting a pair of 3-cycles pass a twist
  on to later pieces; there was none to pass.

### Measurements

Native release build on the development machine.

| Puzzle | Build before → after | Moves | Solved |
| --- | --- | --- | --- |
| 2×4×6 | 2.5 s → 10.8 s | 191–716 | 46 of 48 scrambles (were 42) |
| 3×5×7 | 4.6 s → 5.1 s | as before on four scrambles | 40 of 40 walks of forty turns (were 39) |
| 9×10×10 | 34 s | 1 247–1 323 | 4 of 4 scrambles (seeds 0 and 1 failed before, 2 did not) |
| 3×3×5, 3×3×5 cube-shaped, 3×3×9 II, 4×4×6 | as before | as before | as before |

**Coverage**, as the seventh slice measured it (every shape-shifting size with x ≤ y ≤ z from 2
to 10, two seeded scrambles each, four minutes each at most, six at a time): **all 165 solve
both**, the 9×10×10 included (164 before). The longest answers are the 8×9×10's, about 1 950
moves after 94 s of tables.
