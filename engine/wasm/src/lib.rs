//! The engine as WebAssembly, for the browser's engine worker.
//!
//! The surface is deliberately two functions that take and return JSON strings in the format of
//! `twistforge_core::protocol`, the same format the solver service speaks. No Rust type crosses
//! this boundary, so the TypeScript side depends on the documented JSON alone.
//!
//! A job runs synchronously and blocks the worker it runs in. That is why it belongs in a worker:
//! the page stays responsive, and the page cancels by terminating the worker (or, later, through a
//! shared flag the progress callback reads when the page is cross-origin isolated).

use std::ops::ControlFlow;

use twistforge_core::protocol::{JobEvent, JobProgress};
use wasm_bindgen::prelude::*;

/// The engine's name and version as JSON: `{"name": ..., "version": ...}`.
#[wasm_bindgen(js_name = engineInfo)]
pub fn engine_info() -> String {
    serde_json::to_string(&twistforge_core::engine_info()).expect("engine info serialises")
}

/// Runs one job and returns its final event as JSON (`done`, `failed` or `cancelled`).
///
/// `on_progress` is called with each `progress` event as a JSON string. If it returns `false`
/// the job is cancelled; any other return value, `undefined` included, lets it continue. If it
/// throws, the job is cancelled as well, since a page that cannot take progress cannot use the
/// result either.
#[wasm_bindgen(js_name = runJob)]
pub fn run_job(request_json: &str, on_progress: &js_sys::Function) -> String {
    let started = js_sys::Date::now();
    let event = twistforge_core::protocol::run_job_json(request_json, |progress| {
        let event = JobEvent::Progress(JobProgress {
            depth: progress.depth,
            nodes: progress.nodes,
            elapsed_ms: (js_sys::Date::now() - started).max(0.0) as u64,
        });
        let json = serde_json::to_string(&event).expect("events serialise");
        match on_progress.call1(&JsValue::NULL, &JsValue::from_str(&json)) {
            Ok(answer) if answer == JsValue::FALSE => ControlFlow::Break(()),
            Ok(_) => ControlFlow::Continue(()),
            Err(_) => ControlFlow::Break(()),
        }
    });
    serde_json::to_string(&event).expect("events serialise")
}
