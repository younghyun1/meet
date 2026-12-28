//! Records a call as two synchronized tracks: what the Mac plays, and the microphone.
//!
//! ScreenCaptureKit delivers both with timestamps from one clock, needs no virtual audio
//! device, and leaves playback untouched.

mod convert;
mod error;
mod permission;
mod recorder;
mod sample;
mod stream;
mod track;

pub use error::CaptureError;
pub use recorder::{RecordOptions, Recording, Status, record};
