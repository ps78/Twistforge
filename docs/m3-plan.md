# M3 plan — solve a cube

**Status: 2026-11-16, built, true N×N reduction included (see the end).** Milestone M3 of
[design.md](design.md#milestones): the generic commutator solver, the 2×2×2 optimal, the 3×3×3
two-phase, solution playback. Big cubes are solved in stages (below) rather than by the classic
reduction method, which is the one part of M3 still to come.

## What M3 delivers

| Where | What |
| --- | --- |
| `engine/core/src/solve/commutator.rs` | The generic solver: pure 3-cycles found as commutators from the compiled moves, closed under conjugation, a parity stage, then orbit by orbit. Any puzzle whose moves form a group. |
| `engine/core/src/solve/table.rs` | Optimal solving from a complete distance table over part of a puzzle (4 bits an entry). The whole 2×2×2; the corners of every even cube. |
| `engine/core/src/solve/twophase.rs` | Kociemba's two-phase algorithm, its coordinates and move tables made from the engine's own orbits and turns. The 3×3×3; the corners and middle edges of every odd cube. |
| `engine/core/src/solve/moves.rs`, `coord.rs` | Turns with their effect precomputed, whole-puzzle rotations and renaming turns through them, permutation and combination ranks. |
| `engine/core/src/solve/mod.rs` | Which solver runs, the stages for big cubes, the check that every answer solves, the fallback to commutators, random states for scrambles. |
| `engine/core/src/solve/reduce.rs` | True reduction for the 4×4×4 (2026-11-15): centres, edges paired, the last edges by sequences, then two-phase. Also what every reduction shares: the tables, the search, the reading as a 3×3×3 (`Skeleton`). |
| `engine/core/src/solve/reduce5.rs` | True reduction for the 5×5×5 (2026-11-15): both centre orbits, wings onto middle edges, the last wings by pure 3-cycles, the centres, then two-phase. |
| `engine/core/src/solve/centres.rs` | The centres of a cube from 6×6×6 (2026-11-16): one orbit of each ring by search, the others by 3-cycles pure on the centres only, the wings left even. |
| `engine/core/src/solve/edges.rs` | The edges of a cube from 6×6×6 (2026-11-16): paired orbit by orbit with sequences that keep the centres, chosen from a library of their effects; then the 3×3×3 by two-phase. |
| `engine/core/src/protocol.rs` | A `solve` job; `scramble` gives random-state scrambles of the 2×2×2 and 3×3×3; solver tables cached per puzzle and shared by every thread. |
| `ui/apps/twistforge/` | Solve on the Play page, with progress and Cancel, in a solver worker that keeps its tables; the solution player; solve samples on the Status page's bridge check. |
| `ui/packages/runtime/src/solution.ts` | Where the player stands in a solution, read off the history. |

## The solvers

**Generic: commutators.** For two moves whose supports (the positions they change, counting
orientation only where it shows) meet in exactly one position, `A B A⁻¹ B⁻¹` is a 3-cycle there.
The search tries `A = x y x⁻¹` for every two single-layer turns on different axes and `B` every
single-layer turn, and keeps a candidate only if applying it really gives a pure 3-cycle of one
orbit. That form covers corners (`[R' D' R, U]`), edges and wings (`[U R' U', 2R]`) and every
kind of centre (`[2R U 2R', 2D]`). Conjugating a pure 3-cycle by any move gives another, so a
breadth-first search over conjugates reaches every 3-cycle of the orbit, with every twist where
orientation shows, each in its shortest form found.

Pure 3-cycles never change an orbit's permutation parity or orientation sum, and an orbit with no
pure 3-cycle at all (an odd cube's middle centres) is *rigid*. So the solver first searches, over
just those features (the rigid orbits' arrangement, the parities, the sums), for a few moves that
make them those of the solved puzzle. Then each orbit is cycled home. Where pieces look alike (a
big cube's centres), it picks, among the cycles that start at the first wrong piece, the one that
places the most pieces, and that never needs a parity fix. Orientation last: two 3-cycles on the
same three positions in opposite directions, with the right twists, only twist.

All single-layer turns are used, the reference corner's faces included: a 3×3×3's corner
commutators need two opposite faces. The state is first turned as a whole so the reference corner
is at home, which makes "solved" one state to aim for.

**Optimal: distance tables.** The caller names orbits, the positions that stay put, and the moves.
Each orbit contributes a permutation rank of its free positions and an orientation number (the
last orientation dropped when no move changes the sum). A breadth-first fill gives every index its
distance; from the middle depths on it scans for unseen entries next to the frontier instead of
expanding the frontier, which halved the build. A solve walks downhill. The 2×2×2 is its corners
with the reference corner fixed, turned by the three far faces: 3 674 160 entries in 1.8 MB.

**Two-phase.** Phase 1 reaches `⟨U, D, R2, L2, F2, B2⟩` pruned by corner twist × slice and edge
flip × slice; phase 2 finishes pruned by corner permutation × slice permutation and U/D edge
permutation × slice permutation. All four tables are exact (about 4 MB). The coordinates are the
engine's orbits and every move table comes from applying the compiled turns, so the same code
serves the 3×3×3 and the corners and middle edges of a 5×5×5 or 9×9×9. Phase 2 may start on the
face phase 1 ended with (the two merge, `R` then `R2` is `R'`). The search goes on after its first
solution, keeping shorter ones, until it has one of at most 20 moves *and* has searched 200 000
nodes (so an easy state gets its short solution), or 2 000 000 nodes in all.

**Big cubes, in stages.** The parity stage (holding the reference corner still), then the 3×3×3
part by the small-cube solvers with outer layers only (the corner table on even cubes, two-phase
on odd ones), then the centres and wings by pure 3-cycles, which leave corners and middle edges
alone. Outer-layer turns never change a wing orbit's parity, so the parity stage's work survives
the middle stage.

**Every answer is checked.** The solution is applied to the state and must look solved
(`SolvedLooks`); otherwise, or if a specialised solver cannot handle the state, the commutator
solver takes over. A solver asked for by name that does not apply fails instead.

**No rotations in solutions.** A solver works on the state turned so its frame is at home (the
reference corner, or a 3×3×3's centres), and its moves are renamed back through that rotation
(`r t r⁻¹`). The puzzle ends solved but possibly turned as a whole, which looks solved.

## Scrambles

Without a `length`, the 2×2×2 and 3×3×3 are scrambled the WCA way: a uniformly random state (a
random index of the 2×2×2 table, at least four moves from solved; any corner and edge arrangement
of equal parity with zero orientation sums for the 3×3×3), solved, the solution inverted, and
renamed through the rotation that turns the most layers from the tip. Bigger cubes keep M2's
random moves. The result says which (`randomState`).

## The UI

- **Solve** sends the turns since solved (the scramble and the history) to a *solver worker*. It
  lives between solves so the tables are built once; Cancel terminates it, and the next solve
  starts a fresh one. Random-state scrambles run there too, since they solve a random state.
- **The player** shows the solution's moves with the next one highlighted, whether it is optimal
  or efficient and by which method, and its length in HTM, QTM and STM. ‹ › step, « » jump, Play
  and Pause, a scrub bar, and a click on a move goes there. Up to 60 moves animate; more jump.
- **Its position is the history.** Playing a move records it; going back undoes. Undo and redo
  therefore walk through the solution too, and any other move leaves it ("solve again").

## Results

Release build on the owner's desktop; lengths in HTM (outer block turns, so an inner-layer move of
a big cube counts 2), over random-move scrambles (`cargo test --release -p twistforge-core --test
solvers -- --nocapture --include-ignored`).

| | Auto | Commutators only |
| --- | --- | --- |
| 2×2×2 | 8.7 mean, optimal | 72 |
| 3×3×3 | 20.1 mean, 21 at most, two-phase | 178 |
| 4×4×4 | 232 | 312 |
| 5×5×5 | 373 | 549 |
| 6×6×6 | 680 | 743 |
| 7×7×7 | 911 | 1 091 |
| 8×8×8 | 1 348 | 1 369 |
| 9×9×9 | 1 707 | 1 942 |
| 10×10×10 | 2 210 | 2 328 |

Time (`cargo bench -p twistforge-core -- solve`, and the browser pane):

| | Tables, once per puzzle | One solve, native | In the browser (WASM) |
| --- | --- | --- | --- |
| 2×2×2 optimal | 156 ms | 35 µs | 21 ms |
| 3×3×3 two-phase | about 180 ms | 90–130 ms | 104 ms |
| 3×3×3 commutators | 4 ms | 0.2 ms | |
| 7×7×7 staged | 360 ms | 87 ms | 682 ms with tables |
| 10×10×10 staged | 560 ms | about 5 ms | 957 ms with tables |

The WASM build with the solvers is 590 KB (not compressed). The 7×7×7 sample solves to the same 777-move
answer through both bridges (682 ms in the browser, 363 ms on the server), as the bridge check
requires: the searches stop on node counts, never on a clock.

Checked by hand in the browser pane: a random-state 3×3×3 scramble solved in 19 moves and played
through to "Solved in 19 moves"; « back to the scramble; a 10×10×10 solved and jumped to the end,
solved; the 2×2×2 optimal (9 moves) and the 5×5×5.

The tests: the 2×2×2 table's distance distribution is the published one (1, 9, 54, 321, 1 847,
9 992, 50 136, 227 536, 870 072, 1 887 748, 623 800, 2 644); two-phase on 20 random states and on
the superflip; every size from 2 to 10 solved by every solver that applies, checked by look, with
bounds on length; renaming through all 24 rotations; the solve and scramble jobs on the wire,
through the WASM build and through the service; the player's position against the history.

## Not in M3

- **True reduction for big cubes** (centres, then edge pairing, then the 3×3×3 with parity
  algorithms), which would bring a 4×4×4 to about 60 moves and a 7×7×7 to a few hundred. The
  staged solver above is the stand-in, and the commutator library it uses stays as the generic
  fallback.
- Shorter commutators: twist pairs as their own commutators (they now cost two 3-cycles), and
  longer `B` (a half turn of a block) where it would save setup moves.
- Optimal 3×3×3 (M5), a scanned state as input (M6), other families (M4).
- Not verified: a real phone, as before.

## Plan: true N×N reduction (2026-11-15)

**Status: the 4×4×4 and the 5×5×5 are built (2026-11-15), by a different route than planned
below; see "The 4×4×4, built" and "The 5×5×5, built". The 6×6×6 and up are still solved in
stages no longer: their centres ("The centres from 6×6×6, built") and their edges ("The edges
from 6×6×6, built") are reduced by their own route.** The last line of M3. The staged solver gives 232 moves (HTM)
on a 4×4×4, 911 on a 7×7×7 and 2 210 on a 10×10×10 (table above), because everything except
the 3×3×3 part is done with pure 3-cycles of eight moves or more. Reduction does what people do:
it makes the centres one colour per face, pairs the wings into edges, and then solves a 3×3×3.
The point is that **the first two stages need not be pure**: while the centres are built, the
wings and corners may go anywhere, and while the edges are paired, the corners may. That freedom
is where the moves are saved.

### The method

A new solver, `solve/reduce.rs`, behind the same check by look and the same fallback to
commutators (AGENTS.md). `Method::Reduction` on the wire (`protocol.rs`, then `protocol.ts`);
`Auto` picks it for cubes from 4×4×4, and `Staged` stays, asked for by name, as the
comparison and the fallback before commutators.

1. **Centres.** Each centre orbit (24 pieces; a 4×4×4 has one, a 5×5×5 has two, an N×N×N has
   ⌊(N−2)²/4⌋) is read only by which face's colour each piece shows. Wings and corners are
   ignored. The work is done in phases, as Thistlethwaite-style reduction solvers do: first
   the U and D colours onto the U–D axis (per orbit, C(24, 8) = 735 471 states, one exact
   table of 4 bits an entry, 360 KB), then L/R apart from F/B with moves that keep U–D
   (C(16, 8) = 12 870), then every face home (small). Several orbits are searched together by
   IDA*, with the maximum of their tables as the bound.
   - The colour scheme the centres end in has to be one the corners can reach: the last phase
     takes the right chirality, and the frame is then turned so the centres are home.
   - **N ≥ 6 is the risk.** With many orbits, a joint search does not fit. The plan is orbit by
     orbit, innermost first, with the moves of each search kept to the slices of that orbit and
     the outer layers. A solved orbit that those slices disturb is put back by the search
     itself, since its table is part of the bound. Whether that stays short enough is to be
     measured first (spike, below). Where a search runs out of budget, centre 3-cycles that are
     pure *on the centres only* finish the orbit. Those come from the existing commutator
     library with wings and corners made invisible by the appearance, as relative purity already
     allows (`relative.rs`).
2. **Edge pairing.** With the centres kept (moves restricted to outer turns, and slice turns
   that a later turn of the same slice undoes), the wings of each edge are brought next to their
   partners (on odd cubes, onto their middle edge): a search over the wing orbits' arrangement,
   pairing a few edges at a time, with the number of unpaired edges as a weak bound and small
   tables per wing orbit for a better one.
3. **Parity, even cubes.** A reduced 4×4×4 can be no 3×3×3 state in two ways: an odd number of
   flipped edges (OLL parity) or an odd edge permutation against the corners (PLL parity), per
   wing orbit. Each is fixed by one sequence per wing orbit, written in the slices of that orbit
   (the 4×4×4's are `r2 B2 U2 l U2 r' U2 r U2 F2 r F2 l' B2 r2` and `r2 U2 r2 Uw2 r2 Uw2`). These
   are cube-specific, which is allowed inside a solver. Each is applied to the solved puzzle
   when the solver is built, and must do exactly what it claims: swap or flip one pair of wings,
   keeping every centre and every other piece by look. Otherwise the solver does not offer
   itself. Odd cubes have only the OLL kind, per wing orbit, fixed before the last pairs.
4. **The 3×3×3.** The reduced cube is read as a 3×3×3 state and solved by the existing
   two-phase. The 3×3×3 is compiled once from the cube generator. Each of its corners is the big
   cube's corner, each of its edges a paired edge, read by look (its two colours, and which way
   round). The solution's face turns become outer-layer turns of the big cube. The same
   `free.rs` pattern, one puzzle read as another, so nothing is re-derived: the mapping comes
   from the compiled moves of both. On odd cubes the 3×3×3 is already the corners, middle edges
   and middle centres (`CubeShape`), so only the reading of the wings changes.

### The 4×4×4, built (2026-11-15)

`solve/reduce.rs`, `Method::Reduction` on the wire, picked by `Auto` for the 4×4×4. Where it
fails the staged solver answers, then commutators. What the plan above got wrong, measured:

- **Wing classes.** With the `z` faces turned by halves, the face turns split the 24 wing places
  into two sets of twelve that never mix, as edge orientation does on a 3×3×3. A quarter turn
  of an inner layer moves a wing to the other set. Once every wing is in its own set, two wings
  that meet in a slot meet the right way round, so pairing never leaves a flipped edge.
- **Pairing three edges at a time does not finish.** A table over three edges' wings is too
  weak. Each step that keeps six or more pairs while pairing three more is 8–9 moves deep and
  runs past tens of millions of nodes. A table over four edges, with the edges' labels
  forgotten (495 · 11 880 = 5.9 M states), pairs eight edges in two steps of 5–8 moves. The
  last four, with the other eight kept, are 10–12 moves deep, and no search finished them in
  time, weighted bounds included (77–88 moves, 10–35 s, most still failing).
- **An exact table for the last four edges in one slice ring** reaches only 3 456 of its 2.8 M
  states. The turns that keep the ring and the other pairs, with inner layers by halves only,
  form a tiny group.
- **So the last edges are finished as people finish them** (the owner's choice, decisions.md):
  `Uw' R U R' F R' F' R Uw`, which swaps one wing between two slots, turned all 24 ways and
  inverted (48 sequences). Each step tries every setup of up to three face turns and takes the
  one that pairs the most edges.
- **The centres come after the pairing.** They are solved with face turns and the 47 sequences
  of up to four turns that keep every pair (found when the tables are built), down an exact
  cost table. Those sequences reach only 58 800 of the 343 000 centre states for any
  arrangement of the pairs on the axes. Sequences of five turns add none, so this is an
  invariant, not a shortage of sequences. The pairing step that leaves the last edges must end
  inside that set.
- **Parity**: OLL as well as PLL, since the finishing sequences move wings between the sets.
  Both are the usual sequences, checked on the solved cube when the tables are built.

The phases and their lengths, mean turns over 30 scrambles (before simplifying):

| Phase | Turns | How |
| --- | --- | --- |
| 1–3: one pair of centres onto `y`, the others onto `x` and `z`, the wings into their sets | 19 | exact tables, almost no search |
| 4: eight edges paired | 11 | two searches over the four-edge table |
| 5: the last edges | 13 | 48 sequences after face-turn setups |
| 6: the centres | 18 | the cost table |
| parity, then the 3×3×3 | 26 | the parity sequences (about half the time); two-phase |

**Measured** (release, `cargo test --release --test solvers -- --include-ignored`): over 30
scrambles, **88.0 HTM mean, 107 at most**, against 232 staged. Over 60 more, every one solved
by reduction. The tables build in about 2.3 s native; a solve then takes a median of 160 ms
and 0.9 s at most. In the browser pane (WASM): the first solve 4.2 s with the tables, the next
0.8 s. A solution played to its end showed "Solved in 108 moves".

The tables: 735 471 + 12 870 + 2 704 156 + 5 880 600 entries for phases 1–4, six of 343 000
for the centres and one cost table per arrangement in use, about 12 MB. The fill scans the
empty entries instead of the frontier once most are filled, which halved the build.

### The 5×5×5, built (2026-11-15)

`solve/reduce5.rs`, the same `Method::Reduction`, picked by `Auto` for the 5×5×5. The
4×4×4's route, with what a 5×5×5 changes, measured on the compiled cube first:

- **The middle centres never move**, since the searches turn only outer blocks. The cube is
  turned once to bring them home, and every goal is the solved cube's: no choice of pair or
  frame, as on the 4×4×4.
- **Two centre orbits** (x-centres and t-centres) in phases 1 and 2, the larger of their two
  tables as the bound. Where that is too weak (one scramble in twenty in phase 1, 12 moves
  deep), a weighted search follows, a third of the smaller distance added.
- **Wing sets and middle edges.** The face turns with `z`'s by halves split the wings into two
  sets of twelve, as on the 4×4×4, and keep the middle edges' orientation. Phase 3 does both.
  After it, every wing that meets its middle edge meets it the right way round (checked on
  random walks before building).
- **Pairing wings onto middle edges**, four of a set at a time, over the 4×4×4's table with
  the partner wing replaced by the middle edge. A whole-cube turn swaps the two sets and keeps
  phase 4's turns, so one table serves both (the build fell from 4.0 s to 2.5 s).
- **The last-two-edges sequence does not finish a 5×5×5.** There it cycles three wings, so two
  wings swapped between tredges cannot be finished one wing at a time; conjugated by wide
  turns it moves four. **The last wings are finished by pure 3-cycles**: commutators of an
  inner slice and a face insertion (as `[r, U' L' U]`), 768 of them, conjugated by turns
  until all 4 048 3-cycles of wing places have their shortest (a shortest-path search over
  the cycles, two turns a conjugation). Each puts two wings home.
- **OLL parity is settled in phase 2.** The wings out of place make an odd permutation only
  after an odd number of wide quarter turns, and only phases 1 and 2 make any, so phase 2's
  goal includes even parity (within 5 M nodes; otherwise the parity sequence fixes it later).
  No PLL parity on an odd cube.
- **The centres after the pairing, the t-centres first.** Sequences of up to six turns that
  keep every tredge: 916 effects on the centres, against 22 of up to four (where the 4×4×4
  had 47). Faces and these reach all 343 000 arrangements of either orbit. Those that keep the
  t-centres (59) reach every x-centre arrangement, but those that keep the x-centres move no
  t-centre, hence the order. The t-centres use the sequences of up to five turns (a sixth of
  the cost table's build for two turns more). Of the ways down the t-centres' table within
  two turns of the shortest, the one leaving the x-centres cheapest is taken: the x-centres
  fell from 39 turns to 28.

The phases and their lengths, mean turns over 10 scrambles (before simplifying):

| Phase | Turns | How |
| --- | --- | --- |
| 1–3: centres onto their axes, wings into sets, middle edges oriented | 30 | two tables each, as the larger |
| 4: twenty wings onto middle edges | 28 | five searches over the four-wing table |
| 5: the last wings | 20 | pure 3-cycles |
| 6: the t-centres, then the x-centres | 17 + 28 | the cost tables, the t-centres chosen for the x-centres |
| the 3×3×3 | 20 | two-phase |

**Measured** (release, `cargo test --release --test solvers -- --include-ignored`): over 30
scrambles, **146.8 HTM mean, 189 at most**, against 373 staged; every one by reduction. The
tables build in about 2.5 s native, the centres' cost tables on the first solve; a solve
then takes about 1.2 s on average (0.3–3 s). In the browser pane (WASM): the first solve
7.4 s with the tables, the next 1.3 s. A solution played to its end showed "Solved in 137
moves".

Short of the 120 the plan aimed for. Where the turns go: the x-centres (28, sequences of five
and six turns only), the last wings (20), the pairing (28). Not chased further yet.

### Spike: the centres from 6×6×6, measured (2026-11-15)

**Result: orbit by orbit with the solved orbits kept by the search does not finish.** Step 3
of the order below, as "The method" above planned it. The spike is
`engine/core/examples/big_centres.rs` (outside the engine's API):

```text
cargo run --release -p twistforge-core --example big_centres -- 6 7
JOINT=1 SCRAMBLES=3 BUDGET=100000000 cargo run --release -p twistforge-core --example big_centres -- 6
```

It solves the centres ring by ring, deepest first. A ring is the orbits that the same depth
of block first moves off a face; its searches turn only blocks no deeper, which leave every
deeper ring solved (a face turn only turns it on its face). The 6×6×6 has one orbit in ring 3
and three in ring 2; the 7×7×7 two in ring 3 and four in ring 2. Per ring, the three phases
of the plan, one exact table per orbit and phase, the largest of the carried orbits' tables as
the bound. A finished solve is checked on the real state, but no scramble got that far, so
that check never ran. The frame is not chosen (every
colour goes home), so lengths are an upper bound for an even cube.

What holds:

- **One orbit alone is as cheap as on the 4×4×4**: 5–7 turns a phase, about 100 nodes. Every
  orbit's tables have the same sizes at every depth of block (735 471, 12 870 and 343 000
  sets; 8, 7–9 and 8–11 turns deep), and build in 1.6 s (6×6×6) and 2.4 s (7×7×7) for all.
- **The rings are independent**, as argued: ring 3 of the 6×6×6 is done in 16 turns.

What does not, phase 1 of the 6×6×6's ring 2 (36 turns to choose from):

| Orbits carried | Turns | Nodes |
| --- | --- | --- |
| 1 | 6.3 | 81 |
| 2 (one kept, one solved) | 9.0 | 6.4 million mean, 8.8 million at most |
| 3 (two kept, one solved) | none found | 300 million, 3 scrambles of 3 |

The three searched together from the start (`JOINT=1`) find nothing in 100 million nodes
either. On the 7×7×7 the two orbits of ring 3 (the 5×5×5's, with one more depth of block) take
7.5 and 8.5 turns in 10–18 million nodes for phases 1 and 2, one search in three past 50
million, and phase 3 with one orbit kept finds nothing in 50 million. Bounding by the sum of
the distances (`SUM=1`, no lower bound) finds less, not more.

Why: a table over one orbit says nothing about what putting an orbit back costs, so the
largest of the tables stays near 8 while the answers are 9, then 11 or more, at 30 to 50
turns a node. A table over two orbits at once is 735 471² entries. This is the 4×4×4's
"pairing three edges at a time does not finish" again.

So the centres from 6×6×6 need one of the two routes the order named, which is the owner's
choice (decisions.md, when made):

- **Centres by bars**, as people solve them: a 1×k strip built on one face, then inserted,
  the other strips kept by where they are parked, not by a search. Short searches over a
  few pieces each; the lengths are to be measured.
- **Staged centres, reduction for the edges only**: the centres by the pure 3-cycles the
  staged solver has (the long part of its 680 turns on the 6×6×6), then pairing per wing orbit
  with the 5×5×5's four-wing table and 3-cycles. Less new code, and a smaller gain.
- A third, from this spike: **the first orbit of each ring by search (16 turns), the others
  by 3-cycles that are pure on the centres only**, which is the plan's own fallback made the
  rule. **The owner chose this one** (decisions.md, 2026-11-16); it is built, below.

### The centres from 6×6×6, built (2026-11-16)

`solve/centres.rs`, behind the same `Method::Reduction`, which `Auto` now picks from 6×6×6 too.
Only the centres are reduced so far: the corners (and middle edges) follow by the corner table
or two-phase, and the wings by pure 3-cycles, as the staged solver does them.

- **One orbit of each ring by search**, deepest ring first, down the three exact tables of the
  spike (no search is needed for one orbit: every step is one closer). It is the orbit of its
  ring whose 3-cycles are longest.
- **Wing parity in phase 2.** A quarter turn of a block as deep as the ring is odd on the wings
  of its deepest slice, and no shallower turn is. Phase 2 is the last with such turns, so its
  table carries that wing orbit's parity and ends with it even. After the last ring every wing
  orbit is even, and there is no parity stage, whose inner slice turns would undo centres.
- **The other orbits by 3-cycles pure on the centres only.** Commutators `[x y x⁻¹, z]` of
  outer blocks and single inner slices (a slice is two block turns) whose halves meet in one
  centre place: with wide turns the shortest is 8 block turns for the outermost orbit, 10 or
  12 for the deeper ones (measured on 6, 7 and 8). Conjugated by block turns, cheapest first, until all 4 048 3-cycles of
  an orbit's places are covered, or the solver does not offer itself. An odd cube's middle
  rows need its middle slice, which a commutator turns back. Each step takes the cycle that
  places the most centres, then the shortest.
- **The frame.** An odd cube is turned so its middle centres are home. An even cube is taken
  as it is, and after the centres its reference corner is brought home by face turns (a
  search over the 24 ways a corner lies) so the corner table applies.

**Measured** (release, `cargo test --release --test solvers -- --include-ignored`, HTM, 10
scrambles for 6 and 7, 3 above), every scramble answered by it:

| | Centres first | Staged | First solve, with tables |
| --- | --- | --- | --- |
| 6×6×6 | 449 mean, 484 at most | 683 | 0.6 s |
| 7×7×7 | 639 mean, 672 at most | 905 | 0.8 s |
| 8×8×8 | 970 | 1 348 | 1 s |
| 9×9×9 | 1 234 | 1 707 | 1 s |
| 10×10×10 | 1 644 | 2 210 | 2 s |

Not measured: the browser (WASM), and the bridge check's 7×7×7 sample, whose answer is now
this solver's and no longer the 777 moves recorded under "Results". These lengths are with
the wings still by pure 3-cycles; with the edges paired they are in the next section.

### The edges from 6×6×6, built (2026-11-16)

`solve/edges.rs`, after the centres, still `Method::Reduction`. With it the cubes from 6×6×6
are reduced in full: centres, edges paired, then the 3×3×3 by two-phase.

- **The centres stay solved.** A face turn keeps them and moves whole edges. A single inner
  slice carries a strip of centres from each of the four faces round its axis to the next;
  while it is turned away those faces may turn, as long as each is back where it was before
  a slice turns again. When the slice is back, so are the centres. That is how people pair
  edges: slice, replace an edge by face turns, slice back.
- **One wing orbit at a time**, with the faces and that orbit's own two slices per axis, which
  leaves every other orbit's pairs alone.
- **Paired with an anchor.** An odd cube's wing with its edge's middle piece; an even cube's
  with the first orbit's wing on the same side of the edge, and in the first orbit with the
  edge's other wing. Where the wing belongs for each way its anchor lies is read off the cube
  in its 24 positions.
- **A sequence's effect.** A sequence `M` under the rule, with `W` its face turns alone, is
  `C = M W⁻¹` then `W`: `C` moves only a few wings of this orbit and `W` changes no pair, so
  `M` pairs what `C` pairs. A face turn `P` before `M` has the effect `P C P⁻¹` and costs one
  turn, with nothing to undo after.
- **The library**, built once per orbit: every sequence up to 9 turns (a face turn one, a
  slice two; 8 leave 3-cycles missing) by its effect, the shortest for each, effects of up to
  6 wings; then one face turn before each, and before 3-cycles as many as it takes to have all
  4 048: 13 110 enumerated effects and 118 834 in all for each orbit of the 6×6×6. A step
  takes the effect that pairs the most wings for its length. Since every 3-cycle is there and
  the centres left the orbit even, a step always exists.
- **The 3×3×3** read by `Skeleton` and solved by two-phase. On an even cube, first the
  sequence that swaps two edges where they are odd against the corners.

**Measured** (release, `cargo test --release --test solvers -- --include-ignored`, HTM, 10
scrambles for 6 and 7, 3 above), every scramble answered by it:

| | Reduced | Centres only | Staged | First solve, with tables |
| --- | --- | --- | --- | --- |
| 6×6×6 | 309 mean, 323 at most | 449 | 683 | 1 s |
| 7×7×7 | 517 mean, 527 at most | 639 | 905 | 1 s |
| 8×8×8 | 775 | 970 | 1 348 | 2 s |
| 9×9×9 | 1 037 | 1 234 | 1 707 | 2 s |
| 10×10×10 | 1 390 | 1 644 | 2 210 | 3 s |

Later solves take 0.2 to 0.5 s. Where the turns go on a 6×6×6: about 190 for the centres,
about 120 for the edges and the 3×3×3.

Tried on the way: a search at every step instead of the library (6 s a solve, 2 scrambles in
10 out of nodes on the last wings); two face turns before each effect (699 190 effects, 303
instead of 309); none (321); effects of at most 4 wings (327).

**In the browser pane (WASM)**, a scramble from the Play page, solved and jumped to its end,
"Solved" each time:

| | First solve, with tables | The next | Lengths (HTM) |
| --- | --- | --- | --- |
| 6×6×6 | 2.1 s | 0.4 s | 321, 321 |
| 7×7×7 | 1.5 s | 0.2 s | 512, 503 |
| 10×10×10 | 3.4 s | 0.3 s | 1 356, 1 411 |

These browser figures are from before "Centres several at a time", below, and were not
taken again. The WASM build is 1.86 MB (not compressed). Not measured: the solver worker's memory with
the libraries (a few megabytes an orbit), a real phone, and the bridge check's 7×7×7 sample
through the server.

### Centres several at a time (2026-11-16)

With the edges paired, the centres were the longest part: about 190 of 309 turns on the
6×6×6, and more of it on bigger cubes. Two changes in `solve/centres.rs`:

- **Combined commutators.** The same `[x y x⁻¹, z]`, kept where its halves meet in two to
  four centre places instead of one: a 3-cycle at each, in one orbit or several, for the
  length of one. A wide turn carries a bar of centres, so this is where "centres by bars"
  comes in, as more entries in the same library.
- **One loop over all orbits.** After the searches, each step takes, of every orbit's
  3-cycles and every combined commutator, the one that puts the most centres on their faces
  for its length; a centre taken off its face counts against it.

A commutator of two middle slices of an odd cube is left out: it leaves the middle centres
turned (the 7×7×7 fell back to commutators until it was).

**Measured** (release, HTM, 10 scrambles for 6 and 7, 3 above), every scramble by reduction:

| | Now | 3-cycles only | Staged | First solve, with tables |
| --- | --- | --- | --- | --- |
| 6×6×6 | 285 mean, 306 at most | 309 | 683 | 2 s |
| 7×7×7 | 445 mean, 470 at most | 517 | 905 | 2 s |
| 8×8×8 | 637 | 775 | 1 348 | 3 s |
| 9×9×9 | 877 | 1 037 | 1 707 | 3 s |
| 10×10×10 | 1 134 | 1 390 | 2 210 | 4 s |

Halves meeting in up to eight places give 281, 435, 619, 821, 1 126 at up to twice the
time, and up to sixteen 277, 435, 622, 847, 1 109 at 17 s for the 10×10×10's first solve:
four is kept. Not measured again: the browser (WASM).

### Order

1. **4×4×4.** Centres in three phases, pairing, both parities, the 3×3×3. Target: about 60
   moves (HTM, the outer block turn metric), against 232; under a second in the browser,
   tables included.
2. **5×5×5.** Two centre orbits searched together, tredges (two wings onto each middle edge),
   OLL parity per wing orbit. Target: about 120, against 373.
3. **Spike: N ≥ 6 centres.** Orbit-by-orbit centres on the 6×6×6 and 7×7×7, measured on
   lengths and nodes, before the rest is built. If it falls short, the alternative is the
   staged order with reduction only for the edges, or centres by bars (a 1×k strip built on one
   face, then inserted), as people solve them. Either way, the decision goes in decisions.md.
4. **6×6×6 to 10×10×10.** Centres as the spike decides, pairing per wing orbit, parity per wing
   orbit on even sizes. Target: a few hundred moves on a 7×7×7, against 911, and under the
   staged solver everywhere. Where reduction comes out longer for some size, `Auto` keeps
   staged there.

### The oracle

As now: every answer is checked by look before it is returned. The tests solve 2 to 10 by every
method that applies, with bounds on length (`solve/mod.rs`, `tests/solvers.rs`), and add:

- the parity sequences checked on the solved puzzle for every even size (step 3 above);
- the reduced state read as a 3×3×3 and back, and the solved 3×3×3 for a solved big cube;
- each stage's postcondition after random-move scrambles (centres one colour per face; then
  every edge paired with the centres kept; then a 3×3×3 state with even parity);
- the lengths table above re-measured, with Auto, Staged and Commutators side by side, and the
  WASM timing in the browser pane;
- through both bridges, the 7×7×7 sample giving the same answer (the searches stop on node
  counts, never on a clock).

### Open, for the owner

- **Shorter 4×4×4 solutions.** 88 is what the finisher gives. A meet-in-the-middle search for
  the last edges on the server (about 100 MB) could bring it to 65–75. Not started.
- **A shorter 5×5×5.** 147 against a plan of 120. The x-centres and the last wings are where
  the turns go; a search over both centre orbits at once, or 3-cycles chosen with the pairing,
  could cut them. Not started.
- **The 6×6×6 and up.** Two wing orbits and more centre orbits each. The 5×5×5's pieces carry
  over: the four-wing table per wing orbit, the pure 3-cycles, the centre sequences found by
  enumeration. Built by another route ("The centres from 6×6×6, built", "The edges from
  6×6×6, built", "Centres several at a time"). What is left there: conjugates of the
  combined commutators (a setup turn before a bar), which the library does not hold yet.
- **Megaminx family.** The same idea (centres, then edges, then a Megaminx) would shorten the
  Gigaminx to Petaminx a lot (m4-plan.md, "Still not done"). It is not part of this plan.
