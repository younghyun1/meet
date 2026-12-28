//! `meet transcribe`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use meet_engine::{Installation, Model, Sources, TranscribeOptions};
use meet_transcript::{Transcript, render_json, render_markdown, timestamp};

use crate::args::{ModelArg, TranscribeArgs};
use crate::error::MeetError;
use crate::session;

/// Transcribes a recording directory or a media file and saves the result beside it.
pub fn run(path: &Path, args: &TranscribeArgs) -> Result<(), MeetError> {
    let model = match args.model() {
        ModelArg::Parakeet => Model::Parakeet,
        ModelArg::Cohere => Model::Cohere,
    };
    let options = TranscribeOptions {
        model,
        language: Some(args.language.clone()).filter(|language| language != "auto"),
        clean: args.clean,
        room: args.room,
    };
    let install = match Installation::locate() {
        Ok(install) => install,
        Err(error) => return Err(MeetError::Engine(error)),
    };

    let (system, mic) = (path.join(session::SYSTEM), path.join(session::MIC));
    let sources = if path.is_dir() {
        Sources {
            system: system.is_file().then_some(&*system),
            mic: mic.is_file().then_some(&*mic),
        }
    } else {
        Sources {
            system: Some(path),
            mic: None,
        }
    };

    eprintln!("Transcribing with {}", model.title());
    let started = Instant::now();
    let (turns, duration) = match meet_engine::transcribe(&install, sources, &options) {
        Ok(result) => result,
        Err(error) => return Err(MeetError::Engine(error)),
    };
    let elapsed = started.elapsed().as_secs_f64();

    let transcript = Transcript {
        title: path
            .file_stem()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned(),
        model: model.title().to_owned(),
        duration,
        turns,
    };
    let (markdown_path, json_path) = outputs(path);
    let markdown = render_markdown(&transcript);
    let json = match render_json(&transcript) {
        Ok(json) => json,
        Err(error) => return Err(MeetError::Transcript(error)),
    };
    for (path, contents) in [(&markdown_path, markdown.as_bytes()), (&json_path, &json)] {
        match std::fs::write(path, contents) {
            Ok(()) => {}
            Err(source) => {
                return Err(MeetError::Io {
                    path: path.clone(),
                    source,
                });
            }
        }
    }
    eprintln!(
        "{} of audio in {elapsed:.1} s ({:.0}x real time)",
        timestamp(duration),
        duration / elapsed.max(0.001)
    );
    if args.print {
        print!("{markdown}");
    }
    println!("{}", markdown_path.display());
    Ok(())
}

/// Output paths: inside a recording, or next to a file and named after it.
fn outputs(path: &Path) -> (PathBuf, PathBuf) {
    if path.is_dir() {
        (path.join(session::TRANSCRIPT), path.join("transcript.json"))
    } else {
        (
            path.with_extension("transcript.md"),
            path.with_extension("transcript.json"),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::outputs;

    #[test]
    fn file_outputs_keep_the_original_name() {
        let (markdown, json) = outputs(Path::new("/x/call.m4a"));
        assert_eq!(markdown, Path::new("/x/call.transcript.md"));
        assert_eq!(json, Path::new("/x/call.transcript.json"));
    }
}
