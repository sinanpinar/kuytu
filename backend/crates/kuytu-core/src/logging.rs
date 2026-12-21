//! Structured logging setup.
//!
//! `LOG_FORMAT=json` emits one JSON object per line (what a container log collector wants);
//! anything else uses the human-readable form for local work. `LOG_LEVEL` accepts the usual
//! `trace|debug|info|warn|error` words and full `tracing` filter directives.

use tracing_subscriber::EnvFilter;

use crate::config::Config;

/// Install the global subscriber. Calling this twice is a no-op rather than a panic, so a test
/// binary that initialises logging keeps working.
pub fn init(config: &Config) {
    let filter = EnvFilter::try_new(&config.log_level).unwrap_or_else(|_| EnvFilter::new("info"));

    if config.log_format.eq_ignore_ascii_case("json") {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .json()
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    }
}
