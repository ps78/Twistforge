//! The solver service: the engine, native, behind a small job-shaped HTTP API.
//!
//! It runs in a container of its own, so heavy solves (gigabytes of tables, every core for a
//! minute) cannot starve the web host, and it can be restarted or moved on its own. **Only the
//! host may reach it**, over the internal Docker network: it has no published port and no auth,
//! and trusts its caller completely.
//!
//! The API, in the JSON of `twistforge_core::protocol`:
//!
//! - `GET /health`: liveness, the engine version, and whether the optimal 3×3×3 tables are loaded
//!   (`optimal`: `loading`, `ready`, or `unavailable: …`; [`tables`]);
//! - `POST /solve` with a `JobRequest`: starts a job, answers `202 {"jobId": ...}`;
//! - `GET /jobs/{id}/events`: server-sent events, `progress` any number of times, then one of
//!   `done`, `failed` or `cancelled`, after which the stream ends;
//! - `DELETE /jobs/{id}`: asks a running job to stop.
//!
//! A job that has finished keeps its final event for [`ServiceConfig::retention`], so a client
//! that connects late (or reconnects) still gets the answer.

use std::collections::HashMap;
use std::convert::Infallible;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Serialize;
use tokio::sync::{Semaphore, watch};
use tokio_stream::{Stream, StreamExt};
use twistforge_core::protocol::{self, EngineInfo, JobEvent, JobProgress, JobRequest};
use uuid::Uuid;

pub mod tables;

use tables::TablesStatus;

/// Tunables of a running service.
#[derive(Clone, Debug)]
pub struct ServiceConfig {
    /// How many jobs may run at once. Further jobs wait their turn. Defaults to the number of
    /// cores, since each job is CPU-bound.
    pub max_running_jobs: usize,
    /// How long a finished job's final event is kept for late readers.
    pub retention: Duration,
}

/// One running job per available core, and finished jobs kept for ten minutes so a client that
/// connects late still reads the result.
impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            max_running_jobs: std::thread::available_parallelism().map_or(1, |n| n.get()),
            retention: Duration::from_secs(10 * 60),
        }
    }
}

/// One job, as the HTTP handlers see it.
struct Job {
    /// Set by `DELETE`; read by the engine's progress callback.
    cancel: Arc<AtomicBool>,
    /// The latest event. Progress is coalesced, which is what a progress bar wants; the final
    /// event is never lost, because nothing is sent after it.
    events: watch::Receiver<JobEvent>,
}

/// What every handler shares: the configuration, the job table and the semaphore whose permits
/// are the running-job slots.
struct Shared {
    config: ServiceConfig,
    jobs: Mutex<HashMap<Uuid, Job>>,
    slots: Semaphore,
    /// Where the optimal 3×3×3 tables stand.
    tables: Arc<Mutex<TablesStatus>>,
}

/// The service's state: the job table and the limit on running jobs.
#[derive(Clone)]
pub struct AppState(Arc<Shared>);

impl AppState {
    /// A fresh state with no jobs.
    pub fn new(config: ServiceConfig) -> Self {
        let slots = Semaphore::new(config.max_running_jobs.max(1));
        Self(Arc::new(Shared {
            config,
            jobs: Mutex::new(HashMap::new()),
            slots,
            tables: Arc::new(Mutex::new(TablesStatus::Unavailable(
                "no tables directory configured".into(),
            ))),
        }))
    }

    /// Reads or builds the optimal 3×3×3 tables of `strength` in `dir` on a thread of their own, so the service
    /// answers at once; `GET /health` says when they are ready.
    pub fn load_tables(
        &self,
        dir: std::path::PathBuf,
        strength: twistforge_core::solve::optimal::Strength,
    ) {
        *self.0.tables.lock().expect("tables status") = TablesStatus::Loading;
        let status = self.0.tables.clone();
        std::thread::spawn(move || tables::load_or_build(&dir, strength, &status));
    }
}

/// Builds the service's routes over `state`.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/solve", post(solve))
        .route("/jobs/{id}/events", get(events))
        .route("/jobs/{id}", delete(cancel))
        .with_state(state)
}

/// The body of `GET /health`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    status: &'static str,
    engine: EngineInfo,
    /// The optimal 3×3×3 tables: `loading`, `ready`, or `unavailable: …`.
    optimal: String,
}

