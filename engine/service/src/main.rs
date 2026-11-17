//! Starts the solver service.
//!
//! Configuration is by environment, so the container needs no files:
//! `TWISTFORGE_SOLVER_ADDR` (default `0.0.0.0:8080`), `TWISTFORGE_TABLES` (the directory of the
//! optimal 3×3×3 tables, read at start or built there once; default `tables`),
//! `TWISTFORGE_OPTIMAL` (their strength: `strong`, 3.4 GB, the default, or `standard`, 180 MB) and
//! `RUST_LOG`
//! (default `info`). A local run may pass the address and the tables directory as arguments
//! instead: `twistforge-service 127.0.0.1:8091 target/tables`.

use tracing_subscriber::EnvFilter;
use twistforge_core::solve::optimal::Strength;
use twistforge_service::{AppState, ServiceConfig, router};

/// Starts logging (filtered by `RUST_LOG`, `info` by default) and serves the API on the address
/// from the first argument, `TWISTFORGE_SOLVER_ADDR`, or `0.0.0.0:8080`, until SIGTERM or Ctrl+C.
#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let address = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("TWISTFORGE_SOLVER_ADDR").ok())
        .unwrap_or_else(|| "0.0.0.0:8080".to_owned());
    let config = ServiceConfig::default();
    let tables = std::env::args()
        .nth(2)
        .or_else(|| std::env::var("TWISTFORGE_TABLES").ok())
        .unwrap_or_else(|| "tables".to_owned());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    tracing::info!(
        %address,
        max_running_jobs = config.max_running_jobs,
        version = env!("CARGO_PKG_VERSION"),
        "solver service listening"
    );

    let strength = std::env::var("TWISTFORGE_OPTIMAL").unwrap_or_else(|_| "strong".to_owned());
    let Some(strength) = Strength::named(&strength) else {
        return Err(std::io::Error::other(format!(
            "TWISTFORGE_OPTIMAL is `standard` or `strong`, not `{strength}`"
        )));
    };
    let state = AppState::new(config);
    state.load_tables(tables.into(), strength);
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            // Docker stops a container with SIGTERM; Ctrl+C covers a local run.
            let ctrl_c = tokio::signal::ctrl_c();
            #[cfg(unix)]
            {
                let mut term =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("SIGTERM handler");
                tokio::select! {
                    _ = ctrl_c => {},
                    _ = term.recv() => {},
                }
            }
            #[cfg(not(unix))]
            let _ = ctrl_c.await;
            tracing::info!("shutting down");
        })
        .await
}
