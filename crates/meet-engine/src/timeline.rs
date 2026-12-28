//! Packs the speech of several tracks into one engine run.
//!
//! Loading a multi-gigabyte model dominates short jobs, so all tracks share one run. Only
//! speech is included: recognizers invent sentences for noise, and drop real ones that
//! follow a long silence. Word times are mapped back to the original tracks afterwards.

use meet_transcript::{Segment, Word};

use crate::tools::MODEL_RATE;

/// Audio kept around each detected speech segment, protecting soft onsets and endings.
/// Pauses shorter than twice this are therefore kept whole.
const PADDING: f64 = 0.5;
/// Silence inserted between pieces, so that a cut sounds like a pause and not a click.
const SEPARATOR: f64 = 0.3;

/// A stretch of one track and its place in the packed audio. Times are in seconds.
#[derive(Debug, Clone, Copy)]
struct Piece {
    track: usize,
    /// Start in the packed audio.
    packed: f64,
    /// Start in the original track.
    original: f64,
    length: f64,
}

/// Speech from several tracks laid end to end.
#[derive(Default)]
pub struct Timeline {
    /// Samples at `MODEL_RATE`.
    pub samples: Vec<i16>,
    /// Ordered by `packed`.
    pieces: Vec<Piece>,
    tracks: usize,
}

impl Timeline {
    /// Appends the speech of a track. `segments` must be sorted by start.
    pub fn push(&mut self, track: &[i16], segments: &[Segment]) {
        let mut open: Option<(usize, usize)> = None;
        for segment in segments {
            let start = index(segment.start - PADDING).min(track.len());
            let end = index(segment.end + PADDING).min(track.len());
            open = match open {
                Some((from, to)) if start <= to => Some((from, to.max(end))),
                Some((from, to)) => {
                    self.append(track, from, to);
                    Some((start, end))
                }
                None => Some((start, end)),
            };
        }
        if let Some((from, to)) = open {
            self.append(track, from, to);
        }
        self.tracks += 1;
    }

    fn append(&mut self, track: &[i16], from: usize, to: usize) {
        let Some(audio) = track.get(from..to).filter(|audio| !audio.is_empty()) else {
            return;
        };
        self.pieces.push(Piece {
            track: self.tracks,
            packed: seconds(self.samples.len()),
            original: seconds(from),
            length: seconds(audio.len()),
        });
        self.samples.extend_from_slice(audio);
        self.samples
            .resize(self.samples.len() + index(SEPARATOR), 0);
    }

    /// Sorts words by track and restores their original times.
    pub fn split(&self, words: Vec<Word>) -> Vec<Vec<Word>> {
        let mut tracks: Vec<Vec<Word>> = vec![Vec::new(); self.tracks];
        for mut word in words {
            // The middle decides, since word boundaries can stray slightly across a cut.
            let middle = f64::midpoint(word.start, word.end);
            let after = self.pieces.partition_point(|piece| piece.packed <= middle);
            let Some(piece) = self.pieces.get(after.saturating_sub(1)) else {
                continue;
            };
            let restore =
                |time: f64| piece.original + (time - piece.packed).clamp(0.0, piece.length);
            (word.start, word.end) = (restore(word.start), restore(word.end));
            if let Some(track) = tracks.get_mut(piece.track) {
                track.push(word);
            }
        }
        tracks
    }
}

fn index(seconds: f64) -> usize {
    (seconds.max(0.0) * f64::from(MODEL_RATE)) as usize
}

/// Length of a sample count in seconds.
pub fn seconds(samples: usize) -> f64 {
    samples as f64 / f64::from(MODEL_RATE)
}

#[cfg(test)]
mod tests {
    use meet_transcript::{Segment, Word};

    use super::Timeline;

    fn word(start: f64) -> Word {
        Word {
            start,
            end: start + 0.2,
            text: "w".to_owned(),
        }
    }

    fn segment(start: f64, end: f64) -> Segment {
        Segment {
            start,
            end,
            slot: 0,
        }
    }

    #[test]
    fn restores_times_across_pieces_and_tracks() {
        let mut timeline = Timeline::default();
        // Packed: 9.5..12.5 at 0, 99.5..101.5 at 3.3, then the second track at 5.6.
        timeline.push(
            &vec![1; 16_000 * 200],
            &[segment(10.0, 12.0), segment(100.0, 101.0)],
        );
        timeline.push(&vec![1; 16_000 * 50], &[segment(40.0, 41.0)]);
        assert_eq!(timeline.samples.len(), 16_000 * 7 + 4_800 * 3);

        let tracks = timeline.split(vec![word(0.5), word(3.8), word(6.1)]);
        let starts: Vec<Vec<f64>> = tracks
            .iter()
            .map(|t| t.iter().map(|w| (w.start * 10.0).round() / 10.0).collect())
            .collect();
        assert_eq!(starts, [vec![10.0, 100.0], vec![40.0]]);
    }

    #[test]
    fn keeps_short_pauses_and_merges_overlaps() {
        let mut timeline = Timeline::default();
        let segments = [segment(0.2, 5.0), segment(1.0, 2.0), segment(5.9, 7.0)];
        timeline.push(&vec![1; 16_000 * 10], &segments);
        assert_eq!(timeline.pieces.len(), 1);
        assert_eq!(timeline.samples.len(), 16_000 * 75 / 10 + 4_800);
    }

    #[test]
    fn words_in_a_separator_stay_inside_their_piece() {
        let mut timeline = Timeline::default();
        timeline.push(&vec![1; 16_000 * 10], &[segment(1.0, 2.0)]);
        let tracks = timeline.split(vec![word(2.05)]);
        assert!(tracks[0][0].end <= 2.5);
    }

    #[test]
    fn tolerates_silent_tracks_and_late_segments() {
        let mut timeline = Timeline::default();
        timeline.push(&[1; 100], &[segment(90.0, 91.0)]);
        timeline.push(&[1; 100], &[]);
        assert!(timeline.samples.is_empty());
        assert_eq!(
            timeline.split(vec![word(0.0)]),
            vec![Vec::new(), Vec::new()]
        );
    }
}
