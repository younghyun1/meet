//! Builds the engine and downloads the models.

use std::path::Path;
use std::process::Command;

use meet_audio::WavWriter;

use crate::manifest::Manifest;
use crate::process::{capture, interactive};
use crate::tools::{MODEL_RATE, cancel_echo, diarize, recognize};
use crate::{EngineError, Installation, Model, TranscribeOptions};

const REPOSITORY: &str = "https://github.com/FluidInference/FluidAudio.git";
/// Tag to fetch. The commit below is what is trusted, since tags can move.
const TAG: &str = "v0.18.8";
const COMMIT: &str = "7e73ea3099706a21cf06e478c4440d1e9cdd0830";

/// Installs whatever is missing. `progress` receives one line per step.
pub fn setup(install: &Installation, progress: impl Fn(&str)) -> Result<(), EngineError> {
    progress("Fetching the speech engine");
    match fetch_engine(install) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    progress("Building the speech engine");
    match build_engine(install) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    progress("Downloading and verifying Cohere Transcribe 2.0 (4.3 GB)");
    match fetch_cohere(install) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    progress("Preparing the models for this Mac; the first run can take several minutes");
    warm_up(install)
}

fn fetch_engine(install: &Installation) -> Result<(), EngineError> {
    let source = install.engine_source();
    if !source.exists() {
        match create_dir(install.root()) {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
        let mut clone = Command::new("git");
        clone.args([
            "-c",
            "advice.detachedHead=false",
            "clone",
            "--quiet",
            "--depth",
            "1",
            "--branch",
            TAG,
        ]);
        match interactive(clone.arg(REPOSITORY).arg(&source)) {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
    }
    match capture(
        Command::new("git")
            .arg("-C")
            .arg(&source)
            .args(["rev-parse", "HEAD"]),
    ) {
        Ok(head) => {
            let found = String::from_utf8_lossy(&head).trim().to_owned();
            if found == COMMIT {
                Ok(())
            } else {
                Err(EngineError::WrongRevision {
                    path: source,
                    found,
                    expected: COMMIT,
                })
            }
        }
        Err(error) => Err(error),
    }
}

fn build_engine(install: &Installation) -> Result<(), EngineError> {
    let mut build = Command::new("swift");
    build.args([
        "build",
        "--quiet",
        "-c",
        "release",
        "--product",
        "fluidaudiocli",
        "-Xcc",
        "-mcpu=native",
    ]);
    // Captured, not shown: the engine's own warnings say nothing about this installation.
    match capture(build.current_dir(install.engine_source())) {
        Ok(_) => Ok(()),
        Err(error) => Err(error),
    }
}

fn fetch_cohere(install: &Installation) -> Result<(), EngineError> {
    let manifest = match Manifest::cohere() {
        Ok(manifest) => manifest,
        Err(error) => return Err(error),
    };
    let target = install.cohere_model();
    for file in &manifest.files {
        let path = target.join(&file.path);
        let partial = path.with_added_extension("partial");
        if !path.exists() {
            match create_dir(path.parent().unwrap_or(&target)) {
                Ok(()) => {}
                Err(error) => return Err(error),
            }
            let mut curl = Command::new("/usr/bin/curl");
            curl.args([
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--retry",
                "5",
                "--continue-at",
                "-",
            ]);
            // A progress bar only where there is something to watch.
            curl.arg(if file.size > 10_000_000 {
                "--progress-bar"
            } else {
                "--silent"
            });
            match interactive(curl.arg("--output").arg(&partial).arg(manifest.url(file))) {
                Ok(()) => {}
                Err(error) => return Err(error),
            }
            match file.verify(&partial) {
                Ok(()) => {}
                Err(error) => return Err(error),
            }
            // Renamed only after verification, so an existing file is always a good one.
            match std::fs::rename(&partial, &path) {
                Ok(()) => {}
                Err(source) => return Err(EngineError::Io { path, source }),
            }
        } else {
            match file.verify(&path) {
                Ok(()) => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(())
}

/// Runs every model once. The engine downloads its smaller models on first use, and macOS
/// compiles each model for the local chip; both are better done now than after a meeting.
fn warm_up(install: &Installation) -> Result<(), EngineError> {
    let scratch = match tempfile::tempdir() {
        Ok(scratch) => scratch,
        Err(source) => {
            return Err(EngineError::Io {
                path: std::env::temp_dir(),
                source,
            });
        }
    };
    let silence = scratch.path().join("silence.wav");
    let written = match WavWriter::create(&silence, MODEL_RATE) {
        Ok(mut writer) => match writer.write(&hum()) {
            Ok(()) => writer.finish(),
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    };
    match written {
        Ok(()) => {}
        Err(error) => return Err(EngineError::Audio(error)),
    }
    match cancel_echo(
        install,
        &silence,
        &silence,
        &scratch.path().join("clean.wav"),
    ) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    match diarize(install, &silence, &scratch.path().join("speakers.rttm")) {
        Ok(_) => {}
        Err(error) => return Err(error),
    }
    for model in [Model::Cohere, Model::Parakeet] {
        let options = TranscribeOptions {
            model,
            language: None,
            clean: false,
            room: false,
        };
        match recognize(
            install,
            &silence,
            &scratch.path().join("words.json"),
            &options,
        ) {
            Ok(_) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Two seconds of faint square wave: digital silence would be skipped, not processed.
fn hum() -> Vec<i16> {
    (0..MODEL_RATE * 2)
        .map(|n| if n / 80 % 2 == 0 { 200 } else { -200 })
        .collect()
}

fn create_dir(path: &Path) -> Result<(), EngineError> {
    match std::fs::create_dir_all(path) {
        Ok(()) => Ok(()),
        Err(source) => Err(EngineError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}
