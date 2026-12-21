//! Background work — the Rust replacement for the arq worker (wave W9).
//!
//! The Python worker ran nine arq cron jobs. This module owns the same nine, with the same
//! cadence, so the cutover only has to swap the process:
//!
//! | job | cadence | what it does |
//! | --- | --- | --- |
//! | outbox dispatch | every 15 s | sign and POST due `outbound_events` to n8n |
//! | ad flush | `AD_BUFFER_FLUSH_INTERVAL_SECONDS` (min 15) | Redis counters → `ad_campaigns` |
//! | earnings release | hourly at :05 | mature `author_earnings` → `available` |
//! | subscription expiry | hourly at :10 | overdue periods → `expired`/`cancelled` |
//! | subscription reminders | daily 09:00 | warn owners of lapsed-soon subscriptions |
//! | suspension sweep | every 10 min at :30 | clear `suspended_until` that passed |
//! | AI job timeout | every 5 min at :45 | refund and close stuck generation jobs |
//! | account finalisation | daily 04:45 | anonymise / purge accounts past the grace window |
//! | outbox prune | daily 04:15 | drop delivered events older than 30 days |
//!
//! Nothing here is reachable over HTTP. Each job owns its own transaction because it runs outside
//! the request lifecycle: the API's `get_db` commit does not exist for the worker.
//!
//! **One job runs in one process at a time (ADR-145).** [`run_job`] takes a MySQL named lock
//! (`kuytu_worker_<job>`) on a dedicated connection before it runs the job and releases it
//! afterwards, so two worker processes — or the scheduler and an operator's `--once` run — cannot
//! execute the same job twice. A run that cannot get the lease within [`LEASE_WAIT_SECONDS`]
//! answers `{"skipped": "lease_held"}` instead of doing the work.
//!
//! **Every job has a wall-clock budget (ADR-145).** [`job_timeout`] is enforced with
//! `tokio::time::timeout`; a job that exceeds it is cancelled and reported as an error, so one
//! stuck job cannot stall the serial scheduler for the rest of the day.

use std::time::Duration as StdDuration;

use chrono::{DateTime, Timelike, Utc};
use kuytu_core::config::Config;
use kuytu_core::error::ApiError;
use serde_json::{Value, json};
use sqlx::MySql;
use sqlx::MySqlPool;
use sqlx::pool::PoolConnection;

use crate::repo::{monetization as monetization_repo, outbox as outbox_repo, user as user_repo};
use crate::service;

/// One scheduled job. `as_str` is the CLI name (`kuytu-worker once <job>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    OutboxDispatch,
    AdFlush,
    EarningsRelease,
    SubscriptionExpire,
    SubscriptionReminders,
    SuspensionSweep,
    AiJobTimeout,
    AccountFinalise,
    OutboxPrune,
}

impl Job {
    /// Every job, in schedule order.
    pub const ALL: [Job; 9] = [
        Job::OutboxDispatch,
        Job::AdFlush,
        Job::EarningsRelease,
        Job::SubscriptionExpire,
        Job::SubscriptionReminders,
        Job::SuspensionSweep,
        Job::AiJobTimeout,
        Job::AccountFinalise,
        Job::OutboxPrune,
    ];

    /// The stable name used by the CLI and by the log lines.
    pub fn as_str(self) -> &'static str {
        match self {
            Job::OutboxDispatch => "outbox_dispatch",
            Job::AdFlush => "ad_flush",
            Job::EarningsRelease => "earnings_release",
            Job::SubscriptionExpire => "subscription_expire",
            Job::SubscriptionReminders => "subscription_reminders",
            Job::SuspensionSweep => "suspension_sweep",
            Job::AiJobTimeout => "ai_job_timeout",
            Job::AccountFinalise => "account_finalise",
            Job::OutboxPrune => "outbox_prune",
        }
    }

    /// Parse the CLI name; an unknown name is an error rather than a silent no-op.
    pub fn parse(name: &str) -> Option<Job> {
        Job::ALL.into_iter().find(|job| job.as_str() == name)
    }

    /// When this job should run after `now`.
    ///
    /// Fixed-clock jobs (`:05`, `09:00`, …) are the Python cron entries; the two interval jobs stay
    /// interval-based so the ad buffer flush keeps honouring `AD_BUFFER_FLUSH_INTERVAL_SECONDS`.
    pub fn next_after(self, now: DateTime<Utc>, ad_flush_interval_seconds: u32) -> DateTime<Utc> {
        match self {
            Job::OutboxDispatch => now + chrono::Duration::seconds(15),
            Job::AdFlush => {
                let seconds = ad_flush_interval_seconds.max(15);
                now + chrono::Duration::seconds(seconds as i64)
            }
            Job::EarningsRelease => {
                next_aligned(now, |time| time.minute() == 5 && time.second() == 0)
            }
            Job::SubscriptionExpire => {
                next_aligned(now, |time| time.minute() == 10 && time.second() == 0)
            }
            Job::SubscriptionReminders => next_aligned(now, |time| {
                time.hour() == 9 && time.minute() == 0 && time.second() == 0
            }),
            Job::SuspensionSweep => {
                next_aligned(now, |time| time.minute() % 10 == 0 && time.second() == 30)
            }
            Job::AiJobTimeout => {
                next_aligned(now, |time| time.minute() % 5 == 0 && time.second() == 45)
            }
            Job::AccountFinalise => next_aligned(now, |time| {
                time.hour() == 4 && time.minute() == 45 && time.second() == 0
            }),
            Job::OutboxPrune => next_aligned(now, |time| {
                time.hour() == 4 && time.minute() == 15 && time.second() == 0
            }),
        }
    }
}

