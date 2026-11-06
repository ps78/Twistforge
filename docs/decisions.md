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

## 2026-11-06 — M0: the skeleton, and what it settled

Built: the Cargo workspace (`core`, `wasm`, `service`, `cli`), the .NET solution (host + tests),
the pnpm workspace (the PWA + `@twistforge/engine`), Docker Compose with three containers, and CI.
Verified locally: the same request answered identically through both bridges, cancellation through
both, and the Compose smoke test (`tools/smoke/compose-smoke.sh`). No `m0-plan.md` was written; the
milestone was small enough that this entry is its record.

- **The M0 engine call is a job, not a ping:** breadth-first enumeration of the group generated by
  some permutations (`core/src/enumerate.rs`). Why: a trivial call would prove only that bytes
  arrive. This one has progress, takes seconds on S₁₀ (3 628 800 states), can be cancelled and has a
  checkable answer, so the job shape every solver will use (start, progress, final event, cancel)
  was proven through both bridges before any solver exists. It is a brute-force reference, not the
  way group orders will be computed (Schreier–Sims, M1).
- **The wire format lives in one file**, `core/src/protocol.rs`, and its tests pin it. Requests are
  tagged by `kind`, events by `type` (`progress`, then one of `done` / `failed` / `cancelled`),
  fields camelCase. The TypeScript types in `ui/packages/engine/src/protocol.ts` follow it by hand.
  Bad input is a `failed` event, never a panic or a bridge error.
- **The engine has no clock.** `wasm32-unknown-unknown` has none, so `elapsedMs` is added by each
  bridge, and cancellation is the progress callback answering "stop". The engine has no threads of
  its own either; parallelism, when it comes, belongs to the callers (`rayon` in the service).
- **Browser cancellation is terminating the worker.** A running WASM job cannot read messages, so a
  job gets a worker of its own and Cancel ends it. A shared flag (cross-origin isolation is already
  on) is the gentler option once a job must keep state after cancelling.
- **Open decision 1 stays open.** The host forwards `/api/solve/*` through three thin endpoints,
  not a proxy route, because they cost nothing and leave room for auth and rate limits. They copy the
  JSON and the event stream verbatim and never parse it. An unreachable service is a 502; a request
  over 1 MB is refused before the service sees it.
- **The service keeps a finished job's final event for 10 minutes**, so a late or reconnecting
  reader still gets the answer (EventSource reconnects by itself). Running jobs are capped at the
  core count; the rest queue.
- **"Three containers" was read as host, solver and PostgreSQL.** The database is started and
  health-checked (`/api/health` reports it), but nothing is stored yet. Owner: say so if the third
  was meant to be something else (the tunnel, say); dropping `db` is a two-line change.
- **Two Docker networks.** `internal` (no route out, no published ports) holds the solver and the
  database; the host is on it and on `edge`, and publishes only `127.0.0.1:8080`. The smoke test
  fails if the solver or database ever publishes a port.
- **Cross-origin isolation from day one.** The host (and the Vite dev server) send COOP/COEP on every
  response, so threads are possible the day the engine wants them, and anything cross-origin that
  would break isolation is noticed now rather than later.
- **Versions:** Rust 1.99 (edition 2024), axum 0.8, `wasm-bindgen` pinned *exactly* (0.2.130) because
  the CLI must match it, .NET 10, React 19.3, Vite 8, TypeScript 7, vite-plugin-pwa 2, PostgreSQL 16
  (as in the sibling projects). The solution file is the classic `.sln`, as the layout said.
- **No `criterion` benchmark yet.** Nothing in the engine is speed-critical until the solvers.
  For the record, S₁₀ took about 4 s natively and in WASM alike: the enumeration is
  hash-and-allocation bound, which is exactly what the real solvers must avoid.
- **Local ports:** host 5180 (`dotnet run`), solver 8091, Vite dev 5173 (proxies `/api` to 5180),
  Compose 8080. 8081 was taken on the owner's machine.
- **Not verified:** PWA installation and offline mode. The service worker builds and serves, but the
  desktop app's browser pane refused to register it ("unknown error when fetching the script"),
  which points at the pane, not the app. To check in a real Chrome. The CI workflow has not run
  yet either: the repository has not been pushed with it.

## 2026-11-06 — Start, stop and status scripts

- **`start.ps1`, `stop.ps1`, `status.ps1` at the root**, sharing `tools/run/common.ps1`. Windows
  PowerShell 5.1 compatible, since that is what every Windows machine has.
- **Two modes, one set of scripts.** The default is the Compose stack, as in production. `-Local`
  runs the solver and host natively for development, on their own ports (8091, 5180) so both modes
  can run at once. `stop.ps1` stops both unless told otherwise, and `status.ps1` always reports both.
- **Local processes are found by port, not by a PID file**, and stopped only if their executable
  lies inside the repository. A PID file goes stale when a process dies or the machine restarts; a
  port listener is the truth, and the path check keeps a stranger on the port from being killed.
- **No `$ErrorActionPreference = 'Stop'`.** Windows PowerShell turns a native tool's stderr into
  errors once output is piped, and Docker and cargo write their progress there, so `Stop` made a
  successful build fatal. Every tool call checks `$LASTEXITCODE` instead.
- **`start.ps1` creates `.env` on first use** with a random 48-hex-digit database password, since the
  password only ever travels inside the Docker network. `.env.example` still documents the rest.
