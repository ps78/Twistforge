# Decision log

Append-only. Newest entry at the bottom. Each entry gives the date, the decision, and the reason. A
later entry can overturn an earlier one, but never edits it.

---

## 2026-11-06 — Project started

- **Name: Twistforge.** "Twist" for the puzzle family, "forge" for the builder, which is what
  sets the project apart from a cube simulator.
- **One general puzzle model.** Every puzzle (cubes, cuboids, Pyraminx, Megaminx, bandaged, custom)
  is a definition: a solid, axes with an order, cut planes. A geometry compiler turns it into
  pieces, stickers, orbits and moves. Families are generators of definitions, not code paths. Why:
  the builder studio and custom mechanisms need it anyway, and building it first means every
  feature works on every puzzle.
- **"Solved" is derived from appearance**, not hard-coded. Why: shape mods and picture cubes change
  which pieces are interchangeable and which orientations matter, and the builder exists to make
  those changes.
- **Stack, proposed:** C#/.NET 10 engine built natively and to WASM; React + TypeScript + Vite PWA;
  Three.js renderer; manifold-3d for CSG; ASP.NET Core host for the optimal solver. Why: it matches
  the owner's other projects (MultiSudoku already ships a .NET WASM engine). **The engine language
  is still open** (design.md, open decision 1) and will be settled by an M1 benchmark spike.
- **"Banded cubes" is read as bandaged cubes** (fused pieces) until the owner says otherwise.
- **The repository starts private** on GitHub (`ps78/Twistforge`). License to be decided.

## 2026-11-06 — The engine and solvers are Rust

- **Decided: Rust** for the engine and every solver, as one Cargo workspace built to WebAssembly
  (browser worker) and natively (a `cdylib` for the host, plus a CLI). This settles open decision 1
  of the first entry. C# stays for the ASP.NET host, React + TypeScript for the front end.
- **Why:** solver speed is the point, and much of the solving runs in the browser. MultiSudoku's
  measurements of its C# engine in WASM were about 11.5× slower than native interpreted and
  2–3.5× with AOT, at 2–3.4 MB over the wire, single-threaded. Rust runs at about 1.2–2× of
  native in WASM, ships in a few hundred KB, has browser threads (with cross-origin isolation),
  and is at least as fast natively. TypeScript was ruled out by the owner for speed.
- **The host calls the engine in-process** through a narrow C ABI (JSON in and out, solve jobs by
  handle; bindings by `csbindgen`). A separate Rust solver service is the fallback if long optimal
  solves misbehave in-process (design.md, open decision 1).
- **Cost accepted:** a second backend language that is new to the owner, and three toolchains in CI.
  M0 proves both bridges before any engine code is written.

## 2026-11-06 — What the earlier solver projects contribute

- **Reviewed** `../PermutationPuzzleSolver` (2023), `../PermutationPuzzle` (2020) and the fork
  `../RubiksCube-TwophaseSolver`. Summary in design.md, "The owner's earlier work".
- **No code is carried over as-is.** It is C#, specific to the 2×2/3×3 and unfinished, and the
  engine is Rust now. Its techniques carry over: move pruning, 4-bit tables, permutation ranking,
  depth-first builds of huge tables, Kociemba coordinates, the 48 symmetries.
- **The old optimal 3×3 is the baseline to beat.** It took 42 s for a 15-move scramble and over
  9 min for a 16-move one, with about 5.4 GB of Korf tables. Why it matters: the "seconds" target
  needs allocation-free search, symmetry-reduced tables and better table design together. Faster
  code alone will not get there.
- **The old pattern databases become test data.** Their per-depth distance distributions must be
  matched exactly by the Rust table builder.
- **The Kociemba fork is GPL-3.0**, so it is reference only unless the project chooses the GPL.

## 2026-11-06 — Solver service, from scratch, licence later

- **The native engine runs as its own service**, not inside the ASP.NET host. This overturns the
  in-process (`cdylib` + P/Invoke) choice of the previous entry. It is a Rust `axum` service in its
  own container, reachable only from the host over the internal Docker network, with a small
  job-shaped HTTP/JSON API (start, progress over server-sent events, cancel). Why (owner's choice):
  optimal solves hold gigabytes and saturate the CPU for long stretches. A process of its own
  isolates that, can be restarted or moved to a bigger machine on its own, and needs no C ABI or
  per-platform native library in the host.
- **Everything is written from scratch.** No code is copied from the earlier solver projects or
  from MultiSudoku/SabaiThai. They are read for ideas, measurements and test data only. This
  replaces "port from MultiSudoku" in AGENTS.md. General-purpose third-party libraries are still
  used.
- **The licence is decided when the repository goes public.** Until then it stays private and
  unlicensed. Since nothing is copied, the GPL of the Kociemba fork constrains nothing.
