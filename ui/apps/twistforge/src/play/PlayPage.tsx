// The Play page: one puzzle in 3D, turned by dragging, by keys or by typed notation, with scramble,
// undo, redo, reset, and a solver whose solution can be played move by move.
//
// Who knows what: the view animates and knows which pieces a layer holds; the engine reads and
// names moves, says whether the puzzle looks solved, scrambles and solves; this page keeps the
// history. Every move is a turn here, so a drag, a key, a typed sequence and a solution's moves are
// recorded the same way, and the solution player's position is read off the history.

import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import type {
  BandagedModel,
  CompiledPuzzle,
  CubeShapedModel,
  GhostModel,
  JobProgress,
  MirrorModel,
  NamedMove,
  PocketModel,
  PuzzleSpec,
  SkewbModel,
  SolveResult,
  SquareModel,
  Turn,
} from "@twistforge/engine";
import { PuzzleView, type ViewStats } from "@twistforge/render";
import { emptyHistory, invertTurn, record, redo, solutionStep, undo, type History } from "@twistforge/runtime";
import { engine } from "../engine/session";
import { runOnServer } from "../engine/serverRunner";
import { solver } from "../engine/solver";
import type { ScannedPuzzle } from "../scan/ScanPage";
import { PuzzleIcon } from "./icons";
import { SolutionPanel, SolvingNote } from "./SolutionPanel";

/** A move as the page records it: the turn, and its name once the engine has given one. */
interface Entry {
  turn: Turn;
  text: string | null;
}

/** A puzzle family, by its wire name. */
type Family = PuzzleSpec["family"];
/**
 * The puzzles on offer: per family, the sizes the engine makes (layers per axis; 3 is the classic
 * Pyraminx and Megaminx). A Megaminx has an odd number of layers: 3, the Gigaminx 5, the Teraminx
 * 7, the Petaminx 9. The octahedra and icosahedra turn about their faces or their vertices: 2 is
 * the Skewb Diamond and 3 the FTO, the vertex-turning octahedron is a cube's mechanism (odd sizes
 * only, 3 is Trajber's), and the vertex-turning icosahedron a Megaminx's. A cuboid has a size per
 * axis, each from 2 to 10, and changes shape as it turns. The cube-shaped cuboids come as models
 * (`CUBE_SHAPED`) rather than sizes.
 */
