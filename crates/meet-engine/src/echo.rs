//! Echo cancellation spread over several processor cores.

use std::ops::Range;
use std::path::Path;
use std::thread;

use meet_audio::{WavWriter, read_wav};

use crate::tools::{MODEL_RATE, cancel_echo, convert};
use crate::{EngineError, Installation};

/// Most parts processed at once. An M4 Max runs one stream at 33x real time and six at a
/// combined 105x; further streams add little and take cores from the diarizer.
const MAX_PARTS: usize = 6;
/// Shortest part worth its own process.
const MIN_PART: usize = 60 * MODEL_RATE as usize;
/// Audio before a part that is processed and discarded, giving the canceller time to learn
/// the echo path before its output counts.
const LEAD_IN: usize = 10 * MODEL_RATE as usize;

/// Removes the call's own sound from the microphone track. All files are 16 kHz mono PCM on
/// one timeline, and `output` is as long as `mic`. `dir` receives temporary files.
pub fn clean_microphone(
    install: &Installation,
    mic: &Path,
    system: &Path,
    output: &Path,
    dir: &Path,
) -> Result<(), EngineError> {
    let (mic, system) = match (read_wav(mic), read_wav(system)) {
        (Ok(mic), Ok(system)) => (mic.samples, system.samples),
        (Err(error), _) | (_, Err(error)) => return Err(EngineError::Audio(error)),
    };
    let (mic, system) = (&mic, &system);
    let cleaned: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = parts(mic.len())
            .enumerate()
            .map(|(n, part)| {
                scope.spawn(move || {
                    clean_part(install, mic, system, part, &dir.join(format!("echo{n}")))
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join()).collect()
    });

    let mut samples = Vec::with_capacity(mic.len());
    for part in cleaned {
        match part {
            Ok(Ok(part)) => samples.extend_from_slice(&part),
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(EngineError::Worker),
        }
    }
    write_samples(output, &samples)
}

fn clean_part(
    install: &Installation,
    mic: &[i16],
    system: &[i16],
    part: Range<usize>,
    dir: &Path,
) -> Result<Vec<i16>, EngineError> {
    match std::fs::create_dir(dir) {
        Ok(()) => {}
        Err(source) => {
            return Err(EngineError::Io {
                path: dir.to_path_buf(),
                source,
            });
        }
    }
    let from = part.start.saturating_sub(LEAD_IN);
    let (mic_wav, system_wav) = (dir.join("mic.wav"), dir.join("system.wav"));
    let (float_wav, clean_wav) = (dir.join("float.wav"), dir.join("clean.wav"));
    // The tracks can differ slightly in length; the engine pads a short reference itself.
    let reference = &system[from.min(system.len())..part.end.min(system.len())];
    let steps = [
        write_samples(&mic_wav, &mic[from..part.end]),
        write_samples(&system_wav, reference),
    ];
    for step in steps {
        match step {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
    }
    match cancel_echo(install, &mic_wav, &system_wav, &float_wav) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    // The engine writes floating point; convert back to the pipeline's format.
    match convert(&float_wav, &clean_wav) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    let mut samples = match read_wav(&clean_wav) {
        Ok(audio) => audio.samples,
        Err(error) => return Err(EngineError::Audio(error)),
    };
    samples.drain(..(part.start - from).min(samples.len()));
    // Exact lengths keep every later part at its proper time.
    samples.resize(part.len(), 0);
    Ok(samples)
}

/// Splits `len` samples into equal consecutive ranges.
fn parts(len: usize) -> impl Iterator<Item = Range<usize>> {
    let count = (len / MIN_PART).clamp(1, MAX_PARTS);
    (0..count).map(move |n| len * n / count..len * (n + 1) / count)
}

/// Writes 16 kHz mono PCM.
pub fn write_samples(path: &Path, samples: &[i16]) -> Result<(), EngineError> {
    let result = match WavWriter::create(path, MODEL_RATE) {
        Ok(mut writer) => match writer.write(samples) {
            Ok(()) => writer.finish(),
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => Ok(()),
        Err(error) => Err(EngineError::Audio(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_PARTS, MIN_PART, parts};

    #[test]
    fn parts_cover_everything_once() {
        for len in [0, 1, MIN_PART, MIN_PART * 2 + 1, MIN_PART * 100 + 7] {
            let ranges: Vec<_> = parts(len).collect();
            assert!(ranges.len() <= MAX_PARTS);
            assert_eq!(ranges.first().map(|r| r.start), Some(0));
            assert_eq!(ranges.last().map(|r| r.end), Some(len));
            assert!(ranges.windows(2).all(|pair| pair[0].end == pair[1].start));
        }
        assert_eq!(parts(MIN_PART * 2 - 1).count(), 1);
    }
}
