//! Failures of WAV reading and writing.

use std::path::PathBuf;

/// Why a WAV file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// The operating system refused a file operation.
    #[error("{path}: {source}")]
    Io {
        /// File the operation was on.
        path: PathBuf,
        /// Underlying error.
        source: std::io::Error,
    },
    /// The file is not the 16-bit mono PCM this workspace uses.
    #[error("{path}: not 16-bit mono PCM WAV ({reason})")]
    Format {
        /// Offending file.
        path: PathBuf,
        /// What was wrong with it.
        reason: &'static str,
    },
    /// RIFF sizes are 32-bit, so one file cannot hold more than 4 GiB.
    #[error("{path}: recording reached the 4 GiB limit of a WAV file")]
    TooLarge {
        /// File that is full.
        path: PathBuf,
    },
}
