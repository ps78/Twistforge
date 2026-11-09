//! Starts the solver service.
//!
//! Configuration is by environment, so the container needs no files:
//! `TWISTFORGE_SOLVER_ADDR` (default `0.0.0.0:8080`) and `RUST_LOG` (default `info`). A local run
//! may pass the address as the only argument instead: `twistforge-service 127.0.0.1:8091`.

use tracing_subscriber::EnvFilter;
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
    let listener = tokio::net::TcpListener::bind(&address).await?;
    tracing::info!(
        %address,
        max_running_jobs = config.max_running_jobs,
        version = env!("CARGO_PKG_VERSION"),
        "solver service listening"
    );

    axum::serve(listener, router(AppState::new(config)))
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
