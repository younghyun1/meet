//! Choices the caller makes about a transcription.

/// Speech model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// Cohere Transcribe 2.0: most accurate, 14 languages including Korean and Japanese.
    Cohere,
    /// Parakeet Ultra: several times faster, 25 European languages.
    Parakeet,
}

impl Model {
    /// Name shown in transcripts.
    pub fn title(self) -> &'static str {
        match self {
            Self::Cohere => "Cohere Transcribe 2.0",
            Self::Parakeet => "Parakeet Ultra",
        }
    }
}

/// Settings of one transcription.
#[derive(Debug, Clone)]
pub struct TranscribeOptions {
    /// Speech model.
    pub model: Model,
    /// ISO 639-1 code, or `None` to detect the language. Parakeet always detects.
    pub language: Option<String>,
    /// Drop fillers and false starts. Cohere only.
    pub clean: bool,
    /// Tell apart several people sharing the microphone instead of labelling it "Me".
    pub room: bool,
}
