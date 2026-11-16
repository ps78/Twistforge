// The status page: what is running where, and the bridge check, which proves that the engine
// answers through both bridges and that the answers agree. Since M1 it also counts cube states,
// the compiler's oracle, in the browser and on the server.

import { useEffect, useRef, useState } from "react";
import {
  describeResult,
  nextView,
  sameResult,
  type EngineInfo,
  type JobHandle,
  type JobRequest,
  type JobRunner,
  type JobView,
} from "@twistforge/engine";
import { browserEngineInfo, runInBrowser } from "./engine/browserRunner";
import { runOnServer } from "./engine/serverRunner";
import { DEFAULT_SAMPLE, SAMPLES } from "./samples";

/** The parts of the host's `/api/health` report this page shows. */
interface Health {
  solver: { reachable: boolean; engine: EngineInfo | null; optimal: string | null };
  database: string;
}

/**
 * The status page: which engine runs in the browser and behind the host, whether the database
 * answers, and the bridge check that runs one sample job through both bridges and compares them.
 */
export function StatusPage() {
  const [browserInfo, setBrowserInfo] = useState<EngineInfo | string>("loading…");
  const [health, setHealth] = useState<Health | string>("loading…");
  const [sampleId, setSampleId] = useState<string>(DEFAULT_SAMPLE.id);
  const [browserJob, setBrowserJob] = useState<JobView>({ status: "idle" });
  const [serverJob, setServerJob] = useState<JobView>({ status: "idle" });

  useEffect(() => {
    browserEngineInfo().then(setBrowserInfo, (error: unknown) => setBrowserInfo(`failed: ${String(error)}`));
    fetch("/api/health")
      .then((r) => (r.ok ? (r.json() as Promise<Health>) : Promise.reject(new Error(`${r.status}`))))
      .then(setHealth, (error: unknown) => setHealth(`host unreachable (${String(error)})`));
  }, []);

  const sample = SAMPLES.find((s) => s.id === sampleId) ?? DEFAULT_SAMPLE;
  const both = browserJob.status === "done" && serverJob.status === "done";

  return (
    <main className="status">
      <section className="card">
        <h2>Status</h2>
        <dl>
          <dt>Engine in this browser</dt>
          <dd>{typeof browserInfo === "string" ? browserInfo : `${browserInfo.name} ${browserInfo.version} (WebAssembly)`}</dd>
          <dt>Host</dt>
          <dd>{typeof health === "string" ? health : "ok"}</dd>
          <dt>Solver service</dt>
          <dd>
            {typeof health === "string"
              ? "–"
              : health.solver.reachable && health.solver.engine
                ? `${health.solver.engine.name} ${health.solver.engine.version} (native)`
                : "unreachable"}
          </dd>
          <dt>Optimal 3×3×3 tables</dt>
          <dd>{typeof health === "string" || !health.solver.reachable ? "–" : (health.solver.optimal ?? "–")}</dd>
          <dt>Database</dt>
          <dd>{typeof health === "string" ? "–" : health.database}</dd>
          <dt>Cross-origin isolated</dt>
          <dd>{globalThis.crossOriginIsolated ? "yes (threads possible)" : "no"}</dd>
        </dl>
      </section>

      <section className="card">
        <h2>Bridge check</h2>
        <p className="hint">
          The same request runs through both bridges: the WASM engine in a worker, and the browser → host → solver
          service. A symmetric group is enumerated breadth first, and both answers must agree down to how many elements
          lie at each depth. A cube's states are counted by Schreier–Sims on its compiled moves, and must match the
          published figure. A solve searches by a node budget rather than a clock, so both bridges must find the very
          same solution.
        </p>
        <label className="sample">
          Job{" "}
          <select value={sampleId} onChange={(e) => setSampleId(e.target.value)}>
            {SAMPLES.map((s) => (
              <option key={s.id} value={s.id}>
                {s.label}
              </option>
            ))}
          </select>
        </label>
        <div className="bridges">
          <Bridge title="In the browser" runner={runInBrowser} request={sample.request} view={browserJob} onView={setBrowserJob} />
          <Bridge title="On the server" runner={runOnServer} request={sample.request} view={serverJob} onView={setServerJob} />
        </div>
        {both && (
          <p className={sameResult(browserJob.result, serverJob.result) ? "verdict ok" : "verdict bad"}>
            {sameResult(browserJob.result, serverJob.result)
              ? "✓ Both bridges give the same answer."
              : "✗ The bridges disagree."}
          </p>
        )}
      </section>
    </main>
  );
}

/** One bridge of the check: its title, how it runs jobs, the job, and the state it shows. */
interface BridgeProps {
  title: string;
  runner: JobRunner;
  request: JobRequest;
  view: JobView;
  onView: (update: (view: JobView) => JobView) => void;
}

/**
 * Runs the sample job through one bridge and shows its progress and outcome. The view is held
 * by the page, so the two bridges' answers can be compared.
 */
function Bridge({ title, runner, request, view, onView }: BridgeProps) {
  const job = useRef<JobHandle | null>(null);

  // Starts the job; only a job that is still the current one is forgotten when it ends.
  const start = () => {
    onView(() => ({ status: "running" }));
    const handle = runner(request, (progress) => onView((v) => nextView(v, progress)));
    job.current = handle;
    void handle.done.then((event) => {
      onView((v) => nextView(v, event));
      if (job.current === handle) job.current = null;
    });
  };

  const progress = "progress" in view ? view.progress : undefined;
  return (
    <div className="bridge">
      <h3>{title}</h3>
      <div className="actions">
        {view.status === "running" ? (
          <button onClick={() => job.current?.cancel()}>Cancel</button>
        ) : (
          <button className="primary" onClick={start}>
            Run
          </button>
        )}
      </div>
      <p className="state">
        {view.status === "idle" && "Not run yet."}
        {view.status === "running" && (progress ? `depth ${progress.depth} · ${progress.nodes.toLocaleString()} states · ${progress.elapsedMs} ms` : "starting…")}
        {view.status === "done" && (
          <>
            <strong className="result" title={view.result.kind === "countStates" ? (view.result.distinct ?? view.result.order) : undefined}>
              {describeResult(view.result)}
            </strong>
            {progress && ` · ${progress.elapsedMs} ms`}
          </>
        )}
        {view.status === "failed" && <span className="error">{view.message}</span>}
        {view.status === "cancelled" && "Cancelled."}
      </p>
    </div>
  );
}
