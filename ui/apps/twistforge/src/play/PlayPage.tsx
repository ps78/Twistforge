// The Play page: one puzzle in 3D, turned by dragging, by keys or by typed notation, with scramble,
// undo, redo, reset, and a solver whose solution can be played move by move.
//
// Who knows what: the view animates and knows which pieces a layer holds; the engine reads and
// names moves, says whether the puzzle looks solved, scrambles and solves; this page keeps the
// history. Every move is a turn here, so a drag, a key, a typed sequence and a solution's moves are
// recorded the same way, and the solution player's position is read off the history.

import { useCallback, useEffect, useRef, useState } from "react";
import type { CompiledPuzzle, JobProgress, NamedMove, PuzzleSpec, SolveResult, Turn } from "@twistforge/engine";
import { PuzzleView, type ViewStats } from "@twistforge/render";
import { emptyHistory, invertTurn, record, redo, solutionStep, undo, type History } from "@twistforge/runtime";
import { engine } from "../engine/session";
import { solver } from "../engine/solver";
import { SolutionPanel, SolvingNote } from "./SolutionPanel";

/** A move as the page records it: the turn, and its name once the engine has given one. */
interface Entry {
  turn: Turn;
  text: string | null;
}

type Family = PuzzleSpec["family"];
/**
 * The puzzles on offer: per family, the sizes the engine makes (layers per axis; 3 is the classic
 * Pyraminx and Megaminx). A Megaminx has an odd number of layers: 3, the Gigaminx 5, the Teraminx
 * 7, the Petaminx 9. The octahedra and icosahedra turn about their faces or their vertices: 2 is
 * the Skewb Diamond and 3 the FTO, the vertex-turning octahedron is a cube's mechanism (odd sizes
 * only, 3 is Trajber's), and the vertex-turning icosahedron a Megaminx's.
 */
const FAMILIES: readonly { family: Family; label: string; sizes: readonly number[] }[] = [
  { family: "cube", label: "Cube", sizes: [2, 3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "pyraminx", label: "Pyraminx", sizes: [3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "megaminx", label: "Megaminx", sizes: [3, 5, 7, 9] },
  { family: "faceOctahedron", label: "Octahedron · faces", sizes: [2, 3, 4, 5, 6, 7, 8, 9, 10] },
  { family: "vertexOctahedron", label: "Octahedron · vertices", sizes: [3, 5, 7, 9] },
  { family: "faceIcosahedron", label: "Icosahedron · faces", sizes: [2, 3, 4, 5] },
  { family: "vertexIcosahedron", label: "Icosahedron · vertices", sizes: [2, 3, 4, 5, 6, 7, 8, 9] },
];
const offered = (family: string, size: number) =>
  FAMILIES.some((f) => f.family === family && f.sizes.includes(size));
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
};
const SPEED_KEY = "twistforge.play.speed";

function stored(key: string, fallback: number, valid: (n: number) => boolean): number {
  try {
    const n = Number(localStorage.getItem(key));
    return valid(n) ? n : fallback;
  } catch {
    return fallback;
  }
}

function store(key: string, value: number | string) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Private windows may refuse; the setting just is not remembered.
  }
}

const specKey = (s: PuzzleSpec) => `${s.family}:${s.size}`;
const sameSpec = (a: PuzzleSpec, b: PuzzleSpec) => specKey(a) === specKey(b);

