// The solution player: the solution's moves with the next one highlighted, and controls to step,
// play, pause and scrub through it. It holds no position of its own: the page reads the position
// off the history (see `solutionStep`), so undo and redo move through the solution too.

import { useEffect, useRef } from "react";
import { METHOD_NAMES, type JobProgress, type SolveResult } from "@twistforge/engine";

/** What the solution player shows, and how it tells the page to move through the solution. */
export interface SolutionPanelProps {
  result: SolveResult;
  /** Moves of the solution made so far, or null once the puzzle has left the solution. */
  step: number | null;
  playing: boolean;
  onGoTo: (step: number) => void;
  onTogglePlay: () => void;
  onClose: () => void;
}

/**
 * The solution player: method and move counts, step and scrub controls, and the moves with the
 * next one highlighted (each one a jump to that point).
 */
export function SolutionPanel({ result, step, playing, onGoTo, onTogglePlay, onClose }: SolutionPanelProps) {
  const total = result.turns.length;
  const next = useRef<HTMLSpanElement>(null);
  // Braces: browsers now return a promise from scrollIntoView, and an effect may only return a
  // clean-up function.
  useEffect(() => {
    next.current?.scrollIntoView({ block: "nearest" });
  }, [step]);
  const at = step ?? 0;
  const kind = result.optimal ? "Optimal" : "Efficient";
  const { htm, qtm, stm } = result.metrics;

  return (
    <section className="solution" aria-label="Solution">
      <h3>
        Solution <span className="count">{total === 1 ? "1 move" : `${total} moves`}</span>
        <button className="close" onClick={onClose} aria-label="Close the solution" title="Close">
          ×
        </button>
      </h3>
      <p className="method">
        <strong>{kind}</strong> · {METHOD_NAMES[result.method]} · {htm} HTM, {qtm} QTM
        {stm !== htm ? `, ${stm} STM` : ""}
      </p>
      {step === null ? (
        <p className="hint">The puzzle has changed since this solution was found. Solve again for a new one.</p>
      ) : (
        <>
          <div className="row player" role="group" aria-label="Play the solution">
            <button onClick={() => onGoTo(0)} disabled={at === 0} aria-label="To the start" title="To the start">
              «
            </button>
            <button onClick={() => onGoTo(at - 1)} disabled={at === 0} aria-label="One move back" title="One move back">
              ‹
            </button>
            <button className="primary wide" onClick={onTogglePlay} disabled={!playing && at === total}>
              {playing ? "Pause" : at === total ? "Done" : at === 0 ? "Play" : "Resume"}
            </button>
            <button
              onClick={() => onGoTo(at + 1)}
              disabled={at === total}
              aria-label="One move forward"
              title="One move forward"
            >
              ›
            </button>
            <button onClick={() => onGoTo(total)} disabled={at === total} aria-label="To the end" title="To the end">
              »
            </button>
          </div>
          <input
            className="scrub"
            type="range"
            min={0}
            max={total}
            value={at}
            onChange={(e) => onGoTo(Number(e.target.value))}
            aria-label="Position in the solution"
          />
        </>
      )}
      <p className="moves solution-moves">
        {result.turns.map((m, i) => (
          <span
            key={i}
            ref={i === at ? next : undefined}
            className={step === null ? undefined : i < at ? "made" : i === at ? "next" : undefined}
            onClick={step === null ? undefined : () => onGoTo(i)}
          >
            {m.text}
          </span>
        ))}
        {total === 0 && "Already solved."}
      </p>
      <p className="count">
        {step === null ? "" : `${at} of ${total}`}
      </p>
    </section>
  );
}

/**
 * What is shown while a solve runs: positions searched and time so far, with Cancel. An optimal
 * search on the server also shows the length it is trying, which grows by one each time no
 * solution of the length before was found.
 */
export function SolvingNote({
  progress,
  onCancel,
  optimal = false,
}: {
  progress?: JobProgress;
  onCancel: () => void;
  optimal?: boolean;
}) {
  return (
    <section className="solving" aria-live="polite">
      <p>
        {optimal ? "Searching for a shortest solution on the server…" : "Solving…"}{" "}
        <span className="count">
          {progress
            ? `${optimal && progress.depth > 0 ? `trying ${progress.depth} moves · ` : ""}${progress.nodes.toLocaleString()} positions · ${(progress.elapsedMs / 1000).toFixed(1)} s`
            : ""}
        </span>
      </p>
      <button onClick={onCancel}>Cancel</button>
    </section>
  );
}
