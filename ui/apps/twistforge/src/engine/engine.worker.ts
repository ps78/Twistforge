/// <reference lib="webworker" />
// The engine worker: loads the WASM engine and runs one request at a time.
//
// A job blocks this worker until it ends, which is the point of having a worker: the page stays
// responsive. Cancelling a job is done by terminating the worker (see browserRunner.ts).

import init, { engineInfo, runJob } from "@twistforge/engine/wasm";
import type { FinalJobEvent, JobEvent } from "@twistforge/engine";
import type { FromWorker, ToWorker } from "./messages";

declare const self: DedicatedWorkerGlobalScope;

const ready = init();
/** Sends a typed message to the page. */
const post = (message: FromWorker) => self.postMessage(message);

self.onmessage = async ({ data }: MessageEvent<ToWorker>) => {
  try {
    await ready;
  } catch (error) {
    post({ type: "event", id: data.id, event: { type: "failed", message: `engine failed to load: ${String(error)}` } });
    return;
  }
  switch (data.type) {
    case "info":
      post({ type: "info", id: data.id, info: JSON.parse(engineInfo()) });
      break;
    case "run": {
      const final = runJob(JSON.stringify(data.request), (progress: string) => {
        post({ type: "event", id: data.id, event: JSON.parse(progress) as JobEvent });
      });
      post({ type: "event", id: data.id, event: JSON.parse(final) as FinalJobEvent });
      break;
    }
  }
};
