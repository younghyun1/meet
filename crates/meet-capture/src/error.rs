//! Failures of recording.

use meet_audio::AudioError;

/// Why a recording could not start or continue.
#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    /// macOS has not granted screen recording, which covers system audio.
    #[error(
        "no permission to record system audio. Allow your terminal under System Settings > \
         Privacy & Security > Screen & System Audio Recording, then restart the terminal"
    )]
    ScreenPermission,
    /// macOS has not granted the microphone.
    #[error(
        "no permission to use the microphone. Allow your terminal under System Settings > \
         Privacy & Security > Microphone, or record with --no-mic"
    )]
    MicrophonePermission,
    /// ScreenCaptureKit needs a display to attach to, even for audio.
    #[error("no display is available to capture from")]
    NoDisplay,
    /// ScreenCaptureKit reported an error.
    #[error("ScreenCaptureKit: {0}")]
    Framework(String),
    /// ScreenCaptureKit did not answer.
    #[error("ScreenCaptureKit did not respond within {0} seconds")]
    Timeout(u64),
    /// Core Media refused to hand over the audio in a buffer.
    #[error("captured audio could not be read (Core Media error {0})")]
    Unreadable(i32),
    /// The device delivers audio in a format this program does not know.
    #[error("the audio device uses an unsupported sample format")]
    UnsupportedFormat,
    /// A file could not be written.
    #[error(transparent)]
    Audio(#[from] AudioError),
}
