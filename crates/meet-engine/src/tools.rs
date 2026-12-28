//! One function per external command the pipeline uses.

use std::path::Path;
use std::process::Command;

use meet_transcript::{Segment, Word, parse_bracketed_words, parse_json_words, parse_rttm};

use crate::process::capture;
use crate::{EngineError, Installation, Model, TranscribeOptions};

/// Rate every model in the pipeline works at.
pub const MODEL_RATE: u32 = 16_000;
/// Windows processed at once. The Neural Engine encodes them one at a time, so this only has
/// to be high enough that a window is always waiting; an M4 Max gains nothing beyond six.
const CONCURRENCY: &str = "6";

/// Converts any format Core Audio reads to 16 kHz mono PCM.
pub fn convert(input: &Path, output: &Path) -> Result<(), EngineError> {
    // Without `--mix`, afconvert keeps only the first channel of a stereo file. With it,
    // afconvert refuses files that are mono already, so those take the second attempt.
    match run_afconvert(input, output, &["--mix"]) {
        Ok(()) => Ok(()),
        Err(EngineError::Failed { .. }) => run_afconvert(input, output, &[]),
        Err(error) => Err(error),
    }
}

fn run_afconvert(input: &Path, output: &Path, extra: &[&str]) -> Result<(), EngineError> {
    let mut command = Command::new("/usr/bin/afconvert");
    command.args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"]);
    match capture(command.args(extra).arg(input).arg(output)) {
        Ok(_) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Removes the call's own sound from the microphone track, plus noise and reverb.
pub fn cancel_echo(
    install: &Installation,
    mic: &Path,
    system: &Path,
    output: &Path,
) -> Result<(), EngineError> {
    let engine = match install.engine() {
        Ok(engine) => engine,
        Err(error) => return Err(error),
    };
    let mut command = Command::new(engine);
    command
        .arg("enhance")
        .arg(mic)
        .arg("--reference")
        .arg(system)
        .arg("--output")
        .arg(output);
    match capture(&mut command) {
        Ok(_) => produced(output),
        Err(error) => Err(error),
    }
}

/// Finds who speaks when. The offline preset is the most accurate and runs on the GPU,
/// leaving the Neural Engine to speech recognition.
pub fn diarize(
    install: &Installation,
    audio: &Path,
    output: &Path,
) -> Result<Vec<Segment>, EngineError> {
    let engine = match install.engine() {
        Ok(engine) => engine,
        Err(error) => return Err(error),
    };
    let mut command = Command::new(engine);
    command.arg("nemotron3-diarize").arg(audio);
    command
        .args(["--variant", "offline", "--compute-units", "gpu", "--output"])
        .arg(output);
    match capture(&mut command) {
        Ok(_) => {}
        Err(error) => return Err(error),
    }
    let rttm = match std::fs::read_to_string(output) {
        Ok(rttm) => rttm,
        Err(source) => {
            return Err(EngineError::Io {
                path: output.to_path_buf(),
                source,
            });
        }
    };
    match parse_rttm(&rttm) {
        Ok(segments) => Ok(segments),
        Err(error) => Err(EngineError::Transcript(error)),
    }
}

/// Recognizes speech. `report` is a scratch path for engines that answer in a file.
pub fn recognize(
    install: &Installation,
    audio: &Path,
    report: &Path,
    options: &TranscribeOptions,
) -> Result<Vec<Word>, EngineError> {
    let engine = match install.engine() {
        Ok(engine) => engine,
        Err(error) => return Err(error),
    };
    let mut command = Command::new(engine);
    match options.model {
        Model::Cohere => {
            let model = match install.installed_cohere_model() {
                Ok(model) => model,
                Err(error) => return Err(error),
            };
            command
                .arg("cohere-transcribe")
                .arg(audio)
                .args(["--model", "2.0", "--model-dir"])
                .arg(model);
            command.args(["--language", options.language.as_deref().unwrap_or("auto")]);
            command.args([
                "--transcript-mode",
                if options.clean { "clean" } else { "verbatim" },
            ]);
            command.args([
                "--timestamps",
                "--skip-silent",
                "--concurrency",
                CONCURRENCY,
            ]);
            // Decoding on the CPU leaves the Neural Engine to the encoder. On an M4 Max that
            // takes 13 s for a 17 min meeting, against 29 s with both on the Neural Engine
            // and 25 s with the encoder on the GPU, which also needs over 25 GB of memory.
            command.args([
                "--encoder-compute-units",
                "ane",
                "--decoder-compute-units",
                "cpu-only",
            ]);
            match capture(&mut command) {
                Ok(stdout) => Ok(parse_bracketed_words(&String::from_utf8_lossy(&stdout))),
                Err(error) => Err(error),
            }
        }
        Model::Parakeet => {
            command
                .arg("transcribe")
                .arg(audio)
                .args(["--model-version", "ultra", "--output-json"])
                .arg(report);
            match capture(&mut command) {
                Ok(_) => {}
                Err(error) => return Err(error),
            }
            let json = match std::fs::read(report) {
                Ok(json) => json,
                Err(source) => {
                    return Err(EngineError::Io {
                        path: report.to_path_buf(),
                        source,
                    });
                }
            };
            match parse_json_words(&json) {
                Ok(words) => Ok(words),
                Err(error) => Err(EngineError::Transcript(error)),
            }
        }
    }
}

/// The engine can log an error yet exit successfully, so the output file is the evidence.
fn produced(path: &Path) -> Result<(), EngineError> {
    match std::fs::metadata(path) {
        Ok(_) => Ok(()),
        Err(source) => Err(EngineError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use meet_audio::{WavWriter, read_wav};

    use super::convert;

    #[test]
    fn converts_mono_and_mixes_stereo() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let (mono, stereo, out) = (
            dir.path().join("m.wav"),
            dir.path().join("s.wav"),
            dir.path().join("o.wav"),
        );
        let mut writer = WavWriter::create(&mono, 48_000)?;
        // Left 0, right 8000 once the header below declares two channels.
        writer.write(&[0, 8000].repeat(48_000))?;
        writer.finish()?;
        let mut bytes = std::fs::read(&mono)?;
        bytes[22] = 2;
        bytes[32] = 4;
        bytes[28..32].copy_from_slice(&192_000_u32.to_le_bytes());
        std::fs::write(&stereo, bytes)?;

        convert(&mono, &out)?;
        let audio = read_wav(&out)?;
        assert_eq!((audio.sample_rate, audio.samples.len()), (16_000, 32_000));

        convert(&stereo, &out)?;
        let audio = read_wav(&out)?;
        assert_eq!(audio.samples.len(), 16_000);
        assert!(
            audio.samples[8000] > 2000,
            "the right channel must be audible"
        );
        Ok(())
    }
}
