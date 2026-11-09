// One long-lived engine worker for quick requests: compile, read moves, name turns, scramble,
// "is it solved". They take microseconds to milliseconds, so starting a worker for each (as long
// jobs do, to be cancellable) would cost more than the work. Requests are answered in the order
// they were sent, since the worker runs one at a time.

import type { CompiledPuzzle, FinalJobEvent, JobRequest, JobResult } from "@twistforge/engine";
import type { FromWorker, ToWorker } from "./messages";

/** Settles the promise of a request that is waiting for its answer. */
type Pending = (event: FinalJobEvent) => void;

/** A long-lived engine worker for quick requests, answered by id in the order they were sent. */
export class EngineSession {
  private worker: Worker | undefined;
  private nextId = 1;
  private readonly pending = new Map<number, Pending>();

  /**
   * The worker, started on first use or after a crash, with its answers routed to their
   * requests.
   */
  private start(): Worker {
    if (this.worker) return this.worker;
    const worker = new Worker(new URL("./engine.worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
      if (data.type !== "event" || data.event.type === "progress") return;
      const settle = this.pending.get(data.id);
      this.pending.delete(data.id);
      settle?.(data.event);
    };
    // A crashed worker fails what it was doing; the next request starts a fresh one.
    worker.onerror = (error) => {
      this.worker = undefined;
      worker.terminate();
      for (const settle of this.pending.values()) settle({ type: "failed", message: `engine worker crashed: ${error.message}` });
      this.pending.clear();
    };
    this.worker = worker;
    return worker;
  }

  /** Runs a request to its final event. */
  run(request: JobRequest): Promise<FinalJobEvent> {
    const worker = this.start();
    const id = this.nextId++;
    return new Promise((resolve) => {
      this.pending.set(id, resolve);
      worker.postMessage({ type: "run", id, request } satisfies ToWorker);
    });
  }

  /** Runs a request and returns its result; a failure rejects with the engine's message. */
  async result<K extends JobResult["kind"]>(request: JobRequest, kind: K): Promise<Extract<JobResult, { kind: K }>> {
    const event = await this.run(request);
    if (event.type === "failed") throw new Error(event.message);
    if (event.type === "cancelled") throw new Error("cancelled");
    if (event.result.kind !== kind) throw new Error(`expected ${kind}, got ${event.result.kind}`);
    return event.result as Extract<JobResult, { kind: K }>;
  }

  /** Compiles a puzzle. */
  compile(request: Extract<JobRequest, { kind: "compile" }>): Promise<CompiledPuzzle> {
    return this.result(request, "compile");
  }
}

/** The page's engine session. */
export const engine = new EngineSession();
