// Undo and redo as an immutable value, so a React page can keep it in state as it is.
//
// The history holds whatever the page calls a move (a turn with its name, say). Undoing hands
// back the move to turn back; the caller applies its inverse. A new move after an undo drops the
// moves that could have been redone, as every editor does.

/** Moves made, and moves undone that can be made again (the next one to redo last). */
export interface History<T> {
  readonly done: readonly T[];
  readonly undone: readonly T[];
}

/** A history with nothing in it. */
export function emptyHistory<T>(): History<T> {
  return { done: [], undone: [] };
}

/** The history after making `move`. */
export function record<T>(history: History<T>, move: T): History<T> {
  return { done: [...history.done, move], undone: [] };
}

/** Takes back the last move: the new history and the move to turn back, or nothing to undo. */
export function undo<T>(history: History<T>): [History<T>, T] | undefined {
  const move = history.done.at(-1);
  if (move === undefined) return undefined;
  return [{ done: history.done.slice(0, -1), undone: [...history.undone, move] }, move];
}

/** Makes the last undone move again: the new history and the move to make, or nothing to redo. */
export function redo<T>(history: History<T>): [History<T>, T] | undefined {
  const move = history.undone.at(-1);
  if (move === undefined) return undefined;
  return [{ done: [...history.done, move], undone: history.undone.slice(0, -1) }, move];
}

/** The history with each move replaced: to fill in names the engine sent after the fact. */
export function mapHistory<T>(history: History<T>, f: (move: T) => T): History<T> {
  return { done: history.done.map(f), undone: history.undone.map(f) };
}
