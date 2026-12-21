//! Redis access: one multiplexed connection manager for the process.
//!
//! Redis holds refresh sessions, e-mail/reset tokens, rate-limit buckets, cached public reads
//! and ad counters. The connection manager reconnects on its own, so a Redis restart degrades
//! the features that need it instead of killing the process (the Python application behaves the
//! same way: cache and rate limiting fail open, session tokens fail closed).

use redis::Client;
use redis::aio::ConnectionManager;

use crate::config::Config;

/// Open the shared connection manager.
pub async fn connect(config: &Config) -> Result<ConnectionManager, redis::RedisError> {
    let client = Client::open(config.redis_url())?;
    client.get_connection_manager().await
}

/// Readiness probe.
pub async fn ping(connection: &mut ConnectionManager) -> Result<(), redis::RedisError> {
    redis::cmd("PING")
        .query_async::<String>(connection)
        .await
        .map(|_| ())
}