/// The next instant strictly after `from` that satisfies `predicate`, scanned second by second.
///
/// A day of seconds is the worst case (86 400 iterations of a cheap closure), which is far below a
/// millisecond — and it is exact for the whole-minute, whole-second cron patterns above without a
/// cron-parser dependency.
fn next_aligned(from: DateTime<Utc>, predicate: impl Fn(&DateTime<Utc>) -> bool) -> DateTime<Utc> {
    let mut candidate = from + chrono::Duration::seconds(1);
    for _ in 0..(86_400 * 2) {
        if predicate(&candidate) {
            return candidate;
        }
        candidate += chrono::Duration::seconds(1);
    }
    // Unreachable for the patterns above — each one fires at least once a day — but a bounded loop
    // must still return something, so fall back to a minute out rather than hanging the scheduler.
    from + chrono::Duration::seconds(60)
}

/// Everything a job needs: the pool, the config and the Redis client (ad counters only).
#[derive(Clone)]
pub struct WorkerContext {
    pub pool: MySqlPool,
    pub config: std::sync::Arc<Config>,
    pub redis: redis::aio::ConnectionManager,
}

/// How long a run waits for another worker's lease before it gives up (ADR-145).
///
/// Short on purpose: a scheduled tick that cannot get the lease is being done by somebody else
/// right now and will run again at its next slot, while `--once` gets a few seconds to outlive a
/// scheduler tick that happens to be finishing a no-op dispatch.
pub const LEASE_WAIT_SECONDS: i64 = 5;

/// The MySQL named lock that makes one job run in one process at a time.
pub fn lock_name(job: Job) -> String {
    format!("kuytu_worker_{}", job.as_str())
}

/// The wall-clock budget for one run of each job (ADR-145).
///
/// `outbox_dispatch` is the widest: a batch is `delivery_batch_size` (default 50) events with a
/// per-request timeout of up to 120 s, so the cap leaves room for the normal 10 s budget over a
/// full batch. A job that is cancelled by its budget keeps whatever it had committed; for the
/// outbox that is a claimed row whose lease `reclaim_expired` returns to the queue (ADR-121).
pub fn job_timeout(job: Job) -> StdDuration {
    match job {
        Job::OutboxDispatch => StdDuration::from_secs(600),
        Job::AdFlush => StdDuration::from_secs(60),
        Job::EarningsRelease => StdDuration::from_secs(120),
        Job::SubscriptionExpire => StdDuration::from_secs(120),
        Job::SubscriptionReminders => StdDuration::from_secs(300),
        Job::SuspensionSweep => StdDuration::from_secs(60),
        Job::AiJobTimeout => StdDuration::from_secs(300),
        Job::AccountFinalise => StdDuration::from_secs(300),
        Job::OutboxPrune => StdDuration::from_secs(300),
    }
}

/// The per-job lease: a MySQL named lock held on one dedicated connection (ADR-145).
///
/// The lock is session-scoped in MySQL, so it lives on the connection that took it and is freed by
/// `RELEASE_LOCK` or by the session ending. `close_on_drop` is set before the lock is taken: a
/// connection dropped without a clean release (a cancelled future, a failed release) is closed
/// instead of returned to the pool, so a locked session can never become an idle pool member that
/// holds a lock nobody can explain.
struct JobLease {
    conn: PoolConnection<MySql>,
    name: String,
}

