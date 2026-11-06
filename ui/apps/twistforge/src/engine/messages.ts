// Messages between the page and the engine worker. Each carries an id so answers can be matched.

import type { EngineInfo, JobEvent, JobRequest } from "@twistforge/engine";

export type ToWorker = { type: "info"; id: number } | { type: "run"; id: number; request: JobRequest };

export type FromWorker = { type: "info"; id: number; info: EngineInfo } | { type: "event"; id: number; event: JobEvent };
