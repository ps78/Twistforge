// The solver worker: solves and random-state scrambles, one at a time, in a worker that lives
// between them.
//
// Solvers build tables the first time they solve a puzzle (a few MB, up to about a second), so a
// worker per solve, as the bridge check uses, would build them every time. This worker keeps
// them. Cancelling still has to terminate it, since a running WASM job cannot read messages; the
// next request starts a fresh worker, which builds its tables again.

import type { FinalJobEvent, JobHandle, JobProgress, JobRequest, JobResult } from "@twistforge/engine";
import type { FromWorker, ToWorker } from "./messages";

/** The one job the solver worker is running: its id, how to settle it, and where progress goes. */
interface Running {
  id: number;
  settle: (event: FinalJobEvent) => void;
  onProgress: (progress: JobProgress) => void;
}

/** One solver worker that keeps its tables between jobs and runs one job at a time. */
export class SolverSession {
  private worker: Worker | undefined;
  private nextId = 1;
  private running: Running | undefined;

  /**
   * The worker, started on first use or after a cancel or crash, with its events routed to the
   * running job.
   */
  private start(): Worker {
    if (this.worker) return this.worker;
    const worker = new Worker(new URL("./engine.worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
      const job = this.running;
      if (data.type !== "event" || !job || data.id !== job.id) return;
      if (data.event.type === "progress") {
        job.onProgress(data.event);
        return;
      }
      this.running = undefined;
      job.settle(data.event);
    };
    worker.onerror = (error) => this.stop({ type: "failed", message: `solver worker crashed: ${error.message}` });
    this.worker = worker;
    return worker;
  }

  /** Ends the worker and whatever it was doing. */
  private stop(event: FinalJobEvent) {
    this.worker?.terminate();
    this.worker = undefined;
    const job = this.running;
    this.running = undefined;
    job?.settle(event);
  }

  /** Starts a job; a job still running is cancelled first. */
  run(request: JobRequest, onProgress: (progress: JobProgress) => void = () => {}): JobHandle {
    if (this.running) this.stop({ type: "cancelled" });
    const worker = this.start();
    const id = this.nextId++;
    let settle: (event: FinalJobEvent) => void = () => {};
    const done = new Promise<FinalJobEvent>((resolve) => (settle = resolve));
    this.running = { id, settle, onProgress };
    worker.postMessage({ type: "run", id, request } satisfies ToWorker);
    return {
      done,
      cancel: () => {
        if (this.running?.id === id) this.stop({ type: "cancelled" });
      },
    };
  }

  /** Runs a request to its result; a failure or cancellation rejects. */
  async result<K extends JobResult["kind"]>(
    request: JobRequest,
    kind: K,
    onProgress?: (progress: JobProgress) => void,
  ): Promise<Extract<JobResult, { kind: K }>> {
    const event = await this.run(request, onProgress).done;
    if (event.type === "failed") throw new Error(event.message);
    if (event.type === "cancelled") throw new Error("cancelled");
    if (event.result.kind !== kind) throw new Error(`expected ${kind}, got ${event.result.kind}`);
    return event.result as Extract<JobResult, { kind: K }>;
  }
}

/** The page's solver. */
export const solver = new SolverSession();
