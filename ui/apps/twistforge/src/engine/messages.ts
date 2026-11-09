// Messages between the page and the engine worker. Each carries an id so answers can be matched.

import type { EngineInfo, JobEvent, JobRequest } from "@twistforge/engine";

/** From the page: ask for the engine's version, or run a job. */
export type ToWorker = { type: "info"; id: number } | { type: "run"; id: number; request: JobRequest };

/** From the worker: the engine's version, or one event of a job (progress, then a final one). */
export type FromWorker = { type: "info"; id: number; info: EngineInfo } | { type: "event"; id: number; event: JobEvent };
