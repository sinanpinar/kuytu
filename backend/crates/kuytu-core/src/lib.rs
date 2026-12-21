//! Shared building blocks for the Kuytu Rust backend (ADR-060).
//!
//! This crate is deliberately framework-thin: it holds the pieces every binary needs
//! (configuration, the error envelope, the crypto formats that must stay compatible with
//! the Python application, the MySQL/Redis clients and the HTTP middleware stack) and
//! nothing that belongs to a single feature.

pub mod config;
pub mod crypto;
pub mod db;
pub mod error;
pub mod logging;
pub mod middleware;
pub mod rate_limit;
pub mod redis;

/// A router state shared by every handler: configuration plus the two data clients.
///
/// The clients are cheap, cloneable handles (a `sqlx` pool and a `redis` connection manager),
/// so the state is cloned per request without duplicating connections.
#[derive(Clone)]
pub struct AppState {
    pub config: std::sync::Arc<config::Config>,
    pub db: sqlx::MySqlPool,
    /// The `::` prefix is required: this crate has its own `redis` module, which would
    /// otherwise shadow the external `redis` crate in this path.
    pub redis: ::redis::aio::ConnectionManager,
}
