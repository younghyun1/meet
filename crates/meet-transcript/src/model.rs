//! Types shared by the parsing, attribution and rendering steps.

use std::fmt;

use serde::{Serialize, Serializer};

/// One recognized word. Times are seconds from the start of the recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Word {
    /// When the word starts.
    pub start: f64,
    /// When the word ends.
    pub end: f64,
    /// The word, with any attached punctuation.
    pub text: String,
}

/// A stretch of speech by one diarized voice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    /// When the voice starts.
    pub start: f64,
    /// When the voice stops.
    pub end: f64,
    /// Diarizer slot. Slots are arbitrary, unlike the numbers shown to the reader.
    pub slot: u32,
}

/// Who said something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Speaker {
    /// The person at the microphone.
    Me,
    /// A voice in the same room as the microphone, numbered from 1.
    Room(u32),
    /// A voice arriving through the call or in an imported file, numbered from 1.
    Remote(u32),
}

impl fmt::Display for Speaker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Me => f.write_str("Me"),
            Self::Room(n) => write!(f, "Room {n}"),
            Self::Remote(n) => write!(f, "Speaker {n}"),
        }
    }
}

impl Serialize for Speaker {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Consecutive words by one speaker.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Turn {
    /// Who is speaking.
    pub speaker: Speaker,
    /// Start of the first word.
    pub start: f64,
    /// End of the last word.
    pub end: f64,
    /// Words in spoken order.
    pub words: Vec<Word>,
}

impl Turn {
    /// Words joined with spaces, or directly for scripts written without them.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.words.iter().map(|w| w.text.len() + 1).sum());
        for word in &self.words {
            let joins = match (out.chars().next_back(), word.text.chars().next()) {
                (Some(left), Some(right)) => is_unspaced(left) && is_unspaced(right),
                _ => true,
            };
            if !joins {
                out.push(' ');
            }
            out.push_str(&word.text);
        }
        out
    }
}

/// Kana, Han and full-width punctuation. Hangul is excluded: Korean separates words.
fn is_unspaced(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{FF00}'..='\u{FF65}')
}

/// A finished transcript.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transcript {
    /// Heading, normally the recording's name.
    pub title: String,
    /// Speech model that produced the words.
    pub model: String,
    /// Length of the audio in seconds.
    pub duration: f64,
    /// Turns ordered by start time.
    pub turns: Vec<Turn>,
}

#[cfg(test)]
mod tests {
    use super::{Speaker, Turn, Word};

    fn text(words: &[&str]) -> String {
        let words = words
            .iter()
            .map(|w| Word {
                start: 0.0,
                end: 0.0,
                text: (*w).to_owned(),
            })
            .collect();
        Turn {
            speaker: Speaker::Me,
            start: 0.0,
            end: 0.0,
            words,
        }
        .text()
    }

    #[test]
    fn spaces_follow_the_script() {
        assert_eq!(text(&["Hello,", "world."]), "Hello, world.");
        assert_eq!(text(&["안녕하세요", "여러분"]), "안녕하세요 여러분");
        assert_eq!(text(&["今日", "は", "晴れ", "。"]), "今日は晴れ。");
        assert_eq!(text(&["今日", "Rust"]), "今日 Rust");
        assert_eq!(text(&[]), "");
    }
}
