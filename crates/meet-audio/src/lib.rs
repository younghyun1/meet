//! Audio primitives shared by capture and transcription.
//!
//! Every file this workspace writes is 16-bit mono PCM: speech models consume mono, and
//! 16 bits is beyond the dynamic range of any call.

mod error;
mod reader;
mod resample;
mod writer;

pub use error::AudioError;
pub use reader::{WavAudio, read_wav};
pub use resample::resample_linear;
pub use writer::WavWriter;
