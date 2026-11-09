// Runs engine jobs on the device, in the WASM engine worker.

import { isFinal, type EngineInfo, type FinalJobEvent, type JobRunner } from "@twistforge/engine";
import type { FromWorker, ToWorker } from "./messages";

/** A fresh engine worker; the bundler finds the worker module from this exact `new URL` form. */
const startWorker = () => new Worker(new URL("./engine.worker.ts", import.meta.url), { type: "module" });

/**
 * Each job gets a worker of its own, so cancelling one is simply terminating its worker: a
 * running WASM job cannot read messages, so there is no gentler way to interrupt it while the
 * engine is single-threaded. Starting a worker costs a few milliseconds of WASM compilation.
 */
export const runInBrowser: JobRunner = (request, onProgress) => {
  const worker = startWorker();
  let settle: (event: FinalJobEvent) => void = () => {};
  const done = new Promise<FinalJobEvent>((resolve) => {
    settle = (event) => {
      worker.terminate();
      resolve(event);
    };
  });
  worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
    if (data.type !== "event") return;
    if (isFinal(data.event)) settle(data.event);
    else onProgress(data.event);
  };
  worker.onerror = (error) => settle({ type: "failed", message: `engine worker crashed: ${error.message}` });
  worker.postMessage({ type: "run", id: 1, request } satisfies ToWorker);
  return { done, cancel: () => settle({ type: "cancelled" }) };
};

/** The version of the engine the browser runs. */
export function browserEngineInfo(): Promise<EngineInfo> {
  const worker = startWorker();
  return new Promise<EngineInfo>((resolve, reject) => {
    worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
      if (data.type === "info") resolve(data.info);
      else if (data.event.type === "failed") reject(new Error(data.event.message));
    };
    worker.onerror = (error) => reject(new Error(error.message));
    worker.postMessage({ type: "info", id: 1 } satisfies ToWorker);
  }).finally(() => worker.terminate());
}
