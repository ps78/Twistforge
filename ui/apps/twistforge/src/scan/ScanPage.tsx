// The Scan page: copy a real puzzle into the app, check that it is a state the puzzle can be in,
// and send it to Play to be solved there (docs/m6-plan.md).
//
// The net is the page's heart: the puzzle's faces unfolded flat, every sticker a cell. It is
// filled by hand (pick a colour, paint) or by the camera (a cube's faces found by themselves as it
// is turned, or guided capture face by face, then classification of the colours read), and corrected
// by hand either way. "Check" sends one label per sticker to the
// engine (`readLook`), which answers with a setup (moves that make the state from solved, which
// Play holds as its scramble) and the label each face shows, or says what is wrong and which
// stickers to look at. After a camera scan the page first tries the cheap fixes itself: swapping
// the colours of two doubtful stickers, each the other's second choice.

import { useCallback, useEffect, useMemo, useState } from "react";
import type { CompiledPuzzle, NamedMove, PuzzleSpec, ReadLookResult, ScanProblem } from "@twistforge/engine";
import { engine } from "../engine/session";
import { solver } from "../engine/solver";
import { AutoCapture, type AutoScan } from "./AutoCapture";
import { CameraCapture, type Captured } from "./CameraCapture";
import { anchorsOf, classify, type Classified, type Rgb } from "./classify";
import { gridSize } from "./collect";
import { layoutNet } from "./net";
import { NetView } from "./NetView";
import { SCANNABLE, scanKey, sizeLabel } from "./puzzles";
import { saveToTestSet } from "./testSet";

/** A puzzle read off a scan, as Play takes it: the setup to hold as its scramble, and the colour of each face. */
export interface ScannedPuzzle {
  spec: PuzzleSpec;
  setup: NamedMove[];
  /** Per face of the compiled puzzle, the colour the scan saw there, `#rrggbb`. */
  faceColours: string[];
}

/** One colour on the palette: the label it is sent as, and how it is drawn. */
interface Swatch {
  label: number;
  colour: string;
  name: string;
}

/** What a click on a sticker does: paint a label, clear it, or step to its next likeliest label. */
type Tool = { kind: "paint"; label: number } | { kind: "clear" } | { kind: "next" };

/** What the last check said, or that one is running. */
type Check =
  | { state: "idle" }
  | { state: "checking"; cancel: () => void; note?: string }
  | { state: "done"; result: ReadLookResult; fixed?: number }
  | { state: "failed"; message: string };

/** A camera scan: what was read, and how it was classified. */
interface Scan {
  samples: Rgb[];
  photos: (Blob | null)[];
  classified: Classified;
}

const SPEC_KEY = "twistforge.scan.puzzle";
/** How many reads the automatic fix-up may try after a camera scan. */
const FIX_TRIES = 12;

/** The puzzle scanned last, or the 3×3×3. */
function storedSpec(): PuzzleSpec {
  try {
    const key = localStorage.getItem(SPEC_KEY);
    const found = SCANNABLE.flatMap((f) => f.specs).find((s) => scanKey(s) === key);
    if (found) return found;
  } catch {
    // No storage: the default.
  }
  return { family: "cube", size: 3 };
}

/** What a problem means, in words for someone holding the puzzle. */
function describe(problem: ScanProblem, puzzle: CompiledPuzzle): string {
  const n = problem.stickers.length;
  switch (problem.kind) {
    case "unreadable":
      return `${n} ${n === 1 ? "sticker has" : "stickers have"} no colour yet.`;
    case "counts": {
      const per = puzzle.stickers.length / puzzle.faces.length;
      return Number.isInteger(per)
        ? `Some colours are used too often or too rarely: each appears ${per} times on this puzzle. The ringed stickers have those colours.`
        : "Some colours are used too often or too rarely. The ringed stickers have those colours.";
    }
    case "piece":
      return "The ringed piece shows colours no piece of this puzzle has.";
    case "duplicate":
      return "The ringed pieces show the same piece more often than the puzzle has it.";
    case "orientation":
      return "Every piece is real, but one of the ringed kind is twisted or flipped in place: check their colours' order.";
    case "parity":
      return "Every piece is real, but two seem swapped: no turns lead there. Check the ringed pieces.";
  }
}

