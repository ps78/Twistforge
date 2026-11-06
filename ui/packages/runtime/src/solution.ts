// Where a solution stands against the history.
//
// A solution is made for the moves made up to the moment it was asked for (`base`). Playing it
// appends its moves to the history one by one; undo and redo walk back and forth through it like
// through any other moves. So the player's position needs no state of its own: it is read off the
// history. Any other move (a drag, a typed move, a new scramble) leaves the solution behind, and
// then it no longer applies.

/**
 * How many of `solution`'s moves the history has made since `base`, or `null` when the history
 * no longer starts with `base` followed by the start of the solution.
 */
export function solutionStep<T>(
  done: readonly T[],
  base: readonly T[],
  solution: readonly T[],
  same: (a: T, b: T) => boolean,
): number | null {
  if (done.length < base.length) return null;
  for (let i = 0; i < base.length; i++) if (!same(done[i]!, base[i]!)) return null;
  const made = done.length - base.length;
  if (made > solution.length) return null;
  for (let i = 0; i < made; i++) if (!same(done[base.length + i]!, solution[i]!)) return null;
  return made;
}
