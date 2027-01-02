# ui/

The front end: a pnpm workspace with React + TypeScript + Vite, built as an installable PWA into
`server/Api.Host/wwwroot`, which the host serves same-origin.

| Package | What |
| --- | --- |
| `apps/twistforge/` | The PWA. **Play** (`#/`, `src/play/PlayPage.tsx`): a cube from 2×2×2 to 10×10×10, a Pyraminx from 3 to 10 layers, a Megaminx of 3, 5, 7 or 9 (Megaminx, Gigaminx, Teraminx, Petaminx), an octahedron turned by faces (2 to 10: Skewb Diamond, FTO, …) or by vertices (3, 5, 7, 9: Trajber's, …) or an icosahedron turned by faces (2 to 5) or by vertices (2 to 9), or a cube-shaped cuboid (3×3×9, 3×3×9 II, 3×3×5), or a shape-shifting cuboid with 2 to 10 cubes along each axis (a dropdown per axis, on one line; turns that a piece blocks are refused with a message, Scramble starts it from solved, and Solve restores the shape first and then the colours; the first solve of a size builds its tables in the solver worker, a few seconds for a 4×4×6 or a 3×3×9), or a bandaged 3×3×3 (one free corner; fused pieces drawn as one block, a layer turning with the layers its fused pieces reach into, refused when that is the whole cube, solved optimally from a table the solver worker builds on the first solve), or a Skewb or Meffert's Skewb Ultimate (WCA's `R U L B`, solved optimally), or Mirror Blocks (one gold colour, layers of three thicknesses, never blocked, solved shape first), or Meffert's Pocket Cube (4 colours: big cubes fused round a corner of eight small ones, off its centre; L, D and B turn alone at home, and R, U, F turn the half with the small cubes; solved optimally from a table the solver worker builds on the first solve), or the Square-2 (Jaap Scherphuis's notation: `U` and `D` by twelfths, `R` the slice; the outline changes as wedges trade layers; solved by double swaps, about 150 turns), or Meffert's Ghost Hedgehog (a cylinder in one colour; solved, only `U`, `E` and `D` turn, by tenths of a quarter, `U9` a quarter turn; `U D3'` brings it onto the 3×3×3 grid where every layer turns; a piece's facets drawn as one curved sticker; solved through the grid state in under 30 turns, the first solve building its tables in a few seconds) in 3D (the puzzle picker, one icon per family on one line, and each family's sizes are at the top of the panel, the picked puzzle's name beside its status, and each family remembers its last size; the icons, `src/play/icons.tsx`, are line drawings of each solid with its cuts and one turning layer tinted; the keys and the notation example come from the puzzle), scramble (from the current state, not from solved, played at the speed setting), a click on a centre to turn its face (Shift+click back), Show notation (each face letter drawn on the puzzle as a thin metal band round its layers, ending in a flat arrowhead the way it turns; a chip for every move of the engine's `notation.guide`, `2U`, `Uw`, slices and rotations included, which shows only that move with its layers as a band when pointed at and plays it when clicked; `packages/render/src/guides.ts`), undo, redo, reset, typed notation and keys, and Solve with the solution player (`src/play/SolutionPanel.tsx`). Play stays mounted, only hidden, while Status shows, so its state survives switching pages; a puzzle sent from Scan arrives as a scramble (its setup) drawn in the colours scanned, with a link back to the app's colours. On wide screens the window does not scroll: only the right panel does. **Scan** (`#/scan`, `src/scan/`, M6, [docs/m6-plan.md](../docs/m6-plan.md)): copy a real group puzzle (cubes 2–10, Pyraminx, Megaminx, Skewb, octahedra, icosahedra) into the app, by hand on a flat net (`net.ts`: the compiled faces unfolded about their shared edges from the front face, a new island where one would overlap; `NetView.tsx`) or by the camera: for a cube automatically (`AutoCapture.tsx`: the cube is turned before the camera any way, `detect.ts` finds a face in each picture in a worker, smooth patches followed as a grid and fitted in perspective; `collect.ts` gathers the faces, tells new from known, and asks the engine, `assembleFaces`, whether they make a cube, which ends the scan; tests film a drawn cube, `testScene.ts` and `testFilm.ts`), or side by side (`CameraCapture.tsx`: one face of the net laid over the picture, faces taken in the net's order, each found from one taken before; over the whole window and never scrolling, so the picture and **Take this face** are always in view together, and space or Enter takes a face; `capture.ts` samples a shrunk patch per sticker by its median; `classify.ts` turns the colours into labels: CIELAB, white balance from the scan, k-means under the colour counts with an exact balanced assignment), check it with the engine (`readLook`), fix doubtful stickers (rung; a click steps a sticker to its next likeliest colour; after a camera scan the page first swaps doubtful pairs itself), and **Send to Play**. In development, **Keep for the test set** saves a scan's colours, truth and 640-pixel photos into `src/scan/fixtures/` through the dev server (`/__scans` in `vite.config.ts`), which `fixtures.test.ts` measures the classifier on. **Status** (`#/status`, `src/StatusPage.tsx`): what runs where, and the bridge check, the same job through the WASM worker (`src/engine/browserRunner.ts`) and through the host to the solver service (`src/engine/serverRunner.ts`), with the jobs in `src/samples.ts`. |
| `packages/engine/` | `@twistforge/engine`: the engine as WASM (`pkg/`, generated by `pnpm wasm`, gitignored), the protocol's TypeScript types (`protocol.ts`), the job model shared by both runners, and `@twistforge/engine/node`, which runs the WASM synchronously in Node for tests. |
| `packages/runtime/` | `@twistforge/runtime`: states, applying the compiled layer moves (or, on a shape-shifting puzzle, every piece's pose, the engine's blocking rule from the cells' vertices, the wider turn a layer makes when it carries pieces held only through it, and the layer or block of layers a piece lies in now: a drag turns every layer the gripped piece fills, so an upright thin piece of a 3×3×5 cube turns its whole third), which pieces a layer holds, inverting turns, an immutable undo/redo history, and where a solution stands against that history. No notation and no search. Its tests replay random turns through the real engine and require the same state. |
| `packages/render/` | `@twistforge/render`: `PuzzleView`, the Three.js view (image-based light and shadows that turn with the camera, so looking round turns the puzzle under a fixed lamp; satin materials with a fine procedural grain, `grain.ts`; the turn queue, drag to turn); `mesh.ts`, rounded piece bodies and sticker tiles from the engine's cells (a flat sticker a tile on its face, the facets of a curved surface one inset, bevelled sticker lit smoothly, `curvedTile`; the style scaled by `styleSize`); `guides.ts`, the notation guides (arcs that hug the puzzle towards the viewer, arrowheads, labels, the band of a focused move); `pick.ts`, the drag → turn picker and the click-on-a-centre → face turn, as pure functions. |

Both runners implement one `JobRunner` type, so the page cannot tell where a job runs. A long
browser job gets a worker of its own, and Cancel terminates that worker. Quick requests (compile,
read moves, name turns, "is it solved") share one long-lived worker instead
(`src/engine/session.ts`), answered in order. Solves and scrambles run in a third kind, the
solver worker (`src/engine/solver.ts`): it lives between jobs so the solver tables are built once,
and Cancel terminates it like any long job.

The front end never decides what the engine decides: move names, legality and "solved" all come
from the engine; the view only applies the compiled moves. [docs/m2-plan.md](../docs/m2-plan.md)
says who does what.

## Commands (from `ui/`)

```bash
pnpm install
```

```bash
pnpm wasm
```

```bash
pnpm dev
```

```bash
pnpm dev:https
```

```bash
pnpm typecheck
```

```bash
pnpm test
```

```bash
pnpm build
```

`pnpm wasm` builds the engine to WebAssembly and needs the Rust toolchain described in
`engine/README.md`. Run it before `typecheck` and `test`: the app's types import the generated
glue, and the runtime and render tests run against the real engine.
`pnpm build` runs it too, and `pnpm dev` and `pnpm dev:https` when the engine's sources are newer than what was built. `pnpm dev` serves on `http://localhost:5173` with the same COOP/COEP
headers as the host, and proxies `/api` to the host on port 5180, which in turn needs the solver
service on 8091 for the server half of the page. `pnpm dev:https` serves the same over https on every
interface with a self-signed certificate (`@vitejs/plugin-basic-ssl`), so a phone on the LAN can
open the Scan page with a camera: a page on plain http gets none.
