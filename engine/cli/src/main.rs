//! The Twistforge command line.
//!
//! The third way the engine is built, after WASM and the service: natively, for work done once
//! on a developer machine. In M0 it only runs jobs, which makes it the quickest way to try a
//! request without a browser or a server. Pruning-table generation and benchmarks arrive with the
//! solvers that need them.
//!
//! ```text
//! twistforge info              print the engine's name and version as JSON
//! twistforge run <file | ->    run a job request (JSON) and print its final event
//! ```
//!
//! Progress goes to stderr, one event per line; the final event goes to stdout, so the output can
//! be piped.

use std::io::Read;
use std::ops::ControlFlow;
use std::process::ExitCode;
use std::time::Instant;

use twistforge_core::protocol::{JobEvent, JobProgress, run_job_json};

/// Dispatches on the command line (`info` or `run <file | ->`) and prints usage for anything
/// else (exit code 2), so a mistyped command fails with a hint instead of doing nothing.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["info"] => {
            println!(
                "{}",
                serde_json::to_string(&twistforge_core::engine_info()).expect("serialises")
            );
            ExitCode::SUCCESS
        }
        ["run", source] => run(source),
        _ => {
            eprintln!("usage: twistforge info | twistforge run <request.json | ->");
            ExitCode::from(2)
        }
    }
}

/// Runs the job request read from `source` (a path, or `-` for stdin), streaming progress to
/// stderr and printing the final event to stdout; the exit code says whether the job succeeded.
fn run(source: &str) -> ExitCode {
    let request = if source == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        std::fs::read_to_string(source)
    };
    let request = match request {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read {source}: {error}");
            return ExitCode::from(2);
        }
    };

    let started = Instant::now();
    let event = run_job_json(&request, |progress| {
        let event = JobEvent::Progress(JobProgress {
            depth: progress.depth,
            nodes: progress.nodes,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
        eprintln!("{}", serde_json::to_string(&event).expect("serialises"));
        ControlFlow::Continue(())
    });
    println!("{}", serde_json::to_string(&event).expect("serialises"));
    if matches!(event, JobEvent::Done { .. }) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
