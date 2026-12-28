//! Transcript logic: parsing engine output, attributing words to speakers, rendering.
//!
//! Nothing here touches audio, processes or the filesystem, so all of it is unit tested.

mod attribute;
mod error;
mod format;
mod model;
mod parse;
mod render;

pub use attribute::{assemble, turns_for_track};
pub use error::TranscriptError;
pub use format::timestamp;
pub use model::{Segment, Speaker, Transcript, Turn, Word};
pub use parse::{parse_bracketed_words, parse_json_words, parse_rttm};
pub use render::{render_json, render_markdown};