impl JobLease {
    /// Take the job's lock, waiting at most [`LEASE_WAIT_SECONDS`]. `None` means another session
    /// still holds it.
    async fn try_acquire(pool: &MySqlPool, job: Job) -> sqlx::Result<Option<Self>> {
        let name = lock_name(job);
        let mut conn = pool.acquire().await?;
        conn.close_on_drop();
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, ?)")
            .bind(&name)
            .bind(LEASE_WAIT_SECONDS)
            .fetch_one(&mut *conn)
            .await?;
        if acquired == Some(1) {
            Ok(Some(Self { conn, name }))
        } else {
            Ok(None)
        }
    }

    /// Free the lock. The connection is closed on drop either way (`close_on_drop`), which is the
    /// backstop when `RELEASE_LOCK` itself cannot run.
    async fn release(self) {
        let Self { mut conn, name } = self;
        match sqlx::query_scalar::<_, Option<i64>>("SELECT RELEASE_LOCK(?)")
            .bind(&name)
            .fetch_one(&mut *conn)
            .await
        {
            Ok(Some(1)) => {}
            Ok(other) => tracing::warn!(
                lock = %name,
                result = ?other,
                "RELEASE_LOCK did not free the job lease; the session is closed on drop"
            ),
            Err(error) => tracing::warn!(
                lock = %name,
                %error,
                "releasing the job lease failed; the session is closed on drop"
            ),
        }
    }
}

/// Run one job: take the job lease, run it under its time budget, release the lease.
///
/// A job never panics: every failure is an [`ApiError`], so the scheduler can log it and move on to
/// the next tick instead of losing the process. `{"skipped": "lease_held"}` means another worker
/// held the lease for longer than [`LEASE_WAIT_SECONDS`] and the job was deliberately not run.
pub async fn run_job(context: &WorkerContext, job: Job) -> Result<Value, ApiError> {
    let Some(lease) = JobLease::try_acquire(&context.pool, job)
        .await
        .map_err(ApiError::internal)?
    else {
        tracing::info!(
            job = job.as_str(),
            "worker job skipped: lease held by another worker"
        );
        return Ok(json!({ "skipped": "lease_held" }));
    };

    let budget = job_timeout(job);
    let outcome = tokio::time::timeout(budget, run_job_once(context, job)).await;
    lease.release().await;

    match outcome {
        Ok(result) => result,
        Err(_) => Err(ApiError::internal(anyhow::anyhow!(
            "job {} exceeded its {}-second budget",
            job.as_str(),
            budget.as_secs()
        ))),
    }
}

/// The body of one job, without the lease or the budget that [`run_job`] wraps around it.
async fn run_job_once(context: &WorkerContext, job: Job) -> Result<Value, ApiError> {
    let pool = &context.pool;
    match job {
        Job::OutboxDispatch => {
            let summary = service::outbox::dispatch_due(pool, &context.config, None).await?;
            Ok(json!({
                "claimed": summary.claimed,
                "delivered": summary.delivered,
                "failed": summary.failed,
                // Non-zero means a previous dispatcher died mid-delivery (ADR-121).
                "reclaimed": summary.reclaimed,
            }))
        }
        Job::AdFlush => {
            let mut redis = context.redis.clone();
            let flushed = service::ads::flush_counters(pool, &mut redis).await?;
            Ok(json!({
                "campaigns_updated": flushed.campaigns_updated,
                "impressions_flushed": flushed.impressions_flushed,
                "clicks_flushed": flushed.clicks_flushed,
            }))
        }
        Job::EarningsRelease => {
            let released = service::wallet::release_earnings(pool, 0).await?;
            Ok(json!({
                "released": released.released,
                "credited_coins": released.credited_coins,
            }))
        }
        Job::SubscriptionExpire => {
            let (cancelled, expired) = monetization_repo::expire_lapsed_subscriptions(
                pool,
                chrono::Utc::now().naive_utc(),
            )
            .await
            .map_err(ApiError::internal)?;
            Ok(json!({ "cancelled": cancelled, "expired": expired }))
        }
        Job::SubscriptionReminders => {
            let (notified, checked) = service::subscription::send_reminders(pool, None).await?;
            Ok(json!({ "notified": notified, "checked": checked }))
        }
        Job::SuspensionSweep => {
            let cleared =
                user_repo::clear_expired_suspensions(pool, chrono::Utc::now().naive_utc())
                    .await
                    .map_err(ApiError::internal)?;
            Ok(json!({ "cleared": cleared }))
        }
        Job::AiJobTimeout => {
            let expired = service::ai_generation::expire_stale_jobs(pool, 50).await?;
            Ok(json!({ "expired": expired }))
        }
        Job::AccountFinalise => {
            let outcome = service::account::finalize_due_accounts(pool, 50).await?;
            Ok(json!({
                "checked": outcome.checked,
                "anonymised": outcome.anonymised,
                "purged": outcome.purged,
                "skipped": outcome.skipped,
            }))
        }
        Job::OutboxPrune => {
            let removed = service::outbox::prune(pool, service::outbox::PRUNE_AFTER_DAYS).await?;
            Ok(json!({ "removed": removed }))
        }
    }
}

