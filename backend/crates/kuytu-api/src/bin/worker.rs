//! Kuytu worker — the Rust replacement for `python -m app.workers` (wave W9).
//!
//! Usage:
//!
//! ```text
//! kuytu-worker                 # run the schedule until SIGTERM/Ctrl-C
//! kuytu-worker --once <job>    # run one job now and exit (cron/one-shot debugging)
//! kuytu-worker --list          # print the job names
//! ```
//!
//! A one-shot run is what an operator uses after an incident (`--once outbox_dispatch`), so it
//! exits non-zero when the job fails: a silent success would hide the failure. A run that cannot
//! take the job's lease — another worker is running the same job right now — prints
//! `{"skipped":"lease_held"}` and exits 0 (ADR-145).

use std::sync::Arc;

use anyhow::Context;
use kuytu_api::worker::{self, Job, WorkerContext};
use kuytu_core::config::Config;
use kuytu_core::{db, logging, redis};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--list") {
        for job in Job::ALL {
            println!("{}", job.as_str());
        }
        return Ok(());
    }

    // `--once <job>` (or the bare `once <job>`) runs a single job and exits.
    let once = match args.as_slice() {
        [] => None,
        [flag, name] if flag == "--once" || flag == "once" => Some(parse_job(name)?),
        _ => anyhow::bail!(
            "usage: kuytu-worker [--once <job> | --list]\njobs: {}",
            Job::ALL
                .iter()
                .map(|job| job.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };

    // `Config::from_env` already refuses a missing or malformed `SETTINGS_ENCRYPTION_KEY`, which is
    // the one startup gate the Python worker performed explicitly.
    let config = Config::from_env().map_err(|error| anyhow::anyhow!("{error}"))?;
    logging::init(&config);

    let pool = db::connect_lazy(&config).context("building the MySQL pool")?;
    worker::wait_for_database(&pool)
        .await
        .context("waiting for the database")?;
    let redis_client = redis::connect(&config).await.with_context(|| {
        format!(
            "connecting to Redis at {}:{}",
            config.redis_host, config.redis_port
        )
    })?;

    let context = WorkerContext {
        pool,
        config: Arc::new(config),
        redis: redis_client,
    };

    if let Some(job) = once {
        let summary = worker::run_job(&context, job)
            .await
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        println!("{summary}");
        return Ok(());
    }

    tracing::info!(
        jobs = Job::ALL.len(),
        "Kuytu worker started (outbox, ads, money, accounts)"
    );
    worker::schedule(context, shutdown_signal()).await;
    Ok(())
}

/// Parse a job name, listing the valid ones when it does not match.
fn parse_job(name: &str) -> anyhow::Result<Job> {
    Job::parse(name).ok_or_else(|| {
        anyhow::anyhow!(
            "unknown job `{name}`; valid jobs: {}",
            Job::ALL
                .iter()
                .map(|job| job.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// Stop scheduling on Ctrl-C or SIGTERM (the signal a container receives).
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
}
