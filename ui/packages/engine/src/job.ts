// A running job, the same shape whichever bridge runs it.
//
// The browser worker and the solver service both start a job, report progress and end with one
// final event. Code above them (the UI) sees only this, so a solve can move between the device
// and the server without the page noticing.

import type { FinalJobEvent, JobEvent, JobProgress, JobRequest, JobResult } from "./protocol";

/** A job that has been started. */
export interface JobHandle {
  /** Resolves with the final event. Never rejects: failures are `failed` events. */
  done: Promise<FinalJobEvent>;
  /** Asks the job to stop; `done` then resolves with `cancelled` (or the result, if it won the race). */
  cancel(): void;
}

/** Starts a job somewhere. One per bridge. */
export type JobRunner = (request: JobRequest, onProgress: (progress: JobProgress) => void) => JobHandle;

/** What a page shows about one job. */
export type JobView =
  | { status: "idle" }
  | { status: "running"; progress?: JobProgress }
  | { status: "done"; result: JobResult; progress?: JobProgress }
  | { status: "failed"; message: string }
  | { status: "cancelled"; progress?: JobProgress };

/** The view after `event`. A final event fixes the view; nothing changes it afterwards. */
export function nextView(view: JobView, event: JobEvent): JobView {
  if (view.status !== "running") {
    return view;
  }
  switch (event.type) {
    case "progress":
      return { status: "running", progress: event };
    case "done":
      return { status: "done", result: event.result, progress: view.progress };
    case "failed":
      return { status: "failed", message: event.message };
    case "cancelled":
      return { status: "cancelled", progress: view.progress };
  }
}

/** Whether two results are the same answer: the cross-bridge check of M0. */
export function sameResult(a: JobResult, b: JobResult): boolean {
  return (
    a.kind === b.kind &&
    a.order === b.order &&
    a.complete === b.complete &&
    a.distances.length === b.distances.length &&
    a.distances.every((count, depth) => count === b.distances[depth])
  );
}
