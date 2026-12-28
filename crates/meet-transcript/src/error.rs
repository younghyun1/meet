//! Failures of parsing and rendering.

/// Why engine output could not be understood or a transcript not written out.
#[derive(Debug, thiserror::Error)]
pub enum TranscriptError {
    /// JSON did not have the expected shape.
    #[error("unexpected JSON from the speech engine: {0}")]
    Json(#[source] serde_json::Error),
    /// A speaker line had missing or non-numeric fields.
    #[error("unreadable speaker segment on line {line}")]
    Segment {
        /// One-based line number.
        line: usize,
    },
    /// The transcript could not be serialized.
    #[error("could not serialize the transcript: {0}")]
    Serialize(#[source] serde_json::Error),
}
