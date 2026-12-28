//! The program's error type.

use std::path::PathBuf;

/// Why a command failed.
#[derive(Debug, thiserror::Error)]
pub enum MeetError {
    /// Recording failed.
    #[error(transparent)]
    Capture(#[from] meet_capture::CaptureError),
    /// Transcription or setup failed.
    #[error(transparent)]
    Engine(#[from] meet_engine::EngineError),
    /// Rendering failed.
    #[error(transparent)]
    Transcript(#[from] meet_transcript::TranscriptError),
    /// A file operation failed.
    #[error("{path}: {source}")]
    Io {
        /// File the operation was on.
        path: PathBuf,
        /// Underlying error.
        source: std::io::Error,
    },
    /// The home directory is unknown.
    #[error("HOME is not set; pass --dir")]
    NoHome,
    /// The signal handler could not be installed.
    #[error("could not handle Ctrl-C: {0}")]
    Signal(#[source] std::io::Error),
    /// Nothing has been recorded yet.
    #[error("no recordings in {0}")]
    NoRecordings(PathBuf),
    /// The recording has not been transcribed.
    #[error("{0} has no transcript yet; run `meet transcribe`")]
    NotTranscribed(PathBuf),
    /// No audio arrived from either source.
    #[error("no audio was captured")]
    NothingCaptured,
}
