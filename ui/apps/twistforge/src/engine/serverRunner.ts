// Runs engine jobs on the solver service, through the host's /api/solve.
//
// POST starts the job, a server-sent event stream reports it, DELETE cancels it. The events are
// the same JSON the worker posts, so the page cannot tell the two apart.

import type { FinalJobEvent, JobProgress, JobRunner } from "@twistforge/engine";

const FINAL_EVENTS = ["done", "failed", "cancelled"] as const;

/**
 * Runs a job on the solver service. A cancel that arrives before the service has answered with
 * the job's id is remembered and sent as soon as the id is known.
 */
export const runOnServer: JobRunner = (request, onProgress) => {
  let jobId: string | undefined;
  let cancelRequested = false;
  // Fire and forget: the event stream reports the cancellation.
  const cancelOnServer = () => {
    if (jobId) void fetch(`/api/solve/jobs/${jobId}`, { method: "DELETE" });
  };

  // Starts the job, then follows its event stream to the final event; never rejects.
  const done = (async (): Promise<FinalJobEvent> => {
    const started = await fetch("/api/solve", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(request),
    });
    if (!started.ok) {
      return { type: "failed", message: `the server answered ${started.status} ${started.statusText}` };
    }
    jobId = ((await started.json()) as { jobId: string }).jobId;
    if (cancelRequested) cancelOnServer();

    return new Promise<FinalJobEvent>((resolve) => {
      const source = new EventSource(`/api/solve/jobs/${jobId}/events`);
      source.addEventListener("progress", (e) => onProgress(JSON.parse(e.data) as JobProgress));
      for (const name of FINAL_EVENTS) {
        source.addEventListener(name, (e) => {
          source.close();
          resolve(JSON.parse(e.data) as FinalJobEvent);
        });
      }
      // A dropped connection is retried by EventSource itself, and the service keeps a finished
      // job's answer for a while. Only a stream that gives up for good is a failure.
      source.onerror = () => {
        if (source.readyState === EventSource.CLOSED) {
          resolve({ type: "failed", message: "lost the connection to the server" });
        }
      };
    });
  })().catch((error: unknown) => ({ type: "failed", message: String(error) }) as const);

  return {
    done,
    cancel: () => {
      cancelRequested = true;
      cancelOnServer();
    },
  };
};
