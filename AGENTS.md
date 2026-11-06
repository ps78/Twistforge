# AGENTS.md

Working notes for AI coding agents in this repository. Read [README.md](README.md) for what the
project is, then [docs/design.md](docs/design.md) for how it fits together, before making
structural changes. If a quick fix conflicts with the design, follow the design or flag the
conflict.

## State

Planning only: there is no code yet. The first milestone is **M0 (skeleton)**, see
[docs/design.md#milestones](docs/design.md#milestones). Open decisions are listed in the design.
Do not settle one silently. Record the outcome in [docs/decisions.md](docs/decisions.md).

## The rules that matter most

- **The compiled puzzle is the contract.** The engine (C#) turns a puzzle definition into pieces,
  stickers, orbits and moves. Everything else consumes that and never re-derives geometry.
- **No per-puzzle code paths outside the solvers.** A puzzle family is a *generator* of a
  definition. Specialised solvers are accelerators whose output the generic checker confirms.
- **"Solved" is defined by appearance**: indistinguishable pieces, and orientations that are
  visible. Never compare against a single hard-coded solved state.
- **Camera images never leave the device.**
- **The group-order tests are the compiler's oracle.** A change to the geometry compiler is not
  done until they pass for every family.

## Conventions

- C# / .NET 10, nullable enabled, async throughout, XML doc comments on public members that explain
  *why* as well as *what*. The build stays at zero warnings.
- Front end: React + TypeScript + Vite in a pnpm workspace under `ui/`.
- Keep docs and tests current with every change, unasked: the README of the folder you touched,
  and an entry in `docs/decisions.md` for every decision.
- `docs/decisions.md` is append-only: newest entry at the bottom, dated, with the reason.
- Commit or push only when asked. Split unrelated work into separate commits.
- The owner's other projects, `../MultiSudoku` and `../SabaiThai`, use the same stack and have
  already solved much of the infrastructure (WASM build, PWA, Pi deployment, one-time-code login,
  camera capture). Port from them instead of designing from scratch.
