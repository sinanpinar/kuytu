//! Row shapes (`model`), one struct per table prefix the W1 endpoints read.
//!
//! Only the columns a handler needs are selected: `SELECT *` would drag untyped `ENUM`/`JSON`
//! columns into the decode path and turn a schema rename into a runtime surprise.

pub mod ai_generation;
pub mod case;
pub mod chapter;
pub mod moderation;
pub mod money;
pub mod social;
pub mod story;
pub mod taxonomy;
pub mod user;