const FAMILIES: readonly { family: Family; label: string; sizes: readonly number[] }[] = [
  { family: "cube", label: "Cube", sizes: [2, 3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "pyraminx", label: "Pyraminx", sizes: [3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "megaminx", label: "Megaminx", sizes: [3, 5, 7, 9] },
  { family: "faceOctahedron", label: "Octahedron · faces", sizes: [2, 3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "vertexOctahedron", label: "Octahedron · vertices", sizes: [3, 5, 7, 9] },
  { family: "faceIcosahedron", label: "Icosahedron · faces", sizes: [2, 3, 4, 5] },
  { family: "vertexIcosahedron", label: "Icosahedron · vertices", sizes: [2, 3, 4, 5, 6, 7, 8, 9] },
  { family: "cuboid", label: "Cuboid · shape-shifting", sizes: [2, 3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "cubeShaped", label: "Cuboid · cube-shaped", sizes: [] },
  { family: "bandaged", label: "Bandaged cube", sizes: [] },
  { family: "skewb", label: "Skewb", sizes: [] },
  { family: "mirror", label: "Mirror Blocks", sizes: [] },
  { family: "pocket", label: "Pocket Cube", sizes: [] },
  { family: "square", label: "Square-2", sizes: [] },
  { family: "ghost", label: "Ghost Hedgehog", sizes: [] },
];
/** The cube-shaped cuboids: thin layers from U to D in a cube's outline. */
const CUBE_SHAPED: readonly { model: CubeShapedModel; label: string; title: string }[] = [
  { model: "3x3x9", label: "3×3×9", title: "Nine equal thin layers from top to bottom" },
  { model: "3x3x9-ii", label: "3×3×9 II", title: "Nine thin layers; the white and yellow centres are three upright strips each (WitEden 3×3×9 II)" },
  { model: "3x3x5", label: "3×3×5", title: "A regular middle layer; the top and bottom thirds cut once each (C4U 3×3×5)" },
];
/** The bandaged cubes: 3×3×3s with pieces fused together. */
const BANDAGED: readonly { model: BandagedModel; label: string; title: string }[] = [
  {
    model: "one-free-corner",
    label: "One free corner",
    title: "The UFR corner free, one edge fused with its two centres, every other piece fused to one neighbour: only U, F and R turn at the start",
  },
];
/** The Skewbs: the Skewb's mechanism in a cube or a dodecahedron. */
const SKEWBS: readonly { model: SkewbModel; label: string; title: string }[] = [
  { model: "skewb", label: "Skewb", title: "A cube turned about four of its corners, each turn half the puzzle" },
  {
    model: "ultimate",
    label: "Skewb Ultimate",
    title: "The Skewb's mechanism in a dodecahedron with twelve colours (Meffert's): its six large pieces show their turn in place",
  },
];
/** The Mirror Blocks: one colour, the pieces told apart by size. */
const MIRRORS: readonly { model: MirrorModel; label: string; title: string }[] = [
  {
    model: "3x3x3",
    label: "3×3×3",
    title: "A 3×3×3 in a cube off its centre, every face one gold: its layers are of different thicknesses, so turning changes the shape",
  },
];
/** Meffert's Pocket Cubes: big cubes round a corner of small ones. */
const POCKETS: readonly { model: PocketModel; label: string; title: string }[] = [
  {
    model: "four-colour",
    label: "4 colours",
    title:
      "A 2×2×2 to look at whose corner is eight small cubes, off its centre (Meffert's, Justin Eplett): the big cubes purple, the small ones blue, green and yellow",
  },
];
/** The Square-1-type puzzles: top and bottom turning by twelfths, a slice turning half by a half. */
const SQUARES: readonly { model: SquareModel; label: string; title: string }[] = [
  {
    model: "square-2",
    label: "Square-2",
    title: "A Square-1 with its corners cut in half: twelve wedges on top and below, so the slice always turns, but the outline changes",
  },
];
/** The ghost puzzles: a mechanism in a shell its cuts are tilted against. */
const GHOSTS: readonly { model: GhostModel; label: string; title: string }[] = [
  {
    model: "hedgehog",
    label: "Ghost Hedgehog",
    title: "A 3×3×3 in a cylinder, all one colour (Meffert's, Adam G. Cowan and Benjy Oliver): solved, two layers sit off the grid, so only one axis turns until they are turned back",
  },
];
/** The families picked by a model rather than a size. */
const MODEL_FAMILIES = ["cubeShaped", "bandaged", "skewb", "mirror", "pocket", "square", "ghost"] as const;
/** The cuboid's three sizes, as the dropdowns name them to a screen reader. */
const CUBOID_AXES = ["left to right", "bottom to top", "back to front"] as const;
/** Whether the page offers this family at this size: three sides for a cuboid, else one. */
const offered = (family: string, size: number | readonly number[]) => {
  const sizes = FAMILIES.find((f) => f.family === family)?.sizes;
  if (!sizes) return false;
  return family === "cuboid"
    ? Array.isArray(size) && size.length === 3 && size.every((n) => sizes.includes(n))
    : typeof size === "number" && sizes.includes(size);
};
/** The families picked by one size. */
type SizedFamily = Exclude<Family, "cuboid" | (typeof MODEL_FAMILIES)[number]>;
/**
 * A family's puzzle at its first offered size: the cuboid with sides 2, 3, 4, the cube-shaped
 * 3×3×9, the first bandaged cube, the Skewb.
 */
const firstSpec = (family: Family): PuzzleSpec =>
  family === "cuboid"
    ? { family, size: [2, 3, 4] }
    : family === "cubeShaped"
      ? { family, model: "3x3x9" }
      : family === "bandaged"
        ? { family, model: BANDAGED[0]!.model }
        : family === "skewb"
          ? { family, model: SKEWBS[0]!.model }
          : family === "mirror"
            ? { family, model: MIRRORS[0]!.model }
            : family === "pocket"
              ? { family, model: POCKETS[0]!.model }
              : family === "square"
                ? { family, model: SQUARES[0]!.model }
                : family === "ghost"
                  ? { family, model: GHOSTS[0]!.model }
                  : { family, size: family === "cube" ? 3 : FAMILIES.find((f) => f.family === family)!.sizes[0]! };
const PUZZLE_KEY = "twistforge.play.puzzle";
/** What an earlier version stored: the cube's size alone. */
const SIZE_KEY = "twistforge.play.size";
/** An example for the notation field, per family. */
const EXAMPLES: Record<PuzzleSpec["family"], string> = {
  cube: "R U R' U'",
  pyraminx: "R U' L' r",
  megaminx: "R++ D-- U",
  faceOctahedron: "U F' G H",
  vertexOctahedron: "R U R' U'",
  faceIcosahedron: "U F' A K'",
  vertexIcosahedron: "R++ D-- U",
  cuboid: "U R2 U' F2",
  cubeShaped: "U 2D' R F 3Uw",
  bandaged: "F R U",
  skewb: "R U' L B",
  mirror: "R U R' U'",
  pocket: "L B' U",
  square: "U2 D' R U6 R",
  ghost: "U D3' R U9 R'",
};
const SPEED_KEY = "twistforge.play.speed";
/** What a jammed turn says. */
const BLOCKED =
  "That turn is blocked: a piece lies across its cut, or the turn would split pieces fused together, leave pieces hanging free or turn an inside face outward.";

/** A number from local storage, or `fallback` if it is missing or invalid or storage is refused. */
function stored(key: string, fallback: number, valid: (n: number) => boolean): number {
  try {
    const n = Number(localStorage.getItem(key));
    return valid(n) ? n : fallback;
  } catch {
    return fallback;
  }
}

/** Remembers a setting in local storage, if the browser allows it. */
function store(key: string, value: number | string) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Private windows may refuse; the setting just is not remembered.
  }
}

/**
 * `cube:3`, `cuboid:2x3x4`, `cubeShaped:3x3x9-ii`, `bandaged:one-free-corner`, `skewb:ultimate`,
 * `mirror:3x3x3`, `pocket:four-colour`, `square:square-2` or `ghost:hedgehog`: what is stored, and how two specs are compared.
 */
const specKey = (s: PuzzleSpec) =>
  `${s.family}:${"model" in s ? s.model : Array.isArray(s.size) ? s.size.join("x") : s.size}`;
/** Whether two specs name the same puzzle. */
const sameSpec = (a: PuzzleSpec, b: PuzzleSpec) => specKey(a) === specKey(b);

/** The puzzle played last, or the 3×3×3. */
function storedSpec(): PuzzleSpec {
  try {
    const [family = "", size = ""] = (localStorage.getItem(PUZZLE_KEY) ?? "").split(":");
    const sizes = size.split("x").map(Number);
    if (family === "cuboid" && offered(family, sizes)) return { family, size: sizes as [number, number, number] };
    const model = CUBE_SHAPED.find((m) => m.model === size)?.model;
    if (family === "cubeShaped" && model) return { family, model };
    const bandaged = BANDAGED.find((m) => m.model === size)?.model;
    if (family === "bandaged" && bandaged) return { family, model: bandaged };
    const skewb = SKEWBS.find((m) => m.model === size)?.model;
    if (family === "skewb" && skewb) return { family, model: skewb };
    const mirror = MIRRORS.find((m) => m.model === size)?.model;
    if (family === "mirror" && mirror) return { family, model: mirror };
    const pocket = POCKETS.find((m) => m.model === size)?.model;
    if (family === "pocket" && pocket) return { family, model: pocket };
    const square = SQUARES.find((m) => m.model === size)?.model;
    if (family === "square" && square) return { family, model: square };
    const ghost = GHOSTS.find((m) => m.model === size)?.model;
    if (family === "ghost" && ghost) return { family, model: ghost };
    const n = Number(size);
    if (family !== "cuboid" && offered(family, n)) return { family: family as SizedFamily, size: n };
    const old = Number(localStorage.getItem(SIZE_KEY));
    if (old >= 2 && old <= 10) return { family: "cube", size: old };
  } catch {
    // No storage: the default.
  }
  return { family: "cube", size: 3 };
}

/** The letters the keyboard turns, as the puzzle's notation lists them. */
function keyLetters(puzzle: CompiledPuzzle): string {
  const { faces, slices, rotations } = puzzle.notation;
  return [faces, slices, rotations]
    .filter((list) => list.length > 0)
    .map((list) => list.map((t) => t.letter).join(" "))
    .join(", ");
}

/**
 * The moves the notation overview shows on the puzzle at once: the face letters alone, few enough
 * to read. The rest of the guide (`2U`, `Uw`, slices, rotations) shows one at a time, from its chip.
 */
function overviewMoves(puzzle: CompiledPuzzle): NamedMove[] {
  const { faces, guide } = puzzle.notation;
  const letters = new Set(faces.map((t) => t.letter));
  return guide.filter((m) => letters.has(m.text));
}

/** A guide move as the view draws it: its name and its turn. */
const markOf = (m: NamedMove) => ({ label: m.text, turn: { axis: m.axis, layers: m.layers, amount: m.amount } });

/** A seed below 2⁵³, from the browser's randomness: the engine has none of its own. */
function randomSeed(): number {
  const [high, low] = crypto.getRandomValues(new Uint32Array(2));
  return (high! & 0x1fffff) * 2 ** 32 + low!;
}

/** A move the engine named, as the history records it. */
const entry = (m: NamedMove): Entry => ({ turn: { axis: m.axis, layers: m.layers, amount: m.amount }, text: m.text });

/** Whether two recorded moves make the same turn, whatever they are called. */
const sameEntry = (a: Entry, b: Entry) =>
  a.turn.axis === b.turn.axis &&
  a.turn.layers[0] === b.turn.layers[0] &&
  a.turn.layers[1] === b.turn.layers[1] &&
  a.turn.amount === b.turn.amount;

/** A solution, and the moves it was made for. */
interface Solved {
  result: SolveResult;
  entries: Entry[];
  /** The scramble and the moves after it when the solve was asked for. */
  scramble: Entry[];
  base: readonly Entry[];
}

/** A puzzle sent from the Scan page, numbered so that the same one sent twice is taken twice. */
export interface Incoming {
  scan: ScannedPuzzle;
  id: number;
}

/** The compiled puzzle with its faces in other colours: how a scanned puzzle is drawn in its own. */
const recoloured = (p: CompiledPuzzle, colours: readonly string[] | null): CompiledPuzzle =>
  colours ? { ...p, faces: p.faces.map((f, i) => ({ ...f, colour: colours[i] ?? f.colour })) } : p;

/** Moves animated one by one up to this many; more jump at once. */
const ANIMATE_UP_TO = 60;
/** A jump through a solution plays in about this long. */
const JUMP_MS = 1200;

/**
 * The Play page: the puzzle picker, the 3D view, the move controls and the solver.
 *
 * `active` is false while another page is showing: this page stays mounted to keep its state, so
 * it must leave the keyboard alone then. `incoming` is the last puzzle sent from the Scan page: a
 * new one replaces what is on the page, held as a scramble (its setup) in the colours scanned.
 */
export function PlayPage({ active, incoming }: { active: boolean; incoming: Incoming | null }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<PuzzleView | null>(null);
  const [spec, setSpec] = useState<PuzzleSpec>(storedSpec);
  /** Per family, the puzzle to come back to when its button is pressed again. */
  const lastSpec = useRef<Partial<Record<Family, PuzzleSpec>>>({ [spec.family]: spec });
  /** Switches to a puzzle, remembering it per family and across visits. */
  const choose = (next: PuzzleSpec) => {
    lastSpec.current[next.family] = next;
    setSpec((now) => (sameSpec(now, next) ? now : next));
    store(PUZZLE_KEY, specKey(next));
  };
  const [speed, setSpeed] = useState(() => stored(SPEED_KEY, 1, (n) => n >= 0.25 && n <= 4));
  const [puzzle, setPuzzle] = useState<CompiledPuzzle | null>(null);
  const [scramble, setScramble] = useState<Entry[]>([]);
  const [history, setHistory] = useState<History<Entry>>(emptyHistory);
  const [solved, setSolved] = useState(true);
  const [input, setInput] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [stats, setStats] = useState<ViewStats | null>(null);
  const [solving, setSolving] = useState<{
    progress?: JobProgress;
    cancel: () => void;
    optimal: boolean;
  } | null>(null);
  const [solution, setSolution] = useState<Solved | null>(null);
  const [playing, setPlaying] = useState(false);
  /** Whether the notation guide is shown, and which of its moves the pointer or focus is on. */
  const [showNotation, setShowNotation] = useState(false);
  const [notationFocus, setNotationFocus] = useState<string | null>(null);
  /** The face colours of a puzzle sent from Scan, while it is drawn in them; null for the app's. */
  const [faceColours, setFaceColours] = useState<string[] | null>(null);
  /** Whether the scramble is a scanned puzzle's setup. */
  const [fromScan, setFromScan] = useState(false);
  /** A scanned puzzle waiting for its puzzle to compile. */
  const pendingScan = useRef<ScannedPuzzle | null>(null);

  const step =
    solution && solution.scramble === scramble
      ? solutionStep(history.done, solution.base, solution.entries, sameEntry)
      : null;
  // Handlers registered once (keys, the view's callback, the player) read the latest values here.
  const latest = useRef({ puzzle, history, spec, scramble, solution, step, active });
  latest.current = { puzzle, history, spec, scramble, solution, step, active };

  // The view lives as long as the page.
  useEffect(() => {
    const v = new PuzzleView(host.current!, {
      onTurn: (turn) => {
        setError(null);
        setHistory((h) => record(h, { turn, text: null }));
      },
      onBlocked: () => setError(BLOCKED),
    });
    view.current = v;
    const timer = setInterval(() => setStats(v.stats()), 1000);
    return () => {
      clearInterval(timer);
      v.dispose();
      view.current = null;
    };
  }, []);

  useEffect(() => view.current?.setSpeed(speed), [speed]);

  // The notation guide on the puzzle: every face letter, or the one move in focus with
  // its layers. The moves and their turns are the engine's (`notation.guide`).
  useEffect(() => {
    if (!puzzle || !showNotation) {
      view.current?.showNotation(null);
      return;
    }
    const focus = notationFocus === null ? undefined : puzzle.notation.guide.find((m) => m.text === notationFocus);
    if (focus) view.current?.showNotation([markOf(focus)], focus.text);
    else view.current?.showNotation(overviewMoves(puzzle).map(markOf));
  }, [puzzle, showNotation, notationFocus]);
  useEffect(() => setNotationFocus(null), [puzzle]);

  /** Puts a scanned puzzle on the page: drawn in its colours, its setup held as the scramble. */
  const takeScan = useCallback((scan: ScannedPuzzle, p: CompiledPuzzle) => {
    const entries = scan.setup.map(entry);
    view.current?.setPuzzle(recoloured(p, scan.faceColours));
    view.current?.jump(entries.map((e) => e.turn));
    setPuzzle(p);
    setScramble(entries);
    setHistory(emptyHistory());
    setSolution(null);
    setPlaying(false);
    setSolved(entries.length === 0);
    setFaceColours(scan.faceColours);
    setFromScan(true);
    setError(null);
  }, []);

  // A puzzle sent from Scan: taken at once if it is the one on the page, else once it compiles.
  useEffect(() => {
    if (!incoming) return;
    const { spec, puzzle } = latest.current;
    if (puzzle && sameSpec(spec, incoming.scan.spec)) {
      takeScan(incoming.scan, puzzle);
      return;
    }
    pendingScan.current = incoming.scan;
    choose(incoming.scan.spec);
    // Keyed on the scan alone: `choose` only reads refs and setters.
  }, [incoming, takeScan]);

  // A new puzzle: compile it and start solved, or as a scan sent while it compiled.
  useEffect(() => {
    let current = true;
    setPuzzle(null);
    setSolution(null);
    setPlaying(false);
    engine.compile({ kind: "compile", puzzle: spec }).then(
      (p) => {
        if (!current) return;
        const scan = pendingScan.current;
        if (scan && sameSpec(scan.spec, spec)) {
          pendingScan.current = null;
          takeScan(scan, p);
          return;
        }
        view.current?.setPuzzle(p);
        setPuzzle(p);
        setScramble([]);
        setHistory(emptyHistory());
        setSolved(true);
        setFaceColours(null);
        setFromScan(false);
        setError(null);
      },
      (e: unknown) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [spec, takeScan]);

  // After every move: ask the engine whether the puzzle looks solved, and for the names of moves
  // that came from drags. Keyed on the turns alone, so filling in names does not ask again.
  const turns = [...scramble, ...history.done].map((e) => e.turn);
  const turnsKey = JSON.stringify(turns);
  useEffect(() => {
    if (!puzzle) return;
    let current = true;
    engine.result({ kind: "algorithm", puzzle: latest.current.spec, turns }, "algorithm").then(
      (result) => {
        if (!current) return;
        setSolved(result.solved);
        const names = result.turns.slice(scramble.length).map((m) => m.text);
        setHistory((h) =>
          h.done.length === names.length && h.done.some((e) => e.text === null)
            ? { ...h, done: h.done.map((e, i) => (e.text === null ? { ...e, text: names[i]! } : e)) }
            : h,
        );
      },
      (e: unknown) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
    // `turns` and `scramble` are captured through `turnsKey`.
  }, [puzzle, turnsKey]);

  /** Reads moves in the puzzle's notation and plays them. */
  const playText = useCallback(async (text: string): Promise<boolean> => {
    const { spec, puzzle, scramble, history } = latest.current;
    try {
      // A jamming puzzle blocks moves depending on where it is, so the engine is told.
      const from = puzzle?.jamming ? [...scramble, ...history.done].map((e) => e.turn) : undefined;
      const result = await engine.result({ kind: "algorithm", puzzle: spec, moves: text, from }, "algorithm");
      if (!sameSpec(latest.current.spec, spec)) return false;
      const entries = result.turns.map(entry);
      // A jamming puzzle can jam: none of the moves is played unless all of them can be.
      const jammed = view.current?.firstBlocked(entries.map((e) => e.turn)) ?? -1;
      if (jammed >= 0) {
        setError(`${entries[jammed]!.text} is blocked: a piece lies across its cut, or it would leave pieces hanging free or turn an inside face outward.`);
        return false;
      }
      for (const e of entries) view.current?.play(e.turn);
      setHistory((h) => entries.reduce(record, h));
      setError(null);
      return true;
    } catch (e) {
      setError(String(e instanceof Error ? e.message : e).replace(/^moves: /, ""));
      return false;
    }
  }, []);

  const onUndo = useCallback(() => {
    const { puzzle, history } = latest.current;
    const step = undo(history);
    if (!puzzle || !step) return;
    view.current?.play(invertTurn(puzzle, step[1].turn));
    setHistory(step[0]);
  }, []);

  const onRedo = useCallback(() => {
    const step = redo(latest.current.history);
    if (!step) return;
    view.current?.play(step[1].turn);
    setHistory(step[0]);
  }, []);

  const onScramble = useCallback(async () => {
    const { spec } = latest.current;
    try {
      // The solver worker: a random-state scramble solves a random state, with its tables.
      const result = await solver.result({ kind: "scramble", puzzle: spec, seed: randomSeed() }, "scramble");
      const now = latest.current;
      if (!sameSpec(now.spec, spec)) return;
      const entries = result.turns.map(entry);
      // Scramble from where the puzzle is: no reset. Everything stays a list of turns from the
      // solved state (that is what the solved check and the solver read), so the earlier scramble
      // and the moves made since are folded into the scramble, and the new moves follow them.
      // At the speed control's pace, so every turn can be followed; the control speeds it up.
      // A jamming puzzle's scramble is made from the solved shape, where each of its moves
      // can turn, so that one starts from solved.
      const fresh = now.puzzle?.jamming !== undefined;
      if (fresh) view.current?.reset();
      view.current?.playSteadily(entries.map((e) => e.turn));
      setScramble(fresh ? entries : [...now.scramble, ...now.history.done, ...entries]);
      setFromScan(false);
      setHistory(emptyHistory());
      setSolution(null);
      setPlaying(false);
      setError(null);
    } catch (e) {
      if (String(e) !== "Error: cancelled") setError(String(e));
    }
  }, []);

  const onReset = useCallback(() => {
    view.current?.reset();
    setScramble([]);
    setFromScan(false);
    setHistory(emptyHistory());
    setSolution(null);
    setPlaying(false);
    setError(null);
  }, []);

  // Solves in the browser, or with `optimal` the 3×3×3 shortest on the server, where its tables
  // are; the answer comes back the same way.
  /** Draws the puzzle in the app's colours again, keeping where it is. */
  const onAppColours = useCallback(() => {
    const { puzzle, scramble, history } = latest.current;
    if (!puzzle) return;
    view.current?.setPuzzle(puzzle);
    view.current?.jump([...scramble, ...history.done].map((e) => e.turn));
    setFaceColours(null);
  }, []);

  const onSolve = useCallback(async (optimal = false) => {
    const { spec, scramble, history } = latest.current;
    const turns = [...scramble, ...history.done].map((e) => e.turn);
    const asked = JSON.stringify(turns);
    const onProgress = (progress: JobProgress) => setSolving((s) => s && { ...s, progress });
    const job = optimal
      ? runOnServer({ kind: "solve", puzzle: spec, turns, method: "optimal" }, onProgress)
      : solver.run({ kind: "solve", puzzle: spec, turns }, onProgress);
    setSolving({ cancel: job.cancel, optimal });
    setSolution(null);
    setPlaying(false);
    setError(null);
    const event = await job.done;
    setSolving(null);
    if (event.type === "cancelled") return;
    if (event.type === "failed") {
      setError(`Could not solve: ${event.message}`);
      return;
    }
    if (event.result.kind !== "solve") return;
    const now = latest.current;
    const still = JSON.stringify([...now.scramble, ...now.history.done].map((e) => e.turn));
    if (!sameSpec(now.spec, spec) || still !== asked) {
      setError("The puzzle changed while it was being solved. Solve again.");
      return;
    }
    setSolution({
      result: event.result,
      entries: event.result.turns.map(entry),
      scramble: now.scramble,
      base: now.history.done,
    });
  }, []);

  /** Moves through the solution to `target` moves made: forward plays its moves, back undoes. */
  const goTo = useCallback((target: number) => {
    const { puzzle, solution, step, history } = latest.current;
    if (!puzzle || !solution || step === null) return;
    const to = Math.max(0, Math.min(target, solution.entries.length));
    // One move animates, a few play quickly in a row, many jump at once.
    const show = (turns: Turn[]) => {
      if (turns.length === 1) view.current?.play(turns[0]!);
      else if (turns.length <= ANIMATE_UP_TO) view.current?.playAll(turns, JUMP_MS);
      else view.current?.jump(turns);
    };
    if (to > step) {
      const ahead = solution.entries.slice(step, to);
      show(ahead.map((e) => e.turn));
      setHistory(ahead.reduce(record, history));
    } else if (to < step) {
      let h = history;
      const back: Turn[] = [];
      for (let i = step; i > to; i--) {
        const undone = undo(h);
        if (!undone) break;
        h = undone[0];
        back.push(invertTurn(puzzle, undone[1].turn));
      }
      show(back);
      setHistory(h);
    }
  }, []);

  // Playing: one move whenever the view has finished the last.
  useEffect(() => {
    if (!playing) return;
    const timer = setInterval(() => {
      const { solution, step } = latest.current;
      if (!solution || step === null || step >= solution.entries.length) {
        setPlaying(false);
        return;
      }
      if (!view.current?.busy) goTo(step + 1);
    }, 20);
    return () => clearInterval(timer);
  }, [playing, goTo]);

  // Keys: a move letter turns clockwise, with Shift anticlockwise; Ctrl+Z undoes, Ctrl+Y or
  // Ctrl+Shift+Z redoes. Typing in a field is left alone.
  useEffect(() => {
    // Undo and redo first, then a move letter of the puzzle's notation.
    const onKey = (event: KeyboardEvent) => {
      if (!latest.current.active) return;
      const target = event.target as HTMLElement | null;
      if (target && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))) return;
      const key = event.key.toLowerCase();
      if (event.ctrlKey || event.metaKey) {
        if (key === "z" && !event.shiftKey) onUndo();
        else if (key === "y" || (key === "z" && event.shiftKey)) onRedo();
        else return;
        event.preventDefault();
        return;
      }
      const { puzzle } = latest.current;
      if (!puzzle || event.altKey || event.repeat) return;
      const { faces, slices, rotations } = puzzle.notation;
      const named = [...faces, ...slices, ...rotations].find((t) => t.letter.toLowerCase() === key);
      if (!named) return;
      event.preventDefault();
      void playText(named.letter + (event.shiftKey ? "'" : ""));
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, [onUndo, onRedo, playText]);

  const moves = history.done.map((e) => e.text ?? "…").join(" ");
  const scrambled = scramble.length > 0;
  const status = !puzzle
    ? "Loading…"
    : solved
      ? scrambled && history.done.length > 0
        ? `Solved in ${history.done.length} ${history.done.length === 1 ? "move" : "moves"}`
        : "Solved"
      : scrambled
        ? fromScan
          ? "Scanned"
          : "Scrambled"
        : "Not solved";

  return (
    <main className="play" hidden={!active}>
      <div className="stage" ref={host} aria-label={puzzle ? `${puzzle.name}, drag a sticker to turn` : "Loading"} />
      <aside className="panel">
        <div className="families" role="group" aria-label="Puzzle">
          {FAMILIES.map((f) => (
            <button
              key={f.family}
              className={f.family === spec.family ? "primary" : undefined}
              aria-pressed={f.family === spec.family}
              aria-label={f.label}
              title={f.label}
              onClick={() => choose(lastSpec.current[f.family] ?? firstSpec(f.family))}
            >
              <PuzzleIcon family={f.family} />
            </button>
          ))}
        </div>
        {spec.family === "cuboid"
          ? (
              <div className="row cuboid-size" role="group" aria-label="Cuboid size">
                {CUBOID_AXES.map((label, axis) => (
                  <Fragment key={label}>
                    {axis > 0 && <span aria-hidden="true">×</span>}
                    <select
                      aria-label={`Cubes from ${label}`}
                      value={spec.size[axis]}
                      onChange={(e) => {
                        const size = [...spec.size] as [number, number, number];
                        size[axis] = Number(e.target.value);
                        choose({ family: "cuboid", size });
                      }}
                    >
                      {FAMILIES.find((f) => f.family === "cuboid")!.sizes.map((n) => (
                        <option key={n} value={n}>
                          {n}
                        </option>
                      ))}
                    </select>
                  </Fragment>
                ))}
              </div>
            )
          : spec.family === "bandaged"
            ? (
                <div className="row" role="group" aria-label="Bandaged cube">
                  {BANDAGED.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "bandaged", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
          : spec.family === "skewb"
            ? (
                <div className="row" role="group" aria-label="Skewb">
                  {SKEWBS.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "skewb", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
          : spec.family === "mirror"
            ? (
                <div className="row" role="group" aria-label="Mirror Blocks">
                  {MIRRORS.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "mirror", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
          : spec.family === "pocket"
            ? (
                <div className="row" role="group" aria-label="Pocket Cube">
                  {POCKETS.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "pocket", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
          : spec.family === "square"
            ? (
                <div className="row" role="group" aria-label="Square-1 type">
                  {SQUARES.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "square", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
          : spec.family === "ghost"
            ? (
                <div className="row" role="group" aria-label="Ghost puzzle">
                  {GHOSTS.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "ghost", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
          : spec.family === "cubeShaped"
            ? (
                <div className="row" role="group" aria-label="Cube-shaped cuboid">
                  {CUBE_SHAPED.map((m) => (
                    <button
                      key={m.model}
                      title={m.title}
                      className={m.model === spec.model ? "primary" : undefined}
                      aria-pressed={m.model === spec.model}
                      onClick={() => choose({ family: "cubeShaped", model: m.model })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              )
            : FAMILIES.filter((f) => f.family === spec.family).map((f) => (
                <div key={f.family} className="row sizes" role="group" aria-label={`${f.label} size`}>
                  {f.sizes.map((n) => (
                    <button
                      key={n}
                      className={n === spec.size ? "primary" : undefined}
                      aria-pressed={n === spec.size}
                      onClick={() => choose({ family: spec.family, size: n })}
                    >
                      {n}
                    </button>
                  ))}
                </div>
              ))}

        <p className={`verdict ${solved && scrambled && history.done.length > 0 ? "ok" : ""}`} aria-live="polite">
          {puzzle && <span className="puzzle-name">{puzzle.name} · </span>}
          {status}
        </p>
        {faceColours && (
          <p className="hint">
            In your puzzle&apos;s own colours, as scanned.{" "}
            <button className="link" onClick={onAppColours}>
              Use the app&apos;s colours
            </button>
          </p>
        )}

        <div className="row">
          <button className="primary" onClick={() => void onScramble()} disabled={!puzzle}>
            Scramble
          </button>
          <button
            onClick={() => void onSolve()}
            disabled={!puzzle || solved || solving !== null}
          >
            Solve
          </button>
          {spec.family === "cube" && spec.size === 3 && (
            <button
              onClick={() => void onSolve(true)}
              disabled={!puzzle || solved || solving !== null}
              title="A shortest solution, searched on the server: seconds for most scrambles up to 17 moves, up to a minute for the usual 18"
            >
              Optimal
            </button>
          )}
          <button onClick={onUndo} disabled={history.done.length === 0} title="Ctrl+Z">
            Undo
          </button>
          <button onClick={onRedo} disabled={history.undone.length === 0} title="Ctrl+Y">
            Redo
          </button>
          <button onClick={onReset} disabled={!puzzle}>
            Reset
          </button>
        </div>

        <form
          className="notation"
          onSubmit={(event) => {
            event.preventDefault();
            if (input.trim()) void playText(input).then((ok) => ok && setInput(""));
          }}
        >
          <input
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder={`Type moves: ${EXAMPLES[spec.family]}`}
            aria-label="Moves to play"
            spellCheck={false}
            autoCapitalize="off"
            autoComplete="off"
          />
          <button type="submit" disabled={!puzzle}>
            Play
          </button>
        </form>
        {error && <p className="error">{error}</p>}

        <section className="guide">
          <button
            className={showNotation ? "primary" : undefined}
            aria-pressed={showNotation}
            onClick={() => setShowNotation((s) => !s)}
            disabled={!puzzle}
          >
            {showNotation ? "Hide notation" : "Show notation"}
          </button>
          {showNotation && puzzle && (
            <>
              <p className="hint">
                Each arc turns its layers clockwise as seen from that side. Point at a move to see only its layers; click it to play it.
              </p>
              <div className="guide-moves" role="group" aria-label="Moves in this puzzle's notation" onMouseLeave={() => setNotationFocus(null)}>
                {puzzle.notation.guide.map((m) => (
                  <button
                    key={m.text}
                    className={m.text === notationFocus ? "primary" : undefined}
                    onMouseEnter={() => setNotationFocus(m.text)}
                    onFocus={() => setNotationFocus(m.text)}
                    onBlur={() => setNotationFocus(null)}
                    onClick={() => void playText(m.text)}
                  >
                    {m.text}
                  </button>
                ))}
              </div>
            </>
          )}
        </section>

        {solving && (
          <SolvingNote progress={solving.progress} onCancel={solving.cancel} optimal={solving.optimal} />
        )}
        {solution && (
          <SolutionPanel
            result={solution.result}
            step={step}
            playing={playing}
            onGoTo={(n) => {
              setPlaying(false);
              goTo(n);
            }}
            onTogglePlay={() => setPlaying((p) => !p)}
            onClose={() => {
              setSolution(null);
              setPlaying(false);
            }}
          />
        )}

        {scrambled && (
          <section>
            <h3>{fromScan ? "Setup from Scan" : "Scramble"}</h3>
            <p className="moves">{scramble.map((e) => e.text ?? "…").join(" ")}</p>
          </section>
        )}
        <section>
          <h3>
            Moves <span className="count">{history.done.length}</span>
          </h3>
          <p className="moves">{moves || "None yet."}</p>
        </section>

        <label className="speed">
          Speed
          <input
            type="range"
            min={0.25}
            max={4}
            step={0.25}
            value={speed}
            onChange={(e) => {
              setSpeed(Number(e.target.value));
              store(SPEED_KEY, Number(e.target.value));
            }}
          />
        </label>

        <p className="hint">
          Drag a sticker to turn its layer; click a centre to turn its face (Shift+click turns it back); drag the background to look around. Keys: {puzzle ? keyLetters(puzzle) : "…"},
          with Shift to turn back. Ctrl+Z undo, Ctrl+Y redo.
        </p>
        {spec.family === "cuboid" && (
          <p className="hint">
            Every layer turns by a quarter, so the cuboid changes shape. A layer whose sides differ in parity (2×3) comes out half a cube
            off the grid and blocks the turns that would cut through it until it is turned back. No turn may leave pieces hanging free, and
            inside faces show only on the sides of pieces that stick out: a 2×2×4 or 4×4×6 changes shape, a longer tower turns its long sides
            only by halves. Solve restores the shape first, then the colours: where some turns are never blocked (on a 4×4×6, those of a
            4×4×4, each cap turning with the layer under it), it solves the puzzle they make, and what rides on that last. The first solve of
            a size builds its tables, which takes a few seconds, longer on the biggest (Cancel stops it).
          </p>
        )}
        {spec.family === "bandaged" && (
          <p className="hint">
            Pieces fused together move as one: a layer turns with the layers its fused pieces reach into, as in the hand, and is blocked when
            that is the whole cube. At the start U, F and R turn alone; each turn changes which others can. The solver finds a shortest solution, counting every turn of one layer or slice as one move; the first solve builds its table, which
            takes a few seconds.
          </p>
        )}
        {spec.family === "skewb" && (
          <p className="hint">
            Each turn moves half the puzzle about one corner. R, U, L and B turn the halves round the DRB, ULB, DLF and DLB corners, as WCA
            writes Skewb turns; together they never move the UFR corner. The solver finds a shortest solution in those turns, from a small
            table per kind of piece.
          </p>
        )}
        {spec.family === "mirror" && (
          <p className="hint">
            A 3×3×3 whose layers are of different thicknesses, every face the same gold. Nothing ever blocks a turn, but the outline changes as
            pieces stand out: it is solved when it is a cube again. The solver brings it home with the turns of a 3×3×3 whose centres are told
            apart; the first solve builds its tables in a second or two.
          </p>
        )}
        {spec.family === "pocket" && (
          <p className="hint">
            A 3×3×3 whose layers are a quarter, a quarter and a half of the cube, its cells fused into seven big cubes round a corner of eight
            small ones. At home L, D and B turn alone, and R, U and F turn the half that holds the small cubes, since the big cubes fused across
            their cuts go with them; a turn swings a layer about the mechanism's centre, so it stands out and opens other layers. Big cubes that look alike may change places in a solved cube. Solutions are optimal, from a table of 41 760 states.
          </p>
        )}
        {spec.family === "square" && (
          <p className="hint">
            The Square-1 with its corners cut in half. U and D turn the top and bottom by a twelfth (U6 is a half turn), and R turns the right
            half of the puzzle over, swapping six wedges between top and bottom. Every wedge boundary lines up with the slice, so R always
            turns; but edges are narrower than half corners, so the outline changes. The solver swaps wedges two pairs at a time: its
            solutions are long, a hundred turns or more.
          </p>
        )}
        {spec.family === "ghost" && (
          <p className="hint">
            A plain 3×3×3 in a cylinder, every face the same colour. Solved, the U and D layers sit off the grid by about 10° and 30°, so only
            U, E and D turn, by tenths of a quarter (U9 is a quarter turn). U D3' brings them onto the grid, where all nine layers turn like a
            3×3×3's; every piece has its own shape, the centres too, so the outline changes and a centre turned in place shows. The solver
            goes through that grid state and turns the two layers out at the end; the first solve builds its tables, which takes a few seconds.
          </p>
        )}
        {spec.family === "cubeShaped" && (
          <p className="hint">
            The outline stays a cube and the regular layers always turn: the sides, and the thin layers a third of the cube at a time (on the 3×3×5,
            Uw and Dw; on the 3×3×9s, 3Uw and 3Dw), whichever piece you drag them by. A side turned by a quarter
            stands its thin slices upright, which blocks the thin turns across them until it is turned back. Solve stands the thin slices back
            first, by solving the 3×3×3 the regular layers make, then solves the colours. The first solve builds its tables, which takes a
            few seconds.
          </p>
        )}
        {stats && (
          <p className="stats">
            {stats.pieces} pieces · {stats.drawCalls} draw calls · {stats.triangles.toLocaleString()} triangles ·{" "}
            {stats.renderMs.toFixed(1)} ms
          </p>
        )}
      </aside>
    </main>
  );
}
