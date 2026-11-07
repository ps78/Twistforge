# M4 plan — all families (so far: the Pyraminx and the Megaminx)

**Status: 2026-11-06, started.** Milestone M4 of [design.md](design.md#milestones) is "all
families": cuboids, Pyraminx sizes, Megaminx sizes, bandaged cubes. This is the first slice of it:
the classic **Pyraminx** and the classic **Megaminx**, through the engine, both bridges, the
renderer and the solvers. Cuboids and bandaged cubes, and the bigger sizes of both families, are
still to come (see the end).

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
- **Master (4) and Professor (5) Pyraminx and the Gigaminx (5)** compile from the same code. The
  Master Pyraminx counts 217 225 462 874 112 000 states, which matches one of the figures quoted
  for it ("about 217 quadrillion"); two other sources give 2.68 × 10¹⁵ and 4.33 × 10¹⁹. No source
  gives an exact figure, and the oracle cannot be a figure that sources disagree on. They are not
  offered until an independent derivation (or an exact published count) settles it. Likewise
  the even Megaminx sizes' middle cut, and the cut depths past the first, are choices, not
  something checked against the real puzzles.
- **Whole-puzzle slab moves** (a Pyraminx's base layer alone, a Megaminx's middle band) are legal
  turns in the model, as a cube's slices are. The solvers use them where they help, and a drag on
  such a piece turns that slab. The Pyraminx's drag does not yet prefer the two-layer turn a real
  hand makes.
- **Cuboids and bandaged cubes**, the rest of M4.
- **Not verified:** a real phone, the Compose smoke test, CI (this slice was built and tested
  locally).
