// Reading the solution player's position off the history.

import { describe, expect, it } from "vitest";
import { solutionStep } from "./solution";

/** Moves here are their names, so two are the same when the names are. */
const same = (a: string, b: string) => a === b;

describe("solutionStep", () => {
  const base = ["R", "U"];
  const solution = ["U'", "R'"];

  it("counts the solution's moves made after the base", () => {
    expect(solutionStep(["R", "U"], base, solution, same)).toBe(0);
    expect(solutionStep(["R", "U", "U'"], base, solution, same)).toBe(1);
    expect(solutionStep(["R", "U", "U'", "R'"], base, solution, same)).toBe(2);
  });

  it("is null once the history leaves the solution", () => {
    expect(solutionStep(["R"], base, solution, same)).toBeNull();
    expect(solutionStep(["R", "F"], base, solution, same)).toBeNull();
    expect(solutionStep(["R", "U", "F"], base, solution, same)).toBeNull();
    expect(solutionStep(["R", "U", "U'", "R'", "F"], base, solution, same)).toBeNull();
  });
});
