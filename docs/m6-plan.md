# M6 plan: camera scan

**Status: steps 1 to 6 built 2026-11-17 (see [Built so far](#built-so-far-2026-11-17)); the camera is not yet tried on a real device, and step 7 waits for real scans.** Started on the owner's "plan M6" after M5's
optimal solver was declared fast enough. The milestone ([design.md](design.md#milestones)):
**guided capture, colour classification, validation, correction UI — cubes first.** The design
([design.md, "5. Camera scan"](design.md#5-camera-scan)) has the outline; this plan has the
order, the seams and the oracles.

**What it is.** The user points a phone (or a laptop's webcam) at a real puzzle, one face at a
time, into an overlay of that face's stickers. The app reads the colours, works out the state,
says what is wrong if it cannot be a real state of the puzzle, lets the user fix it with a tap,
and hands it to the Play page, where every solver the puzzle has (the optimal 3×3×3 included)
works on it as on any scrambled puzzle.

## Principles

1. **Camera images never leave the device** (AGENTS.md). Frames go from the camera to a worker
   in the page and nowhere else. Nothing on the host or the solver service receives a pixel; what
   reaches the engine is one colour label per sticker.
2. **No per-puzzle code.** The overlay is drawn from the compiled puzzle's stickers (their
   vertices on a face), the reading works on the compiled puzzle's orbits, and the check is the
   group's. "Cubes first" is the order of tuning and testing, not a cube-only code path.
3. **The engine judges, the browser sees.** Pixels, colour spaces and clustering are TypeScript in
   a worker; turning labels into a state, and saying why a labelling cannot be a state, is the
   engine's, behind the protocol, with tests.
4. **Every step is usable without the next.** Typing a state in by hand (step 2) is useful
   before there is a camera, and it is the correction UI the camera needs anyway.

## What is already there

- **Reading a state off a look.** `StabiliserChain::element_where` (`group.rs`) finds a group
  element that puts on every point something an `allowed(point, image)` test accepts, choosing
  among alike pieces so that the parity comes out right, with backtracking. The cuboid solver
  already reads a scrambled shape this way (`solve/free.rs`, `FreeGroup::read`). Scanning is the
  same question asked of the whole puzzle: *which state of the group shows these colours?*
- **The chain over sticker points.** `count.rs` builds the stabiliser chain on stickers (with
  extra points where a spin shows) from the moves that keep the reference piece still. A read
  uses the same domain and generators.
- **Solved by look** (`state.rs`, `SolvedLooks`): the solved puzzle in every orientation in
  space, which is also the set of colour schemes a held puzzle can show (below).
- **Every solver takes a state** (`Solvers::solve(puzzle, appearance, state, …)`). Only the
  wire format describes the state as moves from solved, and `SolveRequest`'s comment already says
  "a scanned state (M6) will come as orbits instead".
- **The host** sets COOP/COEP on every response; the camera needs nothing cross-origin, so that
  stays.
- **MultiSudoku's `docs/ar-plan.md`** for the camera plumbing (read, not copied): `getUserMedia`
  with `facingMode: 'environment'`, not mirrored, `playsinline`/`muted` for Safari, a refusal as a
  state to retry from, frames as `ImageBitmap`s to a worker with the worker's busy frames dropped,
  the main rear camera asked for by size on an iPhone, an HTTPS dev server so a phone on the LAN
  gets a camera, and the devices in the house: a Pixel 8, an iPhone 17 and the laptop's webcam.
- **`../RubiksCube-TwophaseSolver`'s `computer_vision.py`** (GPL, read for ideas only): webcam
  facelet detection with tuned thresholds, a reference for step 6.

## The seam: reading a look

One new request, `ReadLook`, in `protocol.rs` (and `protocol.ts`), answered in the browser by the
WASM engine:

```text
ReadLookRequest  { puzzle: PuzzleSpec, labels: (u16 | null)[] }      one label per sticker
ReadLookResult   { outcome: "state",   setup: TurnWire[], colours: u16[] }
                 { outcome: "invalid", problems: Problem[] }
```

*(As built: one shape, `{ valid, moves, turns, faceLabels, problems }`, where `faceLabels[f]` is
the label face `f` shows after the setup, which is what a page needs to draw it in the scanned
colours.)*

- **Labels, not colours.** The browser does not know which of its colour clusters is the
  puzzle's "U" colour; a real cube may have another colour scheme than the app's. The labels are
  the browser's cluster numbers, and the engine finds the mapping from labels to the puzzle's
  colours from the pieces themselves: a corner's three labels must be some corner's three colours,
  in its cyclic order. The search for the mapping is pruned by pieces with many stickers (corners
  first) and, where there are fixed centres, pinned by them. A different scheme is only a
  renaming, so it reads. *(Planned: a mirror-image scheme reported as such. Dropped when built:
  with labels matched freely, the mirror image of a state with two opposite colours swapped is a
  state, so a mirrored scan cannot be told from a real one; it reads, as the mirror image.)*
  `colours` in the answer is the mapping, so the browser can name its clusters.
- **The orientation in space comes free.** A held puzzle with no fixed centres (the 2×2×2, every
  even cube) shows the solved look of *some* orientation. The engine's
  convention is a fixed reference piece (`fixed_reference_moves`); the read takes the label
  mapping that puts the reference piece home, which is one of the orientations `SolvedLooks`
  already lists. *(As built: renaming alone is not enough on every puzzle, so the read also turns
  the puzzle whole, by each rotation in turn.)*
- **The state is returned as a setup.** Rather than a new state format in every request after
  it, the answer is a move sequence that makes the read look from solved: the engine solves the
  read state with the fastest solver the puzzle has (the commutator solver at worst), checks by
  look that its inverse reaches the read look, and returns the inverse. The Play page then holds a
  scanned puzzle exactly as it holds a scrambled one (its scramble is the setup), the history,
  undo, "is it solved", every solve method and the server's optimal jobs work unchanged, and
  `SolveRequest` stays as it is. The cost is one fast solve per scan, to be measured per size in
  step 1; if it is too slow on the big cubes, the state goes on the wire as orbits after all.
- **"Invalid" says where.** When no state fits, the problems are what a person can act on, each
  with the stickers it involves, so the correction UI can ring them:
  1. *counts*: a label used more or less often than any colour is (always checked first; cheap);
  2. *pieces*: a piece whose labels are no piece's colours (two whites on one edge), or two
     places that hold the same unique piece;
  3. *orientation*: the twists or flips do not add up (one corner twisted, one edge flipped);
  4. *parity*: the pieces are right but the permutation is odd where the group allows only even
     (two edges swapped), which on big cubes the alike centres usually absorb;
  5. *unreadable*: unlabelled stickers (`null`), listed, and nothing more is tried.
  For 3 and 4 no single sticker is wrong; the problem names the orbit, and the UI asks the user
  to look again at the least confident stickers of that orbit.
- **Cost.** The chain is built once per puzzle and kept; it is the chain the group-order tests
  already build for every family, so its build time is known per size.
- **Jamming puzzles** (cuboids, bandaged cubes, Mirror Blocks, Square-2, Ghost Hedgehog) are not
  groups, and their look depends on their shape, which a face-by-face overlay cannot see. They are
  refused by `ReadLook` with that message in M6. Cube-shaped cuboids whose shape is a cube (the
  3×3×9 at home shape) are the first to try afterwards.

## Order

### 1. Engine: `ReadLook` (no UI)

`engine/core/src/read.rs`: labels → mapping → `element_where` on the chain → state → setup,
or the problems above. Protocol types with round-trip tests; the WASM bridge passes it through
like every request.

**Oracle**, in `core/tests/read.rs`, for every cube 2…10, the Pyraminx sizes, the Megaminx
sizes, the octahedra, the icosahedra and the Skewb:

- a random state's look, its colours renamed by a random permutation of labels, reads back to a
  setup whose look is the same up to the renaming (many seeds);
- the same look with the puzzle seen in every orientation in space reads;
- one corner twisted, one edge flipped, two edges swapped, two stickers of one piece swapped, a
  colour count off by one: each is refused with the right problem and the right stickers or orbit;
- another colour scheme, and stickers in mirror image, read (see above);
- the setup's length and the time per read, per size, recorded here.

### 2. Hand entry: the net editor

A new page, **Scan**, whose first form is a flat **net** of the puzzle: each face's stickers laid
out in the face's own plane (the compiled stickers' vertices projected along the face normal,
which is drawing, not geometry), faces unfolded around one, every sticker a button. A palette of
the puzzle's colours; tap a colour, tap stickers. "Read" sends the labels to `ReadLook`; problems
are rung on the net; a readable state goes to the Play page with its setup as the scramble.

This works without a camera, is testable in the browser, is the correction UI for step 5, and is
already useful: copying a real puzzle in by hand to have it solved.

**Oracle**: the Play page's own check (a puzzle loaded from the net, then solved by the Play
page's solver, looks solved), and a browser test that enters a known state.

### 3. Camera plumbing and a scan lab

- **HTTPS dev server** so a phone on the LAN gets a camera: a switch for `start.ps1` and a
  `ui-https` launch configuration, with a self-signed certificate (`@vitejs/plugin-basic-ssl`).
- **Camera**: the rear camera preferred, not mirrored, `playsinline`/`muted`, a picker when there
  are several, a refusal kept as a state to retry from, torch where the device has one.
- **Frames to a worker** (`scan.worker.ts`, a module worker Vite bundles): `ImageBitmap`s
  transferred, a busy worker's frames dropped, never queued.
- **A scan lab** reached only by its address (`#scan-lab`), as in MultiSudoku: live frame, the
  sampled colours, timings, a report to copy. Nothing in it uploads.

**Measured**: the camera opens on the Pixel 8, the iPhone 17 and the webcam, through the HTTPS dev
server and through the published host.

### 4. Guided capture

- **The overlay** for one face: the face's stickers projected flat, as in the net, scaled to a
  square or polygon in the middle of the view. The user fills it with the face.
- **Which face, which way up**: next to the overlay, the 3D renderer shows the whole puzzle
  turned so that the face to scan faces the viewer and the face that must be on top is on top,
  with an arrow for the turn to the next face. The scan order is the puzzle's faces in an order
  where each next face is one whole-puzzle quarter turn away (for a cube: F, R, B, L, then U, D),
  so the user never has to guess the orientation; the order comes from the compiled faces'
  normals, not from a list per puzzle.
- **Sampling**: per sticker, the robust mean (median of each channel) of a patch inside the
  sticker's polygon, shrunk from its edges so the black plastic and the gaps do not count; a
  patch's spread is kept as its confidence.
- **Steady-frame capture**: a face is taken when several frames in a row agree, or by a tap; the
  frozen frame is shown so the user can retake it.

### 5. Colour classification

In the worker, after all faces are in:

1. **CIELAB** from sRGB.
2. **White balance from the scan**: the sticker group that is brightest and least saturated is
   taken as white (every puzzle has one colour more neutral than the others), and every sample is
   corrected so that it is neutral. Failing that (a puzzle without white), the grey-world average
   of all stickers.
3. **Clustering under counts**: the k colours of the puzzle, each appearing exactly as often as
   the puzzle says (the design's assignment problem). Start from k-means++ in Lab with hue weighted
   over lightness (red and orange differ in hue, the two shades of the icosahedra in lightness),
   then a balanced assignment (min-cost flow, stickers to clusters with capacities) and re-centre,
   a few rounds.
4. **Confidence per sticker**: the margin between its best and second-best cluster, after the
   balancing.

The labels go to `ReadLook`. If it says *invalid*, the browser tries the cheap fix first: for
problems 2 to 4, swap the labels of the least confident stickers among those named, and read
again, a few times. What still fails goes to the user.

### 6. Validation and correction

The net (step 2) with the scanned colours drawn as seen (the camera's colour, not the palette),
the stickers named in problems rung, and the least confident ones marked. A tap cycles a sticker
through its next-likeliest labels; a long press opens the palette. "Rescan this face" goes back
to step 4 for one face. A readable state goes to the Play page.

### 7. The acceptance set and measurements

- **The set**: per scan, the sampled Lab values per sticker and the true labels, typed in or read
  from a state set on the Play page before scanning, as JSON in
  `ui/apps/twistforge/src/scan/fixtures/`, with each face's photo downscaled beside it (decided
  below).
- **The bars**, on the set: a 3×3×3 in daylight and under lamp light read correctly with no
  correction in at least 9 scans of 10; at most one tap on the rest. Then the 2×2×2, 4×4×4 and
  5×5×5; then the Pyraminx and the Megaminx (two greens, two yellows), whose bar is set after the
  cubes are measured.
- **Timing**: classification and `ReadLook` together under a second on the Pixel 8 for a
  5×5×5.

Cubes first, then the Pyraminx and the Megaminx, then the rest of the group puzzles: the code is
the same; what differs is how the colours separate, which only measurement on real puzzles shows.

## Not in M6

- Live tracking of a puzzle as it is turned (design.md, step 4 "later"). *Detection without the
  overlay was here too; built on 2027-01-02 on the owner's wish ("Automatic capture", below).*
- Jamming puzzles (above), picture cubes and shape mods (design.md: out of scope for scanning
  until the guided version is solid).
- Visible centre spins (supercubes): a centre's spin cannot be read from a plain colour.

## Decided by the owner (2026-11-17)

1. **Photos in the repository: yes, downscaled.** The acceptance set keeps the owner's photos
   beside the sampled colours, scaled down (640 px on the long side, JPEG) so that they cost little
   space. The app still sends nothing; the owner adds the files.
2. **The user's colours in Play.** After a scan, the Play page draws the puzzle in the colours the
   camera saw, not the app's palette.
3. **Scan is a page of its own**, and a scanned puzzle is **sent to Play** from it, to be solved
   there with every method the puzzle has.

## Built so far (2026-11-17)

Steps 1 to 6, on the owner's "start with the implementation" the same day.

- **Engine** (`engine/core/src/read.rs`, tests in `core/tests/read.rs` and `protocol.rs`):
  `Reader` as planned, with two changes found by its tests. *The puzzle is turned whole*: renaming
  colours brings the reference piece home on an odd cube (the other moves carry its centres) but
  not on a 4×4×4, whose wings are mirror pairs, so the read tries each whole-puzzle rotation,
  the way it was held first. *The search's base keeps a piece's stickers together* (grouping all
  by colour sent a wrong wing undetected to the end of the search; only one-sticker pieces are
  grouped by colour, so a big cube's alike centres end their orbit side by side). No `Mirrored`
  problem (above). `readLook` on the wire; readers kept per puzzle.
- **Hand entry and correction**: the Scan page (`ui/apps/twistforge/src/scan/`), the net laid
  out generically (a cube is the usual cross, U above F), painting by click and drag, Check,
  problems in words with their stickers ringed, Send to Play. Play takes the setup as its
  scramble and draws the scanned colours (the owner's decision), with a link back to the app's.
- **Camera** (`CameraCapture.tsx`, `capture.ts`): rear camera preferred, not mirrored,
  `playsinline`/`muted`, a picker for several cameras, the torch where there is one, a refusal
  or an insecure page said in words; the overlay is the face from the net; the faces in the net's
  layout order, each prompted as "the face *above* / *to the right of* … the one marked *from*";
  Take this face, Back, Cancel. *Since 2027-01-02 it covers the whole window and never scrolls*
  (below, "The first try on a device"). `pnpm dev:https` serves the dev server over https on the LAN.
- **Classification** (`classify.ts`): as planned, with the balanced assignment exact (successive
  shortest paths over the clusters, checked against brute force) and four k-means starts. After
  a camera scan the page checks at once and swaps doubtful pairs (each the other's second choice,
  so the counts hold) up to twelve reads; the stickers the camera was least sure of are rung, and
  a click steps one to its next likeliest colour.
- **Test set**: Keep for the test set (development only) writes the colours, the truth, what the
  classifier said and 640-pixel photos into `src/scan/fixtures/` (`/__scans` in
  `vite.config.ts`, never overwriting); `fixtures.test.ts` holds the 9-in-10 bar and is skipped
  until there are scans.

**Measured** (release, i7-11800H): a reader is built in 1 ms (3×3×3) to about 0.1 s
(10×10×10, with its read); a read takes well under a millisecond on the small puzzles. The
synthetic classification tests (six colours, daylight, a warm lamp, cold light, ±20% shading)
separate every 3×3×3 and a 5×5×5.

**Not as planned**:

- *No worker yet, no scan lab.* A face is read from one captured frame, on the page: nine to a
  hundred patches, cheap. The worker is for continuous work on every frame (steady-frame capture,
  detection without the overlay), which is not built; the Scan page with the test set replaces
  the lab.
- *Not tried on a device.* The browser pane used for checking has no camera and would not play
  a canvas stream, so capture was checked in pieces (overlay geometry, sampling on drawn
  pictures, classification, the read and the hand-off) and the screens by eye. The first scans on
  the Pixel 8, the iPhone 17 and the webcam are the next step, and the first entries in the test
  set.

## The first try on a device (2027-01-02)

The owner scanned with the laptop's webcam: the recognition was not good enough (no scans kept yet,
so the cause is not known), and the picture and **Take this face** could not be seen at the same
time without scrolling.

- **Capture rebuilt as a screen of its own**: it covers the window and never scrolls. The
  controls take the room they need and the picture the rest: below the picture on an upright
  screen, beside it on a wide one. The button has the focus, so space or Enter takes a face while
  the hands hold the puzzle.
- **Checked** in Chromium with a simulated camera, a cube's six faces and a Megaminx's twelve, at
  360×540, 393×660, 412×780, 740×330, 600×700 and 1366×650: every control and the whole outline
  inside the window at every face, nothing scrolling. Not yet on a real phone.
- **Still open**: the recognition, which waits for kept scans.

## Automatic capture (2027-01-02)

On the owner's wish, after the rebuilt capture: the camera finds the faces by itself while the user
turns the puzzle. For the cubes, 2 to 10; the other puzzles keep the capture side by side, which the
cubes can change to as well.

**How it works**

1. **Find** (`detect.ts`, in a worker, one picture at a time, 480 pixels on the long side, 640 from
   5×5×5). Pixels where the colour hardly changes are joined into patches; a patch as compact as a
   slanted square is a possible sticker. A slanted square's spread says what one step across and one
   down look like from it, so a grid is followed from sticker to sticker without knowing the
   angle. A window of N×N with most of its stickers is a face; the perspective map fitted to it
   places the stickers missed. Views beyond about 45° are refused: there two faces look alike and
   their grids run into each other.
2. **Collect** (`collect.ts`). Three pictures in a row must agree before a face counts. Two
   views are one face when, turned the best of four ways, hardly a sticker differs; only stickers
   whose own patch was seen in both are compared, so that a finger is not taken for a colour. A
   face's colours are the medians of its best nine views.
3. **Put together** (`assembleFaces`, `Reader::assemble`). Nobody tells which face is which or which
   way up it was held. The engine lays the seen faces on the puzzle by its whole-puzzle rotations,
   drops placements whose pieces cannot exist, and reads what is left. **A face misread fits
   nowhere**, so the camera keeps looking, and the scan ends when what it has is a real state.

**What the tests showed**

- *The faces alone do not always say.* With any colour scheme allowed, a scrambled 3×3×3 now and then
  fits together in two ways, and a solved one in 30. The usual scheme is tried first, which leaves
  one way for 39 of 40 scrambled 3×3×3s, 36 of 40 2×2×2s and all of 4 to 7. Where there are more, the
  page says so and steps through them. Nearly solved or symmetric states can have more (one turn from
  solved: 2).
- *A finger can complete a cube.* On a 2×2×2 a skin-coloured "sticker" once fitted as a legal, wrong
  state. A sticker far from every colour group (over 30 in Lab; good scans stay within about 15) is
  now allowed once at most, since the counts then say what it is.
- *An odd cube's centres are six different colours*, so the classifier starts from them, in both
  captures.

**Measured**, on drawn pictures (`testScene.ts`: perspective, clutter, fingers, a glint, uneven and
coloured light, noise, blur) and not on a real camera:

- a face is found in 10 to 20 ms (development container), in 12 of 12 views each of a 3×3×3 and a
  5×5×5 with narrow gaps, a white body, a quarter of the picture's height, dim light, strong noise;
  not when the cube is so near that a corner is outside the picture;
- 19 films of 82 pictures, each side shown for about a second (2×2×2, 3×3×3 and 5×5×5, two thirds
  with hands on the cube that change their grip, four kinds of light): all ended in the state
  drawn, 18 within the first time round. An earlier run with hands that never move left some
  unfinished: a sticker always covered is never read;
- a grid in the background (tiles, keys) is refused where it runs on beyond the cube's size. One that
  blends into the wall can still be taken for a side now and then; it then counts as a seventh, and
  is left out because the other six fit;
- in Chromium, with a film as its camera: a 3×3×3 and a 4×4×4 scanned in about 10 s, one
  time round, without a click. In the 4×4×4's film a 4×4 grid of tiles hangs on the wall and was counted
  as a side for a while: the count then runs ahead and the page says that the sides do not fit yet.

**The first try on a real camera** (the owner, 2027-01-02). All six sides were read, and then:

- *The page ran against an old engine* ("unknown variant"): the built engine is not in git, and the
  dev server did not build it. It now does, when the sources are newer.
- *One side was listed as several, and red came out as two reds.* A phone sets its exposure and white
  balance anew for every side, which the drawn films did not show. Views are now evened out for
  light before they are compared (`gainOf`; not for a side of one colour, which says nothing about the
  light); on an odd cube two readings with one middle colour count as one side (`sidesOf`), and no
  more sides are shown than the puzzle has; and the classifier evens out the sides against each other
  (`looks`), in both captures. Measured on made-up colours, 30 cubes each, red and orange close and
  the light strongly different from side to side: right at once for 26 instead of 19 of the 3×3×3s and
  23 instead of 15 of the 5×5×5s; a scrambled 3×3×3 comes out as six sides. A *solved* cube whose red
  and orange are close can still have those two sides taken for one.

**Open**: more real cameras and hands; the other puzzles' faces (the grid is square by construction);
which of several ways, from seeing how the puzzle is turned from one face to the next.
