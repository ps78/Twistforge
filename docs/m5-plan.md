# M5 plan: the optimal 3×3×3

Started 2026-11-16, on the owner's "start M5" after the cuboid gaps were closed. The milestone
(design.md, "Milestones"): **table generation (CLI), server solve jobs with progress and cancel;
measure on target hardware.** The design's target (design.md, "Optimal solver"): a typical
random state in **seconds**, the rare 20-movers in a minute or so, on a desktop-class machine,
against the owner's earlier Korf solver's 42 s for a 15-mover and 9 min 18 s for a 16-mover.

## What is already there

- **Jobs.** The solver service (`engine/service`) runs any `JobRequest` as a job: `POST /solve`,
  progress as server-sent events, `DELETE` to cancel. The host forwards `/api/solve/*` and the
  front end has a runner for it (`ui/apps/twistforge/src/engine/serverRunner.ts`). M5 adds no
  new transport; it adds a solver worth sending there.
- **Coordinates.** Two-phase (`solve/twophase.rs`) reads the 3×3×3's corner twist, edge flip,
  slice positions and permutations off the compiled puzzle and builds every move table by
  applying the compiled turns. The optimal solver does the same; no hand-written cube model.
- **Methods.** `Method::Optimal` exists and means "known to be as short as possible, in the
  half-turn metric"; the 3×3×3 does not offer it yet.

## The solver

IDA\* over the eighteen face turns, with move pruning (no face twice in a row, opposite faces in
one order), and as its estimate the largest of four exact lower bounds:

1. **Phase 1 seen along each axis, three times.** Kociemba's phase-1 coordinate (corner twist ×
   edge flip × slice positions, 2 187 · 2 048 · 495 ≈ 2.2 × 10⁹) measures how far a state is from
   `⟨U, D, R2, L2, F2, B2⟩`; any solution must get there first, so its exact distance is a lower
   bound. The same holds for the subgroups along the R–L and F–B axes. The state seen along
   another axis is the state conjugated by a whole-cube rotation that takes that axis to U–D;
   conjugating a move by it is relabelling it, so one move table serves all three frames and the
   search carries three sets of coordinates.
2. **The corners**: corner permutation × twist, 40 320 · 2 187 = 88 179 840 states, an exact
   distance table. The owner's earlier solver has the same table (`corners3x3x3.bin`); its
   distribution by depth is the oracle.

**Symmetry.** The phase-1 table is folded by the eight rotations that keep the U–D axis: the
flip × slice coordinate (1 013 760) is replaced by its class under them and the symmetry that
reaches it, and the twist is conjugated by that symmetry. About 127 000 classes × 2 187 ≈ 280
million entries, at 4 bits about 140 MB, where the unfolded table would be 1.1 GB. The
reflections that would halve it again are not compiled turns, so they wait.

Both tables come from applying the compiled turns; conjugation by a rotation is computed by
applying the whole-cube turn, the state, and the inverse turn, as transforms of the engine's own
orbits.

### Why this and not Korf or H48

- Korf's edge tables (the old solver's 2.5 GB 8-edge tables) are weaker per byte than the
  phase-1 coordinate seen three ways, which mixes corners and edges.
- H48 (nissy) is the strongest known, and the most intricate. This design reaches the same
  structure (coordinates, symmetry, several frames) with less, and is measured first; H48's ideas
  are the upgrade where the measurements fall short.

## Where it runs

- **Not in the browser.** The tables are 180 MB and take minutes to build; optimal 3×3×3 solves
  are server jobs. The Play page offers "optimal" for the 3×3×3 through the service and keeps
  two-phase local.
- **The engine core stays without threads.** The search splits into independent subtrees (the
  first moves); a driver behind a cargo feature (`threads`, on for the service and the CLI, off
  for WASM) runs them on every core and stops all of them at the first solution of the current
  depth. Progress is the depth reached; cancel reaches every thread.
- **Tables are files.** `twistforge tables` builds them and writes them with a header (format
  version, sizes, checksum); the service loads them from a directory at start (`TWISTFORGE_TABLES`)
  and builds and saves them there once where they are missing, so a fresh container works.
  The core reads and writes bytes, not files.

## Order

1. **Core: coordinates, symmetry and tables.** The phase-1 coordinates in three frames, the
   symmetry classes, both tables, serialised. Oracle: the corner table's distribution against
   the old solver's file and Korf's published counts; the phase-1 table's against Kociemba's
   published phase-1 distribution; the class count.
2. **Core: the search**, single-threaded, then split into subtrees. Oracle: optimal lengths
   known from the literature (the superflip is 20; two-phase never shorter; random scrambles of
   n ≤ 10 moves never longer than n), every answer checked by look.
