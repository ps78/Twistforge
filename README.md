# Twistforge

**Forge any twisty puzzle, then scramble it, solve it, turn it.**

A workshop for Rubik's-Cube-style permutation puzzles, built on one general puzzle model instead
of a list of special cases:

- **Play** cubes from 2×2×2 to 10×10×10, n×m×k cuboids, Pyraminx and Megaminx in several sizes,
  octahedra and icosahedra turned by faces or by vertices, bandaged cubes, the Skewb and Skewb
  Ultimate, Mirror Blocks, Meffert's Pocket Cube, the Square-2 and Meffert's Ghost Hedgehog, in a
  realistic 3D view.
- **Solve** any of them efficiently, and the small ones (2×2×2, 3×3×3, Pyraminx, Skewbs, Pocket
  Cube) optimally.
- **Scan** a physical puzzle with the device camera and have it solved.
- **Build** new variants in a studio: reshape the outer surface, project images onto it, and,
  optionally, design new mechanisms and export printable pieces.

**Status:** milestones M0 (the skeleton), M1 (the engine core for cubes), M2 (play a cube) and M3
(solve a cube) are built, and M4 (all families) is started with the Pyraminx from 3 to 10
layers (the classic solved optimally, the rest by commutators) and the Megaminx, Gigaminx,
Teraminx and Petaminx (by commutators), then the octahedra (the Skewb Diamond and FTO family,
Trajber's Octahedron and bigger) and icosahedra, all solved by commutators, and the
shape-shifting cuboids (2 to 10 cubes per side; a layer turns by a quarter unless that would
turn an inside face outward, so a 2×2×4 or 4×4×6 changes shape and a longer tower does not, and
a layer carries along the pieces held only through it) and the
cube-shaped cuboids with squashed layers (3×3×9, 3×3×9 II, 3×3×5), solved shape first and then
colours (every size on the scrambles tried, but about one 2×4×6 scramble in twenty-five; where some turns are never blocked, as on the
4×4×6 and the 3×3×9s, by solving the puzzle those turns make), and a bandaged 3×3×3 (one free corner, every other piece fused), solved
optimally, and the Skewb and Meffert's Skewb Ultimate, solved optimally, and Mirror Blocks (a 3×3×3 off its
centre, told apart by size, solved by the cuboid solver), and Meffert's Pocket Cube (big cubes
fused round a corner of small ones, off its centre, solved optimally), the Square-2, and Meffert's
Ghost Hedgehog (a 3×3×3 in a cylinder, solved with two layers off the grid so that only one axis
turns until they are turned back; solved through the 3×3×3 state where every layer turns), all
playable on the same page: the three toolchains, both engine bridges, Docker Compose and CI; an
engine that compiles any N×N×N from 2 to 10 from its geometry, applies and names its moves, and
counts its states exactly as published; a Play page where any of those cubes can be turned in 3D
by dragging, by keys or by typed notation, scrambled, undone and reset; and solvers for all of
them, played back move by move: the 2×2×2 optimally, the 3×3×3 by two-phase in about 20 moves,
anything by commutators, and big cubes in stages. True reduction for big cubes (much shorter
solutions) is the part of M3 still to come. Read [docs/design.md](docs/design.md) for the design
and the milestones, and [docs/decisions.md](docs/decisions.md) for what has been decided and why.

## Run it

Three PowerShell scripts at the repository root start, stop and inspect everything. They run in
Windows PowerShell 5.1 and in PowerShell 7, and are safe to re-run.

| Command | What it does |
| --- | --- |
| `.\start.ps1` | Builds the images and starts the whole stack in Docker Compose: host, solver service and PostgreSQL. The app is at http://localhost:8080. Starts Docker Desktop if needed, and creates `.env` with a random database password on first use. |
| `.\start.ps1 -Local` | Builds and runs the solver (127.0.0.1:8091) and the host (http://localhost:5180) natively in the background, without a database. For development; needs the Rust, .NET and pnpm toolchains ([engine/README.md](engine/README.md)). Logs go to `.run\`. |
| `.\status.ps1` | Shows the Compose containers and the local processes, and the host's health report for each: whether it reaches the solver (and its engine version) and the database. |
| `.\stop.ps1` | Stops both: `docker compose down` (the database volume is kept) and the local processes. |

Options:

- `start.ps1`: `-NoBuild` starts what was built last time, `-Open` opens the browser.
- `stop.ps1`: `-Docker` or `-Local` stops only that half, `-RemoveData` also deletes the database
  volume.
- `status.ps1`: `-Logs` adds the last lines of every log.

The two modes use different ports, so they can run side by side. `stop.ps1` only stops this
repository's own processes; anything else on port 5180 or 8091 is reported and left alone.

```powershell
.\start.ps1
```

```powershell
.\status.ps1
```

```powershell
.\stop.ps1
```

To check a running Compose stack end to end, as CI does, run `tools/smoke/compose-smoke.sh` from Git
Bash. For working on one part at a time (the Vite dev server, a single test suite), see the READMEs
of [engine/](engine/README.md), [server/](server/README.md) and [ui/](ui/README.md).

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md): free for personal and other non-commercial use.