/** The puzzle played last, or the 3×3×3. */
function storedSpec(): PuzzleSpec {
  try {
    const [family = "", size] = (localStorage.getItem(PUZZLE_KEY) ?? "").split(":");
    const n = Number(size);
    if (offered(family, n)) return { family: family as Family, size: n };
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

/** A seed below 2⁵³, from the browser's randomness: the engine has none of its own. */
function randomSeed(): number {
  const [high, low] = crypto.getRandomValues(new Uint32Array(2));
  return (high! & 0x1fffff) * 2 ** 32 + low!;
}

const entry = (m: NamedMove): Entry => ({ turn: { axis: m.axis, layers: m.layers, amount: m.amount }, text: m.text });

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

/** Moves animated one by one up to this many; more jump at once. */
const ANIMATE_UP_TO = 60;
/** A jump through a solution plays in about this long. */
const JUMP_MS = 1200;

/**
 * `active` is false while another page is showing: this page stays mounted to keep its state, so
 * it must leave the keyboard alone then.
 */
export function PlayPage({ active }: { active: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<PuzzleView | null>(null);
  const [spec, setSpec] = useState<PuzzleSpec>(storedSpec);
  /** Per family, the size to come back to when its button is pressed again. */
  const lastSize = useRef<Record<Family, number>>({
    cube: 3,
    pyraminx: 3,
    megaminx: 3,
    faceOctahedron: 3,
    vertexOctahedron: 3,
    faceIcosahedron: 3,
    vertexIcosahedron: 3,
    [spec.family]: spec.size,
  });
  const choose = (next: PuzzleSpec) => {
    lastSize.current[next.family] = next.size;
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
  const [solving, setSolving] = useState<{ progress?: JobProgress; cancel: () => void } | null>(null);
  const [solution, setSolution] = useState<Solved | null>(null);
  const [playing, setPlaying] = useState(false);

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
      onTurn: (turn) => setHistory((h) => record(h, { turn, text: null })),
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

  // A new puzzle: compile it and start solved.
  useEffect(() => {
    let current = true;
    setPuzzle(null);
    setSolution(null);
    setPlaying(false);
    engine.compile({ kind: "compile", puzzle: spec }).then(
      (p) => {
        if (!current) return;
        view.current?.setPuzzle(p);
        setPuzzle(p);
        setScramble([]);
        setHistory(emptyHistory());
        setSolved(true);
        setError(null);
      },
      (e: unknown) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [spec]);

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
    const { spec } = latest.current;
    try {
      const result = await engine.result({ kind: "algorithm", puzzle: spec, moves: text }, "algorithm");
      if (!sameSpec(latest.current.spec, spec)) return false;
      const entries = result.turns.map(entry);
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
      view.current?.playSteadily(entries.map((e) => e.turn));
      setScramble([...now.scramble, ...now.history.done, ...entries]);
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
    setHistory(emptyHistory());
    setSolution(null);
    setPlaying(false);
    setError(null);
  }, []);

  const onSolve = useCallback(async () => {
    const { spec, scramble, history } = latest.current;
    const turns = [...scramble, ...history.done].map((e) => e.turn);
    const asked = JSON.stringify(turns);
    const job = solver.run({ kind: "solve", puzzle: spec, turns }, (progress) =>
      setSolving((s) => s && { ...s, progress }),
    );
    setSolving({ cancel: job.cancel });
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
        ? "Scrambled"
        : "Not solved";

  return (
    <main className="play" hidden={!active}>
      <div className="stage" ref={host} aria-label={puzzle ? `${puzzle.name}, drag a sticker to turn` : "Loading"} />
      <aside className="panel">
        <div className="row families" role="group" aria-label="Puzzle">
          {FAMILIES.map((f) => (
            <button
              key={f.family}
              className={f.family === spec.family ? "primary" : undefined}
              aria-pressed={f.family === spec.family}
              onClick={() => choose({ family: f.family, size: lastSize.current[f.family] })}
            >
              {f.label}
            </button>
          ))}
        </div>
        {FAMILIES.filter((f) => f.family === spec.family).map((f) => (
          <div key={f.family} className="row sizes" role="group" aria-label={`${f.label} size`}>
            {f.sizes.map((n) => (
              <button
                key={n}
                className={n === spec.size ? "primary" : undefined}
                aria-pressed={n === spec.size}
                onClick={() => choose({ family: f.family, size: n })}
              >
                {n}
              </button>
            ))}
          </div>
        ))}

        <p className={`verdict ${solved && scrambled && history.done.length > 0 ? "ok" : ""}`} aria-live="polite">
          {status}
        </p>

        <div className="row">
          <button className="primary" onClick={() => void onScramble()} disabled={!puzzle}>
            Scramble
          </button>
          <button onClick={() => void onSolve()} disabled={!puzzle || solved || solving !== null}>
            Solve
          </button>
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

        {solving && <SolvingNote progress={solving.progress} onCancel={solving.cancel} />}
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
            <h3>Scramble</h3>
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
