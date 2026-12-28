//! Parsers for the speech engine's three output formats.

use serde::Deserialize;

use crate::{Segment, TranscriptError, Word};

/// Reads `[   12.34 -    12.80] word` lines, ignoring everything else on stdout.
///
/// The engine prints the whole transcript before these lines, so a line that does not
/// match is expected rather than an error.
pub fn parse_bracketed_words(output: &str) -> Vec<Word> {
    output.lines().filter_map(bracketed_word).collect()
}

fn bracketed_word(line: &str) -> Option<Word> {
    let (times, text) = line.strip_prefix('[')?.split_once("] ")?;
    let (start, end) = times.split_once(" - ")?;
    match (start.trim().parse::<f64>(), end.trim().parse::<f64>()) {
        (Ok(start), Ok(end)) if start.is_finite() && end.is_finite() => Some(Word {
            start,
            end,
            text: text.trim().to_owned(),
        }),
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsonOutput {
    word_timings: Vec<JsonWord>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsonWord {
    word: String,
    start_time: f64,
    end_time: f64,
}

/// Reads the `wordTimings` array of the engine's JSON report.
pub fn parse_json_words(json: &[u8]) -> Result<Vec<Word>, TranscriptError> {
    match serde_json::from_slice::<JsonOutput>(json) {
        Ok(output) => Ok(output
            .word_timings
            .into_iter()
            .map(|w| Word {
                start: w.start_time,
                end: w.end_time,
                text: w.word,
            })
            .collect()),
        Err(error) => Err(TranscriptError::Json(error)),
    }
}

/// Reads speaker segments in RTTM, the usual diarization interchange format, sorted by start.
pub fn parse_rttm(rttm: &str) -> Result<Vec<Segment>, TranscriptError> {
    let mut segments = Vec::new();
    for (index, line) in rttm.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match rttm_segment(line) {
            Some(segment) => segments.push(segment),
            None => return Err(TranscriptError::Segment { line: index + 1 }),
        }
    }
    segments.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(segments)
}

fn rttm_segment(line: &str) -> Option<Segment> {
    // Counted from the end because the leading file name may contain spaces.
    let mut fields = line.split_whitespace().rev().skip(2);
    let slot = fields.next()?.strip_prefix("speaker_")?;
    let mut times = fields.skip(2);
    let (length, start) = (times.next()?, times.next()?);
    match (
        start.parse::<f64>(),
        length.parse::<f64>(),
        slot.parse::<u32>(),
    ) {
        (Ok(start), Ok(length), Ok(slot)) => Some(Segment {
            start,
            end: start + length,
            slot,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_bracketed_words, parse_json_words, parse_rttm};

    #[test]
    fn keeps_only_timed_lines() {
        let words = parse_bracketed_words(
            "Hello [sic] there.\n[    0.10 -     0.42] Hello\n[note] x\n[  61.00 -    61.50] there.\n",
        );
        assert_eq!(words.len(), 2);
        assert_eq!(words[1].text, "there.");
        assert!((words[1].start - 61.0).abs() < 1e-9);
    }

    #[test]
    fn reads_json_words() -> Result<(), crate::TranscriptError> {
        let json = br#"{"text":"hi","wordTimings":[{"word":"hi","startTime":1.5,"endTime":2}]}"#;
        assert_eq!(parse_json_words(json)?[0].text, "hi");
        assert!(parse_json_words(b"{}").is_err());
        Ok(())
    }

    #[test]
    fn reads_rttm_with_spaces_in_the_name() -> Result<(), crate::TranscriptError> {
        let segments = parse_rttm(
            "SPEAKER my call 1 5.000 1.500 <NA> <NA> speaker_3 <NA> <NA>\n\nSPEAKER a 1 1.000 2.000 <NA> <NA> speaker_0 <NA> <NA>\n",
        )?;
        assert_eq!((segments[0].slot, segments[1].slot), (0, 3));
        assert!((segments[1].end - 6.5).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn rejects_broken_rttm() {
        assert!(parse_rttm("SPEAKER a 1 x 2.0 <NA> <NA> speaker_0 <NA> <NA>").is_err());
        assert!(parse_rttm("nonsense").is_err());
    }
}
