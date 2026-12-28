//! Transcript output formats.

use std::fmt::Write;

use crate::{Transcript, TranscriptError, timestamp};

/// Renders Markdown with one paragraph per turn.
pub fn render_markdown(transcript: &Transcript) -> String {
    let mut out = String::new();
    // Writing to a String cannot fail, so the results carry no information.
    let _ = writeln!(out, "# {}\n", transcript.title);
    let _ = writeln!(
        out,
        "Duration {} - transcribed locally with {}\n",
        timestamp(transcript.duration),
        transcript.model
    );
    if transcript.turns.is_empty() {
        out.push_str("No speech was recognized.\n");
    }
    for turn in &transcript.turns {
        let _ = writeln!(
            out,
            "**{}** [{}] {}\n",
            turn.speaker,
            timestamp(turn.start),
            turn.text()
        );
    }
    out
}

/// Renders JSON including word times.
pub fn render_json(transcript: &Transcript) -> Result<Vec<u8>, TranscriptError> {
    match serde_json::to_vec_pretty(transcript) {
        Ok(json) => Ok(json),
        Err(error) => Err(TranscriptError::Serialize(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::{render_json, render_markdown};
    use crate::{Speaker, Transcript, Turn, Word};

    fn sample() -> Transcript {
        let words = vec![Word {
            start: 65.0,
            end: 65.4,
            text: "Hello.".to_owned(),
        }];
        Transcript {
            title: "standup".to_owned(),
            model: "test".to_owned(),
            duration: 70.0,
            turns: vec![Turn {
                speaker: Speaker::Remote(2),
                start: 65.0,
                end: 65.4,
                words,
            }],
        }
    }

    #[test]
    fn renders_both_formats() -> Result<(), crate::TranscriptError> {
        assert!(render_markdown(&sample()).contains("**Speaker 2** [01:05] Hello."));
        let json = String::from_utf8_lossy(&render_json(&sample())?).into_owned();
        assert!(json.contains("\"speaker\": \"Speaker 2\""));
        Ok(())
    }

    #[test]
    fn says_so_when_empty() {
        let empty = Transcript {
            turns: Vec::new(),
            ..sample()
        };
        assert!(render_markdown(&empty).contains("No speech"));
    }
}
