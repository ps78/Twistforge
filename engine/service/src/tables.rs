//! The optimal 3×3×3 solver's tables: read from a file at start, or built and saved there once.
//!
//! Of the strength `TWISTFORGE_OPTIMAL` names ([`Strength`]): `strong` by default (1.7 GB, about a
//! minute to build on a desktop with every core), `standard` where memory is short (115 MB, a few
//! seconds). The service builds them in the background at start and every solve that asks for them
//! meanwhile answers "unavailable", as it would without them. The file is the one `twistforge
//! tables` writes, so a machine can be given tables built elsewhere. A file the engine refuses
//! (another format, a bad checksum) is built again and replaced. Files are streamed, never held
//! whole in memory beside the tables.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use twistforge_core::compile::compile;
use twistforge_core::cube::cube;
use twistforge_core::solve::optimal::{Optimal, Strength};
use twistforge_core::solve::{install_optimal, three_by_three_parts};

/// Where the optimal tables stand, as `GET /health` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TablesStatus {
    /// Being read or built.
    Loading,
    /// Installed: optimal 3×3×3 solves run.
    Ready,
    /// Neither read nor built, and why.
    Unavailable(String),
}

impl TablesStatus {
    /// The word `GET /health` shows.
    pub fn label(&self) -> String {
        match self {
            Self::Loading => "loading".into(),
            Self::Ready => "ready".into(),
            Self::Unavailable(why) => format!("unavailable: {why}"),
        }
    }
}

/// The tables' file of `strength` in `dir`.
pub fn path_in(dir: &Path, strength: Strength) -> PathBuf {
    dir.join(strength.file_name())
}

/// Reads the tables from `dir`, or builds them and writes them there, then installs them for every
/// solve in this process. Blocking: run it off the async runtime. `status` follows along.
pub fn load_or_build(dir: &Path, strength: Strength, status: &Mutex<TablesStatus>) {
    let outcome = load_or_build_inner(dir, strength);
    let mut s = status.lock().expect("tables status");
    *s = match outcome {
        Ok(tables) => {
            install_optimal(tables);
            TablesStatus::Ready
        }
        Err(why) => {
            tracing::warn!(%why, "optimal tables unavailable");
            TablesStatus::Unavailable(why)
        }
    };
}

/// [`load_or_build`] without the status: the tables, or why there are none.
fn load_or_build_inner(dir: &Path, strength: Strength) -> Result<Arc<Optimal>, String> {
    let p = compile(&cube(3).map_err(|e| e.to_string())?).map_err(|e| format!("{e:?}"))?;
    let parts = three_by_three_parts(&p).ok_or("the 3×3×3 has no corners and edges")?;
    let path = path_in(dir, strength);
    match std::fs::File::open(&path) {
        Ok(file) => {
            match Optimal::read_from(&p, parts, strength, &mut std::io::BufReader::new(file)) {
                Ok(tables) => {
                    tracing::info!(path = %path.display(), "optimal tables read");
                    return Ok(Arc::new(tables));
                }
                Err(why) => tracing::warn!(%why, path = %path.display(), "optimal tables refused"),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "optimal tables unreadable"),
    }
    tracing::info!(
        path = %path.display(),
        strength = strength.name(),
        "building the optimal tables"
    );
    let started = std::time::Instant::now();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let tables = Optimal::new(&p, parts, strength, threads, &mut |progress| {
        tracing::info!(
            depth = progress.depth,
            filled = progress.nodes,
            "optimal tables"
        );
        ControlFlow::Continue(())
    })?;
    tracing::info!(
        elapsed_ms = started.elapsed().as_millis() as u64,
        "optimal tables built"
    );
    // Written beside, then renamed: a reader never sees half a file.
    let written = std::fs::create_dir_all(dir).and_then(|()| {
        let partial = path.with_extension("partial");
        let mut out = std::io::BufWriter::new(std::fs::File::create(&partial)?);
        tables.write_to(&mut out)?;
        std::io::Write::flush(&mut out)?;
        drop(out);
        std::fs::rename(&partial, &path)
    });
    match written {
        Ok(()) => tracing::info!(path = %path.display(), "optimal tables saved"),
        // Not fatal: the tables are in memory; the next start builds them again.
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "optimal tables not saved"),
    }
    Ok(Arc::new(tables))
}
