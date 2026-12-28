//! The transcription pipeline.
//!
//! ```text
//! system ------------ convert --+--------------- diarize (GPU) --+
//!                               v                                +-- recognize (ANE) -- turns
//! microphone -- convert -- cancel echo (CPU) -- diarize (GPU) ---+
//! ```

use std::path::Path;
use std::thread;

use meet_audio::read_wav;
use meet_transcript::{Segment, Speaker, Turn, assemble, turns_for_track};
use tracing::info;

use crate::echo::{clean_microphone, write_samples};
use crate::timeline::{Timeline, seconds};
use crate::tools::{convert, diarize, recognize};
use crate::{EngineError, Installation, TranscribeOptions};

/// Audio to transcribe. Both files share one timeline.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sources<'a> {
    /// The other participants, or an imported file with everybody.
    pub system: Option<&'a Path>,
    /// The local microphone.
    pub mic: Option<&'a Path>,
}

/// A track ready for recognition.
struct Prepared {
    samples: Vec<i16>,
    segments: Vec<Segment>,
}

/// Transcribes the sources and returns the turns with the audio's length in seconds.
pub fn transcribe(
    install: &Installation,
    sources: Sources<'_>,
    options: &TranscribeOptions,
) -> Result<(Vec<Turn>, f64), EngineError> {
    let scratch = match tempfile::Builder::new().prefix("meet-").tempdir() {
        Ok(scratch) => scratch,
        Err(source) => {
            return Err(EngineError::Io {
                path: std::env::temp_dir(),
                source,
            });
        }
    };
    let dir = scratch.path();
    let (system, mic) = match prepare(install, sources, dir) {
        Ok((None, None)) => return Err(EngineError::NoSources),
        Ok(tracks) => tracks,
        Err(error) => return Err(error),
    };

    let mut timeline = Timeline::default();
    let mut duration = 0.0_f64;
    for track in [&system, &mic].into_iter().flatten() {
        duration = duration.max(seconds(track.samples.len()));
        timeline.push(&track.samples, &track.segments);
    }
    if timeline.samples.is_empty() {
        return Ok((Vec::new(), duration));
    }
    let audio = dir.join("speech.wav");
    match write_samples(&audio, &timeline.samples) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    info!(
        duration,
        speech = seconds(timeline.samples.len()),
        "Speech packed"
    );
    // Only the piece list is needed from here on; an hour of audio is over 100 MB.
    timeline.samples = Vec::new();

    let words = match recognize(install, &audio, &dir.join("words.json"), options) {
        Ok(words) => words,
        Err(error) => return Err(error),
    };
    info!(words = words.len(), duration, "Speech recognized");

    let mut words = timeline.split(words).into_iter();
    let mut tracks = Vec::with_capacity(2);
    if let (Some(track), Some(words)) =
        (&system, if system.is_some() { words.next() } else { None })
    {
        tracks.push(turns_for_track(words, &track.segments, Speaker::Remote));
    }
    if let (Some(track), Some(words)) = (&mic, words.next()) {
        let label = |n| {
            if options.room {
                Speaker::Room(n)
            } else {
                Speaker::Me
            }
        };
        tracks.push(turns_for_track(words, &track.segments, label));
    }
    Ok((assemble(tracks), duration))
}

/// Converts, cleans and diarizes both tracks, in parallel where they are independent.
fn prepare(
    install: &Installation,
    sources: Sources<'_>,
    dir: &Path,
) -> Result<(Option<Prepared>, Option<Prepared>), EngineError> {
    let system_wav = dir.join("system.wav");
    let mic_wav = dir.join("mic.wav");
    // Echo cancellation needs both converted tracks, so conversion finishes first.
    let converted = thread::scope(|scope| {
        let system = sources
            .system
            .map(|path| scope.spawn(|| convert(path, &system_wav)));
        let mic = sources.mic.map(|path| convert(path, &mic_wav));
        (system.map(|handle| handle.join()), mic)
    });
    match converted {
        (Some(Err(_)), _) => return Err(EngineError::Worker),
        (Some(Ok(Err(error))), _) | (_, Some(Err(error))) => return Err(error),
        _ => {}
    }

    let (system, mic) = thread::scope(|scope| {
        let system = sources
            .system
            .map(|_| scope.spawn(|| prepare_track(install, &system_wav, &dir.join("system.rttm"))));
        let mic = sources.mic.map(|_| {
            if sources.system.is_none() {
                return prepare_track(install, &mic_wav, &dir.join("mic.rttm"));
            }
            let clean_wav = dir.join("clean.wav");
            match clean_microphone(install, &mic_wav, &system_wav, &clean_wav, dir) {
                Ok(()) => prepare_track(install, &clean_wav, &dir.join("mic.rttm")),
                Err(error) => Err(error),
            }
        });
        (system.map(|handle| handle.join()), mic)
    });
    let system = match system {
        Some(Ok(Ok(track))) => Some(track),
        Some(Ok(Err(error))) => return Err(error),
        Some(Err(_)) => return Err(EngineError::Worker),
        None => None,
    };
    match mic {
        Some(Ok(track)) => Ok((system, Some(track))),
        Some(Err(error)) => Err(error),
        None => Ok((system, None)),
    }
}

fn prepare_track(install: &Installation, wav: &Path, rttm: &Path) -> Result<Prepared, EngineError> {
    let segments = match diarize(install, wav, rttm) {
        Ok(segments) => segments,
        Err(error) => return Err(error),
    };
    match read_wav(wav) {
        Ok(audio) => Ok(Prepared {
            samples: audio.samples,
            segments,
        }),
        Err(error) => Err(EngineError::Audio(error)),
    }
}
