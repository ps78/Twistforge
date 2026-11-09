// The WASM engine in Node, synchronously: for tests that check TypeScript against the real
// engine (the runtime's state, the renderer's drag picking). The browser never imports this; it
// runs the engine in a worker (apps/twistforge/src/engine).

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { initSync, runJob } from "../pkg/twistforge_wasm.js";
import type { CompiledPuzzle, FinalJobEvent, JobRequest, JobResult, PuzzleSpec } from "./protocol";

let loaded = false;

/** Loads the WASM engine once, synchronously, from the built `pkg/`. */
function load() {
  if (!loaded) {
    const wasm = fileURLToPath(new URL("../pkg/twistforge_wasm_bg.wasm", import.meta.url));
    initSync({ module: readFileSync(wasm) });
    loaded = true;
  }
}

/** Runs a request to its final event. Needs `pnpm wasm` to have built `pkg/`. */
export function runSync(request: JobRequest): FinalJobEvent {
  load();
  return JSON.parse(runJob(JSON.stringify(request), () => true)) as FinalJobEvent;
}

/** Runs a request and returns its result, throwing if it did not finish. */
export function resultSync(request: JobRequest): JobResult {
  const event = runSync(request);
  if (event.type !== "done") {
    throw new Error(`engine: ${event.type === "failed" ? event.message : event.type}`);
  }
  return event.result;
}

/** Compiles a puzzle. */
export function compileSync(puzzle: PuzzleSpec): CompiledPuzzle {
  const result = resultSync({ kind: "compile", puzzle });
  if (result.kind !== "compile") throw new Error(`expected a compiled puzzle, got ${result.kind}`);
  return result;
}
