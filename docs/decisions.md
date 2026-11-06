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
