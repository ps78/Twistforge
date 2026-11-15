# M3 plan — solve a cube

**Status: 2026-11-06, built, except true N×N reduction.** Milestone M3 of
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
| `engine/core/src/solve/reduce.rs` | True reduction for the 4×4×4 (2026-11-15): centres, edges paired, the last edges by sequences, then two-phase. |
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

**Status: the 4×4×4 is built (2026-11-15), by a different route than planned below; see "The
4×4×4, built". The 5×5×5 and up are still solved in stages.** The last line of M3. The staged solver gives 232 moves (HTM)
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
- **The 5×5×5 and up.** The same route needs a second pair of wing sets per wing orbit, tredges
  (two wings onto each middle edge) and more centre orbits. The finisher sequence and the
  pair-keeping centre sequences carry over.
- **Megaminx family.** The same idea (centres, then edges, then a Megaminx) would shorten the
  Gigaminx to Petaminx a lot (m4-plan.md, "Still not done"). It is not part of this plan.
