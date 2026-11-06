// The M0 page: proves that the engine answers through both bridges, and that the answers agree.

import { useEffect, useRef, useState } from "react";
import { nextView, sameResult, type EngineInfo, type JobHandle, type JobRunner, type JobView } from "@twistforge/engine";
import { browserEngineInfo, runInBrowser } from "./engine/browserRunner";
import { runOnServer } from "./engine/serverRunner";
import { SAMPLES, symmetricGroup } from "./samples";

interface Health {
  solver: { reachable: boolean; engine: EngineInfo | null };
  database: string;
}

export function App() {
  const [browserInfo, setBrowserInfo] = useState<EngineInfo | string>("loading…");
  const [health, setHealth] = useState<Health | string>("loading…");
  const [sample, setSample] = useState<number>(SAMPLES[1].n);
  const [browserJob, setBrowserJob] = useState<JobView>({ status: "idle" });
  const [serverJob, setServerJob] = useState<JobView>({ status: "idle" });

  useEffect(() => {
    browserEngineInfo().then(setBrowserInfo, (error: unknown) => setBrowserInfo(`failed: ${String(error)}`));
    fetch("/api/health")
      .then((r) => (r.ok ? (r.json() as Promise<Health>) : Promise.reject(new Error(`${r.status}`))))
      .then(setHealth, (error: unknown) => setHealth(`host unreachable (${String(error)})`));
  }, []);

  const both = browserJob.status === "done" && serverJob.status === "done";

  return (
    <main>
      <header>
        <img src="/icon.svg" alt="" width={40} height={40} />
        <div>
          <h1>Twistforge</h1>
          <p className="tagline">Forge any twisty puzzle, then scramble it, solve it, turn it.</p>
        </div>
      </header>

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
          service. It enumerates a symmetric group breadth first; both answers must agree, down to how many elements lie
          at each depth.
        </p>
        <label className="sample">
          Group{" "}
          <select value={sample} onChange={(e) => setSample(Number(e.target.value))}>
            {SAMPLES.map((s) => (
              <option key={s.n} value={s.n}>
                {s.label}
              </option>
            ))}
          </select>
        </label>
        <div className="bridges">
          <Bridge title="In the browser" runner={runInBrowser} sample={sample} view={browserJob} onView={setBrowserJob} />
          <Bridge title="On the server" runner={runOnServer} sample={sample} view={serverJob} onView={setServerJob} />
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

interface BridgeProps {
  title: string;
  runner: JobRunner;
  sample: number;
  view: JobView;
  onView: (update: (view: JobView) => JobView) => void;
}

function Bridge({ title, runner, sample, view, onView }: BridgeProps) {
  const job = useRef<JobHandle | null>(null);

  const start = () => {
    onView(() => ({ status: "running" }));
    const handle = runner(symmetricGroup(sample), (progress) => onView((v) => nextView(v, progress)));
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
            order <strong>{view.result.order.toLocaleString()}</strong>
            {view.result.complete ? "" : " (cut short)"} · {view.result.distances.length - 1} deep
            {progress && ` · ${progress.elapsedMs} ms`}
          </>
        )}
        {view.status === "failed" && <span className="error">{view.message}</span>}
        {view.status === "cancelled" && "Cancelled."}
      </p>
    </div>
  );
}
