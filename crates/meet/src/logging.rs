//! Structured logging.

use tracing_subscriber::EnvFilter;

/// Sends JSON events to stderr, since stdout carries transcripts and paths.
///
/// Only warnings are shown by default: this is an interactive program whose progress is
/// printed separately. `MEET_LOG=info` adds the time taken by each pipeline stage.
pub fn init() {
    let filter = match EnvFilter::try_from_env("MEET_LOG") {
        Ok(filter) => filter,
        Err(_) => EnvFilter::new("warn"),
    };
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_current_span(true)
        .with_span_list(false)
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}
