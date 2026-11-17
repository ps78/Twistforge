//! The Twistforge command line.
//!
//! The third way the engine is built, after WASM and the service: natively, for work done once
//! on a developer machine. It runs jobs, which makes it the quickest way to try a request without
//! a browser or a server, and builds the optimal 3×3×3 solver's tables (M5).
//!
//! ```text
//! twistforge info              print the engine's name and version as JSON
//! twistforge run <file | ->    run a job request (JSON) and print its final event
//! twistforge tables <dir> [standard | strong]
//!                              build the optimal 3×3×3 tables (strong by default) into <dir>
//! ```
//!
//! `run` uses the optimal tables where `TWISTFORGE_TABLES` names a directory that holds them, of
//! the strength `TWISTFORGE_OPTIMAL` names (`strong` by default), as the service does.
//!
//! Progress goes to stderr, one event per line; the final event goes to stdout, so the output can
//! be piped.

use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cube::cube;
use twistforge_core::solve::optimal::{Optimal, Strength};
use twistforge_core::solve::twophase::CubeParts;
use twistforge_core::solve::{install_optimal, three_by_three_parts};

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
        ["tables", dir] => tables(dir, "strong"),
        ["tables", dir, strength] => tables(dir, strength),
        _ => {
            eprintln!(
                "usage: twistforge info | twistforge run <request.json | -> | twistforge tables <dir> [standard | strong]"
            );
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

    if let Ok(dir) = std::env::var("TWISTFORGE_TABLES") {
        if let Err(why) = install_tables(std::path::Path::new(&dir)) {
            eprintln!("optimal tables not loaded: {why}");
        }
    }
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

/// The 3×3×3, compiled, and the parts the optimal solver takes.
fn three_by_three() -> Result<(CompiledPuzzle, CubeParts), String> {
    let p = compile(&cube(3)?).map_err(|e| format!("{e:?}"))?;
    let parts = three_by_three_parts(&p).ok_or("the 3×3×3 has no corners and edges")?;
    Ok((p, parts))
}

/// The tables' file of `strength` in `dir`: the name the service reads.
fn tables_file(dir: &Path, strength: Strength) -> PathBuf {
    dir.join(strength.file_name())
}

/// The strength `TWISTFORGE_OPTIMAL` names, `strong` by default.
fn strength_from_env() -> Result<Strength, String> {
    let name = std::env::var("TWISTFORGE_OPTIMAL").unwrap_or_else(|_| "strong".into());
    Strength::named(&name)
        .ok_or_else(|| format!("TWISTFORGE_OPTIMAL is `standard` or `strong`, not `{name}`"))
}

/// Builds the optimal 3×3×3 tables of the strength named, on every core, reporting each depth
/// filled, and writes them into `dir` under the name the service reads, so they can be copied to a
/// machine that should not build them.
fn tables(dir: &str, strength: &str) -> ExitCode {
    let Some(strength) = Strength::named(strength) else {
        eprintln!("the strength is `standard` or `strong`, not `{strength}`");
        return ExitCode::from(2);
    };
    let started = Instant::now();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let built = three_by_three().and_then(|(p, parts)| {
        Optimal::new(&p, parts, strength, threads, &mut |progress| {
            eprintln!(
                "depth {}: {} entries filled, {:.1?}",
                progress.depth,
                progress.nodes,
                started.elapsed()
            );
            ControlFlow::Continue(())
        })
    });
    let tables = match built {
        Ok(t) => t,
        Err(why) => {
            eprintln!("cannot build the tables: {why}");
            return ExitCode::FAILURE;
        }
    };
    let dir = Path::new(dir);
    let path = tables_file(dir, strength);
    let written = std::fs::create_dir_all(dir).and_then(|()| {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&path)?);
        tables.write_to(&mut out)?;
        std::io::Write::flush(&mut out)
    });
    match written {
        Ok(()) => {
            eprintln!(
                "{} classes; written to {} in {:.1?}",
                tables.classes(),
                path.display(),
                started.elapsed()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("cannot write {}: {e}", path.display());
            ExitCode::FAILURE
        }
    }
}

/// Reads the optimal tables from `dir` and installs them for this process's solves.
fn install_tables(dir: &Path) -> Result<(), String> {
    let (p, parts) = three_by_three()?;
    let strength = strength_from_env()?;
    let path = tables_file(dir, strength);
    let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let tables = Optimal::read_from(&p, parts, strength, &mut std::io::BufReader::new(file))?;
    install_optimal(Arc::new(tables));
    Ok(())
}
