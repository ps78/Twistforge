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
