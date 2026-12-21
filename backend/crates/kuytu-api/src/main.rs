//! Kuytu API — the axum entry point (ADR-060).
//!
//! Startup order matters: the configuration is validated first (a missing secret must stop the
//! process before it listens), then logging, then the two lazy clients. The MySQL pool is built
//! **lazily** so a slow database is reported by `/ready` instead of crash-looping the process —
//! exactly what the Python application did with SQLAlchemy's lazy engine.

use std::sync::Arc;

use anyhow::Context;
use kuytu_api::app;
use kuytu_core::AppState;
use kuytu_core::config::Config;
use kuytu_core::{db, logging, redis};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Config::from_env().map_err(|error| anyhow::anyhow!("{error}"))?;
    logging::init(&config);

    let address = format!("{}:{}", config.api_host, config.api_port);

    let pool = db::connect_lazy(&config).context("building the MySQL pool")?;

    // The schema comes before the socket: serving on a schema the binary does not know is worse
    // than a container that refuses to start (ADR-069).
    if config.run_migrations {
        kuytu_api::migrate::run_with_retry(&pool)
            .await
            .context("applying the schema migrations")?;
    }

    let redis_client = redis::connect(&config).await.with_context(|| {
        format!(
            "connecting to Redis at {}:{}",
            config.redis_host, config.redis_port
        )
    })?;

    let state = AppState {
        config: Arc::new(config),
        db: pool,
        redis: redis_client,
    };

    // A copy for the shutdown flush: the Python API flushed the buffered ad counters on the way
    // down so a restart never loses a paid impression (ADR-067 mirrors it in Rust). The worker
    // flushes on its own schedule too, but the API can restart between two ticks.
    let flush_pool = state.db.clone();
    let mut flush_redis = state.redis.clone();

    let application = app::build_app(state);
    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .with_context(|| format!("binding {address}"))?;

    tracing::info!(address = %address, "Kuytu API listening");
    let service = application.into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("serving HTTP")?;

    if let Err(error) = kuytu_api::service::ads::flush_counters(&flush_pool, &mut flush_redis).await
    {
        // A failing shutdown hook must not turn a clean stop into a crash loop.
        tracing::warn!(%error, "ad counter flush on shutdown failed");
    }
    Ok(())
}

/// Stop accepting connections on Ctrl-C or SIGTERM (the signal a container receives).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
