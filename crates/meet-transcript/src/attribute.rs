//! Assigns words to speakers and orders them into turns.

use std::collections::HashMap;

use crate::{Segment, Speaker, Turn, Word};

/// Silence that starts a new paragraph even when the speaker does not change.
const PARAGRAPH_GAP: f64 = 2.0;
/// Farthest a word may lie from any speech segment and still take its speaker.
const MAX_DISTANCE: f64 = 1.0;

/// Groups one track's words into turns.
///
/// Each word goes to the segment overlapping it most, or else the nearest one within a
/// second, or else the previous word's speaker. `label` turns a slot's order of first
/// appearance (from 1) into a speaker, so numbering follows the conversation.
pub fn turns_for_track(
    words: Vec<Word>,
    segments: &[Segment],
    label: impl Fn(u32) -> Speaker,
) -> Vec<Turn> {
    let mut order: HashMap<u32, u32> = HashMap::new();
    let mut turns: Vec<Turn> = Vec::new();
    let mut slot = None;
    let mut first_live = 0;
    let longest = segments.iter().map(|s| s.end - s.start).fold(0.0, f64::max);

    for word in words {
        // Words and segments both ascend, so segments that can no longer matter are skipped
        // once instead of being scanned for every word.
        while let Some(segment) = segments.get(first_live) {
            if segment.start + longest + MAX_DISTANCE < word.start {
                first_live += 1;
            } else {
                break;
            }
        }
        if let Some(found) = best_slot(&word, &segments[first_live..]) {
            slot = Some(found);
        }
        let next = order.len() as u32 + 1;
        let number = match slot {
            Some(slot) => *order.entry(slot).or_insert(next),
            None => 1,
        };
        push_word(&mut turns, label(number), word);
    }
    turns
}

fn best_slot(word: &Word, segments: &[Segment]) -> Option<u32> {
    let mut best: Option<(f64, u32)> = None;
    for segment in segments {
        if segment.start > word.end + MAX_DISTANCE {
            break;
        }
        // Positive is overlap in seconds, negative is distance.
        let score = word.end.min(segment.end) - word.start.max(segment.start);
        let better = match best {
            Some((top, _)) => score > top,
            None => true,
        };
        if score >= -MAX_DISTANCE && better {
            best = Some((score, segment.slot));
        }
    }
    best.map(|(_, slot)| slot)
}

fn push_word(turns: &mut Vec<Turn>, speaker: Speaker, word: Word) {
    match turns.last_mut() {
        Some(turn) if turn.speaker == speaker && word.start - turn.end < PARAGRAPH_GAP => {
            turn.end = turn.end.max(word.end);
            turn.words.push(word);
        }
        _ => turns.push(Turn {
            speaker,
            start: word.start,
            end: word.end,
            words: vec![word],
        }),
    }
}

/// Interleaves the turns of several tracks by start time.
///
/// Neighbouring turns by one speaker are joined again unless a pause separates them.
/// Overlapping speech stays as whole turns, which reads better than alternating words.
pub fn assemble(tracks: Vec<Vec<Turn>>) -> Vec<Turn> {
    let mut turns: Vec<Turn> = tracks.into_iter().flatten().collect();
    turns.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Turn> = Vec::with_capacity(turns.len());
    for turn in turns {
        match out.last_mut() {
            Some(last) if last.speaker == turn.speaker && turn.start - last.end < PARAGRAPH_GAP => {
                last.end = last.end.max(turn.end);
                last.words.extend(turn.words);
            }
            _ => out.push(turn),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{assemble, turns_for_track};
    use crate::{Segment, Speaker, Word};

    fn word(start: f64, text: &str) -> Word {
        Word {
            start,
            end: start + 0.3,
            text: text.to_owned(),
        }
    }

    fn segment(start: f64, end: f64, slot: u32) -> Segment {
        Segment { start, end, slot }
    }

    #[test]
    fn numbers_speakers_by_first_appearance() {
        let turns = turns_for_track(
            vec![
                word(0.0, "a"),
                word(0.5, "b"),
                word(1.2, "c"),
                word(2.2, "d"),
            ],
            &[
                segment(0.0, 1.0, 7),
                segment(1.1, 2.0, 2),
                segment(2.1, 3.0, 7),
            ],
            Speaker::Remote,
        );
        let got: Vec<_> = turns.iter().map(|t| (t.speaker, t.text())).collect();
        assert_eq!(
            got,
            [
                (Speaker::Remote(1), "a b".to_owned()),
                (Speaker::Remote(2), "c".to_owned()),
                (Speaker::Remote(1), "d".to_owned()),
            ]
        );
    }

    #[test]
    fn long_segment_outlives_short_ones() {
        let segments = [
            segment(0.0, 100.0, 1),
            segment(5.0, 5.1, 2),
            segment(6.0, 6.1, 2),
        ];
        let turns = turns_for_track(
            vec![word(0.0, "a"), word(90.0, "b")],
            &segments,
            Speaker::Remote,
        );
        assert!(turns.iter().all(|t| t.speaker == Speaker::Remote(1)));
    }

    #[test]
    fn unmatched_words_keep_the_previous_speaker() {
        let turns = turns_for_track(
            vec![word(0.0, "a"), word(1.0, "b"), word(9.0, "c")],
            &[segment(0.0, 0.4, 3)],
            Speaker::Remote,
        );
        assert_eq!(turns.len(), 2, "the long pause starts a new paragraph");
        assert!(turns.iter().all(|t| t.speaker == Speaker::Remote(1)));
        assert_eq!(
            turns_for_track(vec![word(0.0, "a")], &[], Speaker::Remote).len(),
            1
        );
    }

    #[test]
    fn interleaves_tracks() {
        let me = turns_for_track(vec![word(1.0, "yes")], &[], |_| Speaker::Me);
        let them = turns_for_track(
            vec![word(0.0, "ok?"), word(5.0, "good")],
            &[],
            Speaker::Remote,
        );
        let texts: Vec<_> = assemble(vec![me, them]).iter().map(|t| t.text()).collect();
        assert_eq!(texts, ["ok?", "yes", "good"]);
    }
}