/// The next run instant after a job that was due at `due_at` and finished at `now`.
///
/// Anchored on the scheduled slot rather than on the finish time, so a fast job keeps its cadence
/// instead of drifting by its own duration every tick. A job that overran its slot — the anchored
/// instant is already past — restarts from `now`, which rules out a catch-up burst (ADR-145).
pub fn next_slot(
    job: Job,
    due_at: DateTime<Utc>,
    now: DateTime<Utc>,
    ad_flush_interval_seconds: u32,
) -> DateTime<Utc> {
    let anchored = job.next_after(due_at, ad_flush_interval_seconds);
    if anchored >= now {
        anchored
    } else {
        job.next_after(now, ad_flush_interval_seconds)
    }
}

/// Run a job on a fixed clock until the process receives a shutdown signal.
///
/// Each job keeps its own next-run instant: a job that takes longer than its interval simply starts
/// late instead of piling up runs, which is the behaviour arq had. The next instant is computed by
/// [`next_slot`], and each job runs under the lease and budget [`run_job`] enforces (ADR-145).
pub async fn schedule(
    context: WorkerContext,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let now = Utc::now();
    let mut next: Vec<(Job, DateTime<Utc>)> = Job::ALL
        .into_iter()
        .map(|job| {
            (
                job,
                job.next_after(now, context.config.ad_flush_interval_seconds),
            )
        })
        .collect();

    tokio::pin!(shutdown);
    loop {
        let (job, due_at) = next
            .iter()
            .min_by_key(|(_, due_at)| *due_at)
            .copied()
            .expect("the schedule is never empty");
        let wait = (due_at - Utc::now()).to_std().unwrap_or(StdDuration::ZERO);

        tokio::select! {
            () = &mut shutdown => {
                tracing::info!("worker shutdown signal received");
                return;
            }
            () = tokio::time::sleep(wait) => {}
        }

        let started = std::time::Instant::now();
        match run_job(&context, job).await {
            Ok(summary) => tracing::info!(
                job = job.as_str(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                summary = %summary,
                "worker job finished"
            ),
            Err(error) => tracing::error!(
                job = job.as_str(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                %error,
                "worker job failed"
            ),
        }

        if let Some(entry) = next.iter_mut().find(|(name, _)| *name == job) {
            entry.1 = next_slot(
                job,
                due_at,
                Utc::now(),
                context.config.ad_flush_interval_seconds,
            );
        }
    }
}

/// The pool must be reachable before the worker starts: a worker that silently drops every job is
/// worse than one that refuses to boot.
pub async fn wait_for_database(pool: &MySqlPool) -> Result<(), ApiError> {
    for attempt in 1..=30 {
        match sqlx::query_scalar::<_, i64>("SELECT 1")
            .fetch_one(pool)
            .await
        {
            Ok(_) => return Ok(()),
            Err(error) if attempt == 30 => {
                return Err(ApiError::internal(anyhow::anyhow!(
                    "database unreachable after 30 attempts: {error}"
                )));
            }
            Err(_) => tokio::time::sleep(StdDuration::from_secs(2)).await,
        }
    }
    Ok(())
}

/// How many events are queued right now (the readiness report uses it).
pub async fn queued_events(pool: &MySqlPool) -> sqlx::Result<i64> {
    outbox_repo::pending_count(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 14, hour, minute, second)
            .unwrap()
    }

    #[test]
    fn every_job_name_round_trips() {
        for job in Job::ALL {
            assert_eq!(Job::parse(job.as_str()), Some(job));
        }
        assert_eq!(Job::parse("nope"), None);
    }

    #[test]
    fn outbox_dispatch_runs_every_fifteen_seconds() {
        let next = Job::OutboxDispatch.next_after(at(12, 0, 0), 300);
        assert_eq!(next, at(12, 0, 15));
    }

    #[test]
    fn the_ad_flush_honours_the_configured_interval_with_a_floor() {
        assert_eq!(Job::AdFlush.next_after(at(12, 0, 0), 300), at(12, 5, 0));
        // A sub-15 s value is clamped, so a typo cannot hammer MySQL.
        assert_eq!(Job::AdFlush.next_after(at(12, 0, 0), 1), at(12, 0, 15));
    }

    #[test]
    fn hourly_jobs_land_on_their_cron_minute() {
        // :05 for earnings, :10 for subscription expiry — the arq schedule, unchanged.
        assert_eq!(
            Job::EarningsRelease.next_after(at(12, 0, 0), 300),
            at(12, 5, 0)
        );
        assert_eq!(
            Job::EarningsRelease.next_after(at(12, 7, 0), 300),
            at(13, 5, 0)
        );
        assert_eq!(
            Job::SubscriptionExpire.next_after(at(12, 0, 59), 300),
            at(12, 10, 0)
        );
    }

    #[test]
    fn daily_jobs_run_once_a_day() {
        assert_eq!(
            Job::SubscriptionReminders.next_after(at(12, 0, 0), 300),
            Utc.with_ymd_and_hms(2026, 11, 15, 9, 0, 0).unwrap()
        );
        assert_eq!(
            Job::AccountFinalise.next_after(at(3, 0, 0), 300),
            at(4, 45, 0)
        );
        assert_eq!(
            Job::OutboxPrune.next_after(at(5, 0, 0), 300),
            at(4, 15, 0) + chrono::Duration::days(1)
        );
    }

    #[test]
    fn sweeps_run_on_their_offset() {
        // Every ten minutes at :30 — 12:00:30 is the first slot after 12:00:00, not 12:10:30.
        assert_eq!(
            Job::SuspensionSweep.next_after(at(12, 0, 0), 300),
            at(12, 0, 30)
        );
        assert_eq!(
            Job::SuspensionSweep.next_after(at(12, 0, 31), 300),
            at(12, 10, 30)
        );
        assert_eq!(
            Job::AiJobTimeout.next_after(at(12, 3, 0), 300),
            at(12, 5, 45)
        );
    }

    #[test]
    fn every_next_run_is_in_the_future_and_within_a_day() {
        let now = at(12, 0, 0);
        for job in Job::ALL {
            let next = job.next_after(now, 300);
            assert!(next > now, "{} scheduled in the past", job.as_str());
            assert!(
                next - now <= chrono::Duration::days(1),
                "{} scheduled more than a day out",
                job.as_str()
            );
        }
    }

    #[test]
    fn every_job_has_a_distinct_lock_name_within_mysqls_limit() {
        let mut names: Vec<String> = Job::ALL.iter().map(|job| lock_name(*job)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Job::ALL.len(), "two jobs share a lock name");
        for name in &names {
            assert!(
                name.len() <= 64,
                "{name} is longer than MySQL's 64-character lock name"
            );
            assert!(
                name.starts_with("kuytu_worker_"),
                "{name} lacks the worker prefix"
            );
        }
    }

    #[test]
    fn every_job_has_a_real_budget_and_the_outbox_batch_is_the_widest() {
        for job in Job::ALL {
            assert!(
                job_timeout(job) >= StdDuration::from_secs(30),
                "{} has no real budget",
                job.as_str()
            );
        }
        let widest = Job::ALL
            .into_iter()
            .max_by_key(|job| job_timeout(*job))
            .expect("the job list is never empty");
        assert_eq!(widest, Job::OutboxDispatch);
    }

    #[test]
    fn a_fast_job_keeps_its_cadence() {
        // Outbox is due at 12:00:00 and finishes at 12:00:04: the next slot is still 12:00:15,
        // not 12:00:19 — the tick does not drift by its own duration.
        assert_eq!(
            next_slot(Job::OutboxDispatch, at(12, 0, 0), at(12, 0, 4), 300),
            at(12, 0, 15)
        );
    }

    #[test]
    fn a_job_that_overran_its_slot_restarts_from_now() {
        // Due at 12:00:00 and finished at 12:00:40: the anchored 12:00:15 is past, so the next run
        // is 15 s from now (12:00:55) instead of a burst of catch-up ticks.
        assert_eq!(
            next_slot(Job::OutboxDispatch, at(12, 0, 0), at(12, 0, 40), 300),
            at(12, 0, 55)
        );
        // An hourly job that finishes inside its hour still lands on the next :05.
        assert_eq!(
            next_slot(Job::EarningsRelease, at(12, 5, 0), at(12, 5, 30), 300),
            at(13, 5, 0)
        );
        // One that overran past the next slot starts from now: the next :05 after 13:06 is 14:05.
        assert_eq!(
            next_slot(Job::EarningsRelease, at(12, 5, 0), at(13, 6, 0), 300),
            at(14, 5, 0)
        );
        // Finishing exactly on the next slot runs again immediately instead of skipping it.
        assert_eq!(
            next_slot(Job::OutboxDispatch, at(12, 0, 0), at(12, 0, 15), 300),
            at(12, 0, 15)
        );
    }
}