3. **CLI**: `twistforge tables` and `twistforge optimal <scramble>`, with timings.
4. **Service and front end**: tables loaded at start, the 3×3×3's `optimal` method run there,
   the Play page's choice.
5. **Measurements**: random states on this machine (i7-11800H, 16 threads, 32 GB), against the
   old solver on the same scrambles; then the target hardware (open decision 3), which needs the
   owner.

## The oracle

As always, every answer is checked by look before it is returned. Beyond that:

- table distributions as above; the class count of the symmetry folding;
- the superflip and other positions with published optimal lengths;
- no answer longer than the scramble that made the state, nor than two-phase's;
- the parallel driver and the single-threaded search give the same length.

## Built so far (2026-11-16)

Steps 1 to 4 of the order: the solver (`engine/core/src/solve/optimal.rs`, tests in
`core/tests/optimal.rs`), `twistforge tables`, the service loading or building the tables at start
(`engine/service/src/tables.rs`, `GET /health` → `optimal`), the Docker volume, and the Play page's
"Optimal" button for the 3×3×3, checked in the browser: progress by depth, Cancel reaching the
service, a 14-mover answered optimally in under 3 s.

**Measured** (i7-11800H, release): tables built in 25 s (183 MB file, read back in 1.4 s); about a
million nodes a second on one thread, about 6× that on 16. 14-movers 0.1–0.2 s, 15-movers
0.4–1.6 s, 16-movers 11–16 s on one thread and about 2 s on 16. Each move deeper costs about
13×: a random state (17–18 moves) takes minutes on 16 threads (one was still at 18 moves after
110 s). The old Korf solver took 9 min 18 s for a 16-mover.

### The strong table (2026-11-16)