/// `GET /health`: answers that the service is up, which engine it runs and where the optimal
/// tables stand, so the host can show it on its status page.
async fn health(State(state): State<AppState>) -> Json<Health> {
    Json(Health {
        status: "ok",
        engine: twistforge_core::engine_info(),
        optimal: state.0.tables.lock().expect("tables status").label(),
    })
}

/// The body of a `202` from `POST /solve`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Started {
    job_id: Uuid,
}

/// `POST /solve`: registers the job, answers `202` with its id at once, and runs it in the
/// background once a slot is free. The final event stays readable for the configured retention,
/// then the job is forgotten.
async fn solve(State(state): State<AppState>, Json(request): Json<JobRequest>) -> Response {
    let id = Uuid::new_v4();
    let cancel = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = watch::channel(JobEvent::Progress(JobProgress {
        depth: 0,
        nodes: 0,
        elapsed_ms: 0,
    }));
    state.0.jobs.lock().expect("job table").insert(
        id,
        Job {
            cancel: cancel.clone(),
            events: receiver,
        },
    );

    let shared = state.0.clone();
    tokio::spawn(async move {
        // Wait for a free slot, unless the job is cancelled while it waits.
        let permit = shared
            .slots
            .acquire()
            .await
            .expect("semaphore never closes");
        let started = Instant::now();
        let progress_sender = sender.clone();
        let flag = cancel.clone();
        let event = if cancel.load(Ordering::Relaxed) {
            JobEvent::Cancelled
        } else {
            run_blocking(request, started, progress_sender, flag).await
        };
        drop(permit);
        tracing::info!(
            %id,
            outcome = event.name(),
            elapsed_ms = started.elapsed().as_millis() as u64,
            "job finished"
        );
        sender.send_replace(event);

        tokio::time::sleep(shared.config.retention).await;
        shared.jobs.lock().expect("job table").remove(&id);
    });

    (StatusCode::ACCEPTED, Json(Started { job_id: id })).into_response()
}

/// Runs a job on the blocking pool, publishing its progress, and returns its final event.
async fn run_blocking(
    request: JobRequest,
    started: Instant,
    progress_sender: watch::Sender<JobEvent>,
    flag: Arc<AtomicBool>,
) -> JobEvent {
    tokio::task::spawn_blocking(move || {
        match protocol::run_job(&request, |progress| {
            // `send_replace` never fails, even with no reader connected yet.
            progress_sender.send_replace(JobEvent::Progress(JobProgress {
                depth: progress.depth,
                nodes: progress.nodes,
                elapsed_ms: started.elapsed().as_millis() as u64,
            }));
            if flag.load(Ordering::Relaxed) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        }) {
            Ok(result) => JobEvent::Done { result },
            Err(error) => error.into_event(),
        }
    })
    .await
    .unwrap_or_else(|panic| JobEvent::Failed {
        message: format!("the engine panicked: {panic}"),
    })
}

/// `GET /jobs/{id}/events`: the job's events as Server-Sent Events, from the current one to the
/// final one; `404` for a job that is unknown or already forgotten.
async fn events(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    let receiver = state
        .0
        .jobs
        .lock()
        .expect("job table")
        .get(&id)
        .map(|job| job.events.clone())
        .ok_or(StatusCode::NOT_FOUND)?;

    let stream = job_events(receiver).map(|event| {
        Ok(Event::default()
            .event(event.name())
            .data(serde_json::to_string(&event).expect("events serialise")))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// The current event, then every change, ending *right after* the first final event.
///
/// Ending on the final event itself matters: a combinator like `take_while` only stops when the
/// item after it arrives, and after a final event nothing ever does, so the response would hang.
fn job_events(receiver: watch::Receiver<JobEvent>) -> impl Stream<Item = JobEvent> {
    futures_util::stream::unfold(
        (receiver, true, false),
        |(mut receiver, first, finished)| async move {
            if finished {
                return None;
            }
            if !first && receiver.changed().await.is_err() {
                return None;
            }
            let event = receiver.borrow_and_update().clone();
            let finished = event.is_final();
            Some((event, (receiver, false, finished)))
        },
    )
}

/// `DELETE /jobs/{id}`: asks the job to stop. The engine sees the flag at its next progress
/// report and the stream ends with `cancelled`; `404` for an unknown job.
async fn cancel(State(state): State<AppState>, Path(id): Path<Uuid>) -> StatusCode {
    match state.0.jobs.lock().expect("job table").get(&id) {
        Some(job) => {
            job.cancel.store(true, Ordering::Relaxed);
            StatusCode::NO_CONTENT
        }
        None => StatusCode::NOT_FOUND,
    }
}
