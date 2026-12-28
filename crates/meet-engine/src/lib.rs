//! Runs the FluidAudio command-line engine, which hosts the Core ML speech models.
//!
//! The models exist as Core ML packages with a Swift host only, so this crate treats that
//! host like any external tool: `setup` builds a pinned release, `pipeline` calls it.

mod echo;
mod error;
mod manifest;
mod options;
mod paths;
mod pipeline;
mod process;
mod setup;
mod timeline;
mod tools;

pub use error::EngineError;
pub use options::{MODEL_NAME, TranscribeOptions};
pub use paths::Installation;
pub use pipeline::{Sources, transcribe};
pub use setup::setup;
