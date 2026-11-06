// The Play page: one cube in 3D, turned by dragging, by keys or by typed notation, with scramble,
// undo, redo and reset.
//
// Who knows what: the view animates and knows which pieces a layer holds; the engine reads and
// names moves and says whether the puzzle looks solved; this page keeps the history. Every move is
// a turn here, so a drag, a key and a typed sequence are recorded the same way.

import { useCallback, useEffect, useRef, useState } from "react";
import type { CompiledPuzzle, NamedMove, PuzzleSpec, Turn } from "@twistforge/engine";
import { PuzzleView, type ViewStats } from "@twistforge/render";
import { emptyHistory, invertTurn, record, redo, undo, type History } from "@twistforge/runtime";
import { engine } from "../engine/session";

/** A move as the page records it: the turn, and its name once the engine has given one. */
interface Entry {
  turn: Turn;
  text: string | null;
}

const SIZES = [2, 3, 4, 5, 6, 7, 8, 9, 10] as const;
const SIZE_KEY = "twistforge.play.size";
const SPEED_KEY = "twistforge.play.speed";
/** A scramble plays in about this long, whatever its length. */
const SCRAMBLE_MS = 1800;

function stored(key: string, fallback: number, valid: (n: number) => boolean): number {
  try {
    const n = Number(localStorage.getItem(key));
    return valid(n) ? n : fallback;
  } catch {
    return fallback;
  }
}

function store(key: string, value: number) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Private windows may refuse; the setting just is not remembered.
  }
}

/** A seed below 2⁵³, from the browser's randomness: the engine has none of its own. */
function randomSeed(): number {
  const [high, low] = crypto.getRandomValues(new Uint32Array(2));
  return (high! & 0x1fffff) * 2 ** 32 + low!;
}

const entry = (m: NamedMove): Entry => ({ turn: { axis: m.axis, layers: m.layers, amount: m.amount }, text: m.text });

export function PlayPage() {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<PuzzleView | null>(null);
  const [size, setSize] = useState(() => stored(SIZE_KEY, 3, (n) => n >= 2 && n <= 10));
  const [speed, setSpeed] = useState(() => stored(SPEED_KEY, 1, (n) => n >= 0.25 && n <= 4));
  const [puzzle, setPuzzle] = useState<CompiledPuzzle | null>(null);
  const [scramble, setScramble] = useState<Entry[]>([]);
  const [history, setHistory] = useState<History<Entry>>(emptyHistory);
  const [solved, setSolved] = useState(true);
  const [input, setInput] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [stats, setStats] = useState<ViewStats | null>(null);

  const spec: PuzzleSpec = { family: "cube", size };
  // Handlers registered once (keys, the view's callback) read the latest values from here.
  const latest = useRef({ puzzle, history, spec });
  latest.current = { puzzle, history, spec };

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

  // A new size: compile it and start solved.
  useEffect(() => {
    let current = true;
    setPuzzle(null);
    engine.compile({ kind: "compile", puzzle: { family: "cube", size } }).then(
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
  }, [size]);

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
      if (latest.current.spec.size !== spec.size) return false;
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
      const result = await engine.result({ kind: "scramble", puzzle: spec, seed: randomSeed() }, "scramble");
      if (latest.current.spec.size !== spec.size) return;
      const entries = result.turns.map(entry);
      view.current?.reset();
      view.current?.playAll(
        entries.map((e) => e.turn),
        SCRAMBLE_MS,
      );
      setScramble(entries);
      setHistory(emptyHistory());
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const onReset = useCallback(() => {
    view.current?.reset();
    setScramble([]);
    setHistory(emptyHistory());
    setError(null);
  }, []);

  // Keys: a move letter turns clockwise, with Shift anticlockwise; Ctrl+Z undoes, Ctrl+Y or
  // Ctrl+Shift+Z redoes. Typing in a field is left alone.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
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
    <main className="play">
      <div className="stage" ref={host} aria-label={puzzle ? `${puzzle.name} cube, drag a sticker to turn` : "Loading"} />
      <aside className="panel">
        <div className="row sizes" role="group" aria-label="Cube size">
          {SIZES.map((n) => (
            <button
              key={n}
              className={n === size ? "primary" : undefined}
              aria-pressed={n === size}
              onClick={() => {
                setSize(n);
                store(SIZE_KEY, n);
              }}
            >
              {n}
            </button>
          ))}
        </div>

        <p className={`verdict ${solved && scrambled && history.done.length > 0 ? "ok" : ""}`} aria-live="polite">
          {status}
        </p>

        <div className="row">
          <button className="primary" onClick={() => void onScramble()} disabled={!puzzle}>
            Scramble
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
            placeholder="Type moves: R U R' U'"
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

        {scrambled && (
          <section>
            <h3>Scramble</h3>
            <p className="moves">{scramble.map((e) => e.text).join(" ")}</p>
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
          Drag a sticker to turn its layer; drag the background to look around. Keys: R L U D F B, M E S, x y z, with
          Shift to turn back. Ctrl+Z undo, Ctrl+Y redo.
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
