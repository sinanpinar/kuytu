//! Wire shapes (the `dto` layer).
//!
//! Field order is part of the contract: `serde_json/preserve_order` keeps it, and the Python
//! application emits `id, username, display_name, …`. Reordering a struct is therefore an API
//! change, not a refactor.

pub mod ads;
pub mod ai_generation;
pub mod analytics;
pub mod auth;
pub mod automation;
pub mod chapter;
pub mod common;
pub mod integrations;
pub mod moderation;
pub mod money;
pub mod review;
pub mod settings;
pub mod social;
pub mod story;
pub mod taxonomy;
pub mod user;