/** Reads labels with the engine; a failure or cancellation rejects. */
const readLook = (spec: PuzzleSpec, labels: (number | null)[]) => solver.result({ kind: "readLook", puzzle: spec, labels }, "readLook");

/**
 * The Scan page. `onSend` hands a checked puzzle to Play. `active` is false while another page
 * shows: the page stays mounted, so what was painted survives a look at Play.
 */
export function ScanPage({ active, onSend }: { active: boolean; onSend: (scan: ScannedPuzzle) => void }) {
  const [spec, setSpec] = useState<PuzzleSpec>(storedSpec);
  const [puzzle, setPuzzle] = useState<CompiledPuzzle | null>(null);
  const [labels, setLabels] = useState<(number | null)[]>([]);
  const [tool, setTool] = useState<Tool>({ kind: "paint", label: 0 });
  const [check, setCheck] = useState<Check>({ state: "idle" });
  const [error, setError] = useState<string | null>(null);
  /** The camera, when it is open: finding the faces itself, or taking them one by one. */
  const [capturing, setCapturing] = useState<"auto" | "manual" | null>(null);
  const [scan, setScan] = useState<Scan | null>(null);
  /** After automatic capture, every way the sides fit together, and which one is shown. */
  const [ways, setWays] = useState<{ all: AutoScan[]; shown: number } | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  // A new puzzle: compile it and start from its solved look, painted by hand.
  useEffect(() => {
    let current = true;
    setPuzzle(null);
    setCheck({ state: "idle" });
    setScan(null);
    setWays(null);
    setCapturing(null);
    engine.compile({ kind: "compile", puzzle: spec }).then(
      (p) => {
        if (!current) return;
        setPuzzle(p);
        setLabels(p.stickers.map((s) => s.face));
        setTool({ kind: "paint", label: 0 });
        setError(null);
      },
      (e: unknown) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [spec]);

  const net = useMemo(() => (puzzle ? layoutNet(puzzle) : null), [puzzle]);
  /** The cube's size, where the camera can find the faces by itself. */
  const grid = useMemo(() => (puzzle ? gridSize(puzzle) : null), [puzzle]);
  // By hand, the app's colours, one label per face colour; after a camera scan, the colours the
  // camera saw, one label per colour group it found.
  const palette: Swatch[] = useMemo(() => {
    if (!puzzle) return [];
    if (scan) return scan.classified.colours.map((colour, i) => ({ label: i, colour, name: `Colour ${i + 1}` }));
    return puzzle.faces.map((f, i) => ({ label: i, colour: f.colour, name: f.name }));
  }, [puzzle, scan]);
  const colourOf = useCallback((label: number | null) => (label === null ? null : (palette.find((s) => s.label === label)?.colour ?? null)), [palette]);

  /** Applies the tool to one sticker; any change makes the last check stale. */
  const stroke = useCallback(
    (sticker: number, start: boolean) => {
      // Stepping through likely colours is one sticker per click, not a stroke.
      if (tool.kind === "next" && !start) return;
      setLabels((now) => {
        const next = [...now];
        if (tool.kind === "paint") next[sticker] = tool.label;
        else if (tool.kind === "clear") next[sticker] = null;
        else {
          const ranked = scan?.classified.ranked[sticker] ?? palette.map((s) => s.label);
          const at = ranked.indexOf(now[sticker] ?? -1);
          next[sticker] = ranked[(at + 1) % ranked.length]!;
        }
        return next[sticker] === now[sticker] ? now : next;
      });
      setCheck((c) => (c.state === "checking" ? c : { state: "idle" }));
      setSaved(null);
    },
    [tool, scan, palette],
  );

  /** Sends labels to the engine and keeps what it says. */
  const runCheck = (labels: (number | null)[]) => {
    const job = solver.run({ kind: "readLook", puzzle: spec, labels });
    setCheck({ state: "checking", cancel: job.cancel });
    void job.done.then((event) => {
      if (event.type === "done" && event.result.kind === "readLook") setCheck({ state: "done", result: event.result });
      else if (event.type === "failed") setCheck({ state: "failed", message: event.message });
      else setCheck({ state: "idle" });
    });
  };

  /**
   * After a camera scan: classifies the colours, checks, and while the engine says no, tries
   * swapping the labels of two doubtful stickers it points at, each the other's second choice
   * (so the counts still hold), least sure first.
   */
  const onCaptured = useCallback(
    async (captured: Captured) => {
      if (!puzzle) return;
      setCapturing(null);
      setWays(null);
      const sizes = puzzle.faces.map((_, f) => puzzle.stickers.filter((s) => s.face === f).length);
      const classified = classify(captured.samples, sizes, anchorsOf(puzzle), puzzle.stickers.map((s) => s.face));
      setScan({ samples: captured.samples, photos: captured.photos, classified });
      setTool({ kind: "next" });
      setSaved(null);
      let current = classified.labels.slice();
      setLabels(current);
      let cancelled = false;
      setCheck({ state: "checking", cancel: () => (cancelled = true), note: "Reading the colours…" });
      const tried = new Set<string>();
      try {
        let result = await readLook(spec, current);
        let fixes = 0;
        for (let attempt = 0; !result.valid && attempt < FIX_TRIES && !cancelled; attempt++) {
          const doubtful = [...new Set(result.problems.filter((p) => p.kind !== "counts" && p.kind !== "unreadable").flatMap((p) => p.stickers))].sort(
            (a, b) => classified.confidence[a]! - classified.confidence[b]!,
          );
          const swap = findSwap(doubtful.slice(0, 12), current, classified, tried);
          if (!swap) break;
          const [a, b] = swap;
          tried.add(`${a}:${b}`);
          const next = current.slice();
          [next[a], next[b]] = [next[b]!, next[a]!];
          const tryIt = await readLook(spec, next);
          // Keep a swap only when it reads, or leaves fewer problems to look at.
          if (tryIt.valid || tryIt.problems.flatMap((p) => p.stickers).length < result.problems.flatMap((p) => p.stickers).length) {
            current = next;
            result = tryIt;
            fixes++;
            setLabels(current);
          }
        }
        if (!cancelled) setCheck({ state: "done", result, fixed: fixes });
        else setCheck({ state: "idle" });
      } catch (e) {
        setCheck({ state: "failed", message: String(e instanceof Error ? e.message : e) });
      }
    },
    [puzzle, spec],
  );

  /** Shows one of the ways automatic capture found, and has the engine read it. */
  const showWay = (all: AutoScan[], shown: number) => {
    const way = all[shown]!;
    setCapturing(null);
    setWays({ all, shown });
    setScan(way);
    setTool({ kind: "next" });
    setSaved(null);
    setLabels(way.classified.labels);
    runCheck(way.classified.labels);
  };

  const result = check.state === "done" ? check.result : null;
  const ringed = useMemo(() => new Set(result?.problems.flatMap((p) => p.stickers) ?? []), [result]);
  // After a camera scan, the stickers it was least sure of are marked until the scan is checked.
  const doubtful = useMemo(() => {
    if (!scan || result?.valid) return new Set<number>();
    return new Set([...scan.classified.confidence.keys()].filter((i) => scan.classified.confidence[i]! < 6));
  }, [scan, result]);

  /** Hands the checked puzzle to Play, in the colours it was painted or seen in. */
  const onSendToPlay = () => {
    if (!result?.valid) return;
    onSend({
      spec,
      setup: result.turns,
      faceColours: result.faceLabels.map((label) => colourOf(label) ?? "#888888"),
    });
  };

  /** Keeps this scan for the classifier's test set (development only): colours, truth and photos. */
  const onKeep = async () => {
    if (!scan || !result?.valid) return;
    try {
      setSaved(`Saved as ${await saveToTestSet(spec, scan.samples, labels as number[], scan.classified.labels, scan.photos)}.`);
    } catch (e) {
      setSaved(`Not saved: ${String(e instanceof Error ? e.message : e)}`);
    }
  };

  const family = SCANNABLE.find((f) => f.family === spec.family) ?? SCANNABLE[0]!;
  // Switches to another puzzle and remembers it for the next visit.
  const choose = (next: PuzzleSpec) => {
    setSpec(next);
    try {
      localStorage.setItem(SPEC_KEY, scanKey(next));
    } catch {
      // Not remembered.
    }
  };
  const unpainted = labels.filter((l) => l === null).length;
  const fills = labels.map((l) => colourOf(l));

  if (capturing && puzzle && net) {
    // Without the page's own layout: the capture covers the window, and nothing behind it may scroll.
    return (
      <main hidden={!active}>
        {active &&
          (capturing === "auto" && grid ? (
            <AutoCapture
              spec={spec}
              puzzle={puzzle}
              net={net}
              n={grid}
              onDone={(all) => showWay(all, 0)}
              onManual={() => setCapturing("manual")}
              onCancel={() => setCapturing(null)}
            />
          ) : (
            <CameraCapture
              puzzle={puzzle}
              net={net}
              onDone={(c) => void onCaptured(c)}
              onCancel={() => setCapturing(null)}
              onAutomatic={grid ? () => setCapturing("auto") : undefined}
            />
          ))}
      </main>
    );
  }

  return (
    <main className="scan" hidden={!active}>
      <div className="net-stage">
        {puzzle && net ? (
          <NetView
            puzzle={puzzle}
            net={net}
            fills={fills}
            ringed={new Set([...ringed, ...doubtful])}
            onStroke={stroke}
            label={`${puzzle.name}, unfolded: click or drag over stickers to paint them`}
          />
        ) : (
          <p className="hint">{error ?? "Loading…"}</p>
        )}
      </div>

      <aside className="panel">
        <h2>Scan</h2>
        <div className="row">
          <select aria-label="Puzzle" value={family.family} onChange={(e) => choose(SCANNABLE.find((f) => f.family === e.target.value)!.specs[0]!)}>
            {SCANNABLE.map((f) => (
              <option key={f.family} value={f.family}>
                {f.label}
              </option>
            ))}
          </select>
          {family.specs.length > 1 && (
            <select aria-label="Size" value={scanKey(spec)} onChange={(e) => choose(family.specs.find((s) => scanKey(s) === e.target.value)!)}>
              {family.specs.map((s) => (
                <option key={scanKey(s)} value={scanKey(s)}>
                  {sizeLabel(s)}
                </option>
              ))}
            </select>
          )}
        </div>

        <div className="row">
          <button className="primary" onClick={() => setCapturing(grid ? "auto" : "manual")} disabled={!puzzle}>
            Use the camera
          </button>
        </div>
        <p className="hint">
          {scan
            ? "The colours as the camera saw them. Click a sticker to step it to its next likeliest colour, or pick a colour and paint."
            : "Or copy the puzzle by hand: pick a colour, then click or drag over the stickers to paint them as your puzzle shows them, holding it with any face to the front."}
        </p>

        <div className="palette" role="radiogroup" aria-label="What a click on a sticker does">
          {scan && (
            <button
              role="radio"
              aria-checked={tool.kind === "next"}
              title="Next likeliest colour"
              className={`swatch next${tool.kind === "next" ? " chosen" : ""}`}
              onClick={() => setTool({ kind: "next" })}
            >
              ↻
            </button>
          )}
          {palette.map((s) => (
            <button
              key={s.label}
              role="radio"
              aria-checked={tool.kind === "paint" && tool.label === s.label}
              aria-label={`Paint ${s.name}`}
              title={s.name}
              className={`swatch${tool.kind === "paint" && tool.label === s.label ? " chosen" : ""}`}
              style={{ background: s.colour }}
              onClick={() => setTool({ kind: "paint", label: s.label })}
            />
          ))}
          <button
            role="radio"
            aria-checked={tool.kind === "clear"}
            aria-label="No colour"
            title="No colour: not seen yet"
            className={`swatch empty${tool.kind === "clear" ? " chosen" : ""}`}
            onClick={() => setTool({ kind: "clear" })}
          />
        </div>

        <div className="row">
          <button
            onClick={() => {
              if (!puzzle) return;
              setScan(null);
              setWays(null);
              setLabels(puzzle.stickers.map((s) => s.face));
              setTool({ kind: "paint", label: 0 });
              setCheck({ state: "idle" });
            }}
            disabled={!puzzle}
          >
            Solved
          </button>
          <button
            onClick={() => {
              setLabels((l) => l.map(() => null));
              setCheck({ state: "idle" });
            }}
            disabled={!puzzle}
          >
            Clear
          </button>
        </div>

        <div className="row">
          <button className="primary" onClick={() => runCheck(labels)} disabled={!puzzle || check.state === "checking"}>
            Check
          </button>
          <button onClick={onSendToPlay} disabled={!result?.valid} title="Open it on the Play page, to solve it there">
            Send to Play
          </button>
        </div>

        <div aria-live="polite">
          {check.state === "checking" && (
            <p className="hint">
              {check.note ?? "Checking…"}{" "}
              <button className="link" onClick={check.cancel}>
                Cancel
              </button>
            </p>
          )}
          {check.state === "failed" && <p className="error">Could not check: {check.message}</p>}
          {result?.valid && (
            <p className="verdict ok">
              This is a real {puzzle?.name}. {result.turns.length === 0 ? "It is solved." : "Send it to Play to solve it."}
              {check.state === "done" && check.fixed ? ` (${check.fixed} doubtful ${check.fixed === 1 ? "pair was" : "pairs were"} swapped to get there.)` : ""}
            </p>
          )}
          {ways && ways.all.length > 1 && (
            <p className="hint">
              These sides fit together in {ways.all.length} ways, and the camera cannot tell which: compare this one with your puzzle.{" "}
              <button className="link" onClick={() => showWay(ways.all, (ways.shown + 1) % ways.all.length)}>
                Show the next ({ways.shown + 1} of {ways.all.length})
              </button>
            </p>
          )}
          {result && !result.valid && puzzle && (
            <ul className="problems">
              {result.problems.map((p, i) => (
                <li key={i} className="error">
                  {describe(p, puzzle)}
                </li>
              ))}
            </ul>
          )}
          {scan && !result?.valid && doubtful.size > 0 && check.state !== "checking" && (
            <p className="hint">The camera was least sure of the {doubtful.size} ringed stickers: look at those first.</p>
          )}
          {check.state === "idle" && unpainted > 0 && puzzle && (
            <p className="hint">
              {unpainted} of {puzzle.stickers.length} stickers not painted yet.
            </p>
          )}
        </div>

        {import.meta.env.DEV && scan && result?.valid && (
          <div className="row">
            <button onClick={() => void onKeep()} title="Development only: saves the colours, the checked labels and small photos into the repository's test set">
              Keep for the test set
            </button>
            {saved && <span className="hint">{saved}</span>}
          </div>
        )}
      </aside>
    </main>
  );
}

/**
 * A pair of doubtful stickers whose labels differ and are each the other's second choice, not
 * tried before: swapping them keeps every colour's count.
 */
function findSwap(doubtful: number[], labels: number[], classified: Classified, tried: Set<string>): [number, number] | null {
  for (const a of doubtful)
    for (const b of doubtful) {
      if (a >= b || labels[a] === labels[b] || tried.has(`${a}:${b}`)) continue;
      const secondA = classified.ranked[a]!.find((l) => l !== labels[a]);
      const secondB = classified.ranked[b]!.find((l) => l !== labels[b]);
      if (secondA === labels[b] && secondB === labels[a]) return [a, b];
    }
  return null;
}
