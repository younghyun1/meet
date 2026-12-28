//! Failures of installing and running the speech engine.

use std::path::PathBuf;

use meet_audio::AudioError;
use meet_transcript::TranscriptError;

/// Why the engine could not be installed or a recording not transcribed.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// `setup` has not run, or did not finish.
    #[error("{0} is missing; run `meet setup` first")]
    NotInstalled(PathBuf),
    /// The home directory is unknown, so there is nowhere to install to.
    #[error("HOME is not set")]
    NoHome,
    /// A program could not be started.
    #[error("could not run {program}: {source}")]
    Spawn {
        /// Program name.
        program: String,
        /// Underlying error.
        source: std::io::Error,
    },
    /// A program ran and failed.
    #[error("{program} failed ({status}):\n{detail}")]
    Failed {
        /// Program name.
        program: String,
        /// Exit status.
        status: std::process::ExitStatus,
        /// Last lines it printed.
        detail: String,
    },
    /// A file operation failed.
    #[error("{path}: {source}")]
    Io {
        /// File the operation was on.
        path: PathBuf,
        /// Underlying error.
        source: std::io::Error,
    },
    /// The embedded model list is malformed.
    #[error("embedded model manifest: {0}")]
    Manifest(#[source] serde_json::Error),
    /// A downloaded file is not the one this version was tested with.
    #[error("{path}: checksum mismatch; delete it and run `meet setup` again")]
    Checksum {
        /// Offending file.
        path: PathBuf,
    },
    /// The engine checkout is at an unexpected commit.
    #[error("{path} is at {found}, expected {expected}; move it away and run `meet setup` again")]
    WrongRevision {
        /// Checkout directory.
        path: PathBuf,
        /// Commit found there.
        found: String,
        /// Commit this version pins.
        expected: &'static str,
    },
    /// There is no recording to transcribe.
    #[error("no audio to transcribe")]
    NoSources,
    /// A pipeline thread died.
    #[error("internal error: a pipeline thread stopped unexpectedly")]
    Worker,
    /// Reading or writing audio failed.
    #[error(transparent)]
    Audio(#[from] AudioError),
    /// Engine output could not be understood.
    #[error(transparent)]
    Transcript(#[from] TranscriptError),
}