On the owner's "build it": the phase-1 coordinate with the slice edges' **order** as well
(11 880 values instead of 495), folded by the same eight rotations into 3 044 504 classes: 6.66
billion entries, 3.3 GB at 4 bits, 3.4 GB on disk with the corner table. The distance to `G1`
with the slice edges home is longer (most entries 10–12, where the standard table's are 9–10),
so the search cuts off far more. Both strengths stay ([`Strength`](../engine/core/src/solve/optimal.rs)):
the service uses `strong` unless `TWISTFORGE_OPTIMAL=standard`.

What made it buildable:

- **Conjugation without allocating** (`Conj`): the position map and the twist offsets of each
  rotation and its inverse, as arrays, checked against conjugating by the turns. The classes of
  24 million flip × slice coordinates need 195 million conjugations.
- **Tables filled on every core**: each level of the breadth-first fill split into ranges of
  classes; entries are atomic bytes, set only where unset, so two threads reaching one entry
  count it once. The standard tables now build in a few seconds.
- **Streamed files** (`write_to`, `read_from`): 3.4 GB is never copied whole beside the tables.
  The format is version 2 (the strength in the header, the checksum at the end); the file name
  carries the strength (`optimal333-strong-v2.bin`).

**Measured** (i7-11800H, release):

| | Standard (180 MB) | Strong (3.4 GB) |
| --- | --- | --- |
| Tables built, every core | 4–5 s | 53 s, 118 s with the file written |
| Tables read | 1.4 s | 6 s |
| 16-movers, one thread | 11–16 s | 0.6–0.8 s |
| 17-movers, 16 threads | about 30 s | 1.7–4.7 s |
| 18-movers, 16 threads | several minutes (98 s, and one still searching after 110 s) | 16–60 s, median about 35 s |

Eight seeded random-move scrambles of 40 moves: two 17-movers, six 18-movers, as random states
are. The same 18-mover took 98 s with the standard table and 16 s with the strong one.

**Still open, for the owner**: the "seconds" target for random states. The next steps, in order
of gain per effort: the inverse state's bounds beside the state's (Korf's dual lookup), the
reflections (half the table again, or the same memory for more), and H48's coordinates. And the
target hardware: the strong tables need about 4 GB of memory; a 4 GB Pi would take the
standard ones.

### The dual lookup (2026-11-17)

On the owner's pick of the first of those steps. A state and its inverse are equally far from
solved, so the four bounds read off the inverse bound the state as well (Korf). No coordinate's move
table follows the inverse (a move on the state is a move on the inverse from the other side), so
the search carries it whole, as arrays in each of the three frames, twenty bytes moved per move
(`Inverse::after`), and looks it up only for a child the state's own bounds keep. The table format
is unchanged.

**Oracle**: the inverse carried is the state the scramble undone reaches, in every frame and after
every move (`the_inverse_carried_is_the_scramble_undone`, `every_frame_follows_the_state_move_by_move`);
with the lookup off the answers are as long and the nodes no fewer
(`the_dual_lookup_changes_the_nodes_not_the_lengths`); every answer is checked by look as before.

**Measured** (i7-11800H, release, strong tables, 16 threads, the eight seeded 40-move scrambles of
the strong table's measurement; `DUAL=off` in the example for the second column):

| Seed | Length | Dual lookup | Without | Nodes with / without |
| --- | --- | --- | --- | --- |
| 0 | 18 | 13.8 s | 15.8 s | 41 M / 79 M |
| 1 | 18 | 36.7 s | 48.2 s | 109 M / 244 M |
| 2 | 18 | 37.0 s | 43.7 s | 105 M / 215 M |
| 3 | 18 | 18.0 s | 23.1 s | 51 M / 110 M |
| 4 | 18 | 47.7 s | 58.2 s | 148 M / 293 M |
| 5 | 17 | 1.4 s | 1.7 s | 3.5 M / 6.6 M |
| 6 | 17 | 4.0 s | 4.6 s | 12 M / 22 M |
| 7 | 18 | 22.7 s | 29.2 s | 52 M / 108 M |

Half the nodes, but a fifth less time in all (181 s against 225 s): 18-movers now 14–48 s, median
about 30 s. On one thread with the standard table the gain is smaller still (5–10 %).

**Why so little for half the nodes.** The search's time is its table lookups, about 30–40 ns
each (counted with temporary probes, then removed), not its nodes. The children the inverse cuts
off have each already paid for the state's own four lookups before the inverse's, and the subtrees
they would have grown are small: the state's own bounds would have cut them a level or two later.
So lookups fall by about 30 % where nodes fall by half. Tried and dropped, none measurably better:
looking the inverse up only where the state's bound is at the limit, or only with seven or more
moves left (the strong table leaves hardly any node below that); issuing the three frames' loads
together so that their misses overlap; only the first frame's inverse (fewer lookups, more nodes,
slower). Moving the inverse costs nothing measurable: carried and never looked up, the search is as
fast as before.

**Still open**: the "seconds" target. The dual lookup was the cheapest step and gives a fifth;
what is left needs fewer lookups per node, not fewer nodes: the reflections (a table twice as
strong in the same memory), then H48's coordinates.

### The reflections (2026-11-17)

On the owner's choice, after the dual lookup: fold the phase-1 table by the sixteen symmetries that
keep the U–D axis (the eight rotations, each with or without a reflection) instead of the eight
rotations. The aim is memory, not speed: the same distances, each held once instead of twice.

**The reflection is found, not written.** No turn of the puzzle is a reflection, so it cannot be
read off whole-cube turns as the rotations are (`Optimal::mirror`). Each position goes to the one
whose piece lies in the mirrored layer across the plane's axis and the same layers along the other
two (read off the compiled pieces); the twist and flip it adds are searched for over the 3⁷ and 2¹¹
ways, and exactly one way takes every face turn to a face turn. A reflection reverses the order of
a corner's stickers, so `Conj` gained a sign on the twist, and a composition (`Conj::then`) for the
sixteen. The table indexes the twist conjugated on its own, which is right only if what the
reflection adds does not depend on where the corners are; it does not (checked below). The table
format is 3: a file of format 2 is refused and built again.

**Oracle**:

- the standard flip × slice coordinate folds into **64 430 classes, Kociemba's published count**
  for the same sixteen symmetries, and the table read back over all 2.2 × 10⁹ coordinates still
  gives his phase-1 distribution;
- the reflection is its own inverse, takes R to L' and U to U' (each turn the other way, about the
  same axis), and reflecting a state is making the reflected moves (30 random sequences);
- composing two symmetries is conjugating twice; every state's sixteen images share one entry, of
  either strength (50 and 30 random states);
- a single-threaded search visits **exactly as many nodes** as with the eight-way tables, on both
  strengths (seven solves, 228 629 to 1 440 043 nodes each, all equal): the same distances.

**Measured** (i7-11800H, release):

| | Standard | Strong |
| --- | --- | --- |
| Classes | 64 430 (was 127 166) | 1 523 864 (was 3 044 504) |
| File | 115 MB (was 183 MB) | 1.71 GB (was 3.37 GB) |
| Built and written, every core | about 2.5 s | 62 s (was 118 s) |
| Read | | 3.7 s (was 6 s) |
| 18-movers, 16 threads | | 13–48 s, as before |

Speed is unchanged, as expected: the same lookups into a smaller table that is just as far out of
the cache. Docker's default memory limit for the solver goes from 5 GB to 3 GB.

**What it changes for hosting** (open decision 3): the strong tables now need about 2 GB, so a 4 GB
Pi could hold them. Not measured on a Pi; the search there will be slower by its cores and memory.

**Still open**: the "seconds" target. Neither the dual lookup nor the reflections make a lookup
stronger; that is H48's coordinates, or a bigger table in the memory the reflections freed.
