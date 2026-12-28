//! Choices the caller makes about a transcription.

/// Name of the speech model, as shown in transcripts.
pub const MODEL_NAME: &str = "Cohere Transcribe 2.0";

/// Settings of one transcription.
#[derive(Debug, Clone, Default)]
pub struct TranscribeOptions {
    /// ISO 639-1 code, or `None` to detect the language.
    pub language: Option<String>,
    /// Drop fillers and false starts.
    pub clean: bool,
    /// Tell apart several people sharing the microphone instead of labelling it "Me".
    pub room: bool,
}
