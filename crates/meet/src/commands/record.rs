//! `meet record`.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use meet_capture::{RecordOptions, Status};
use meet_transcript::timestamp;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use tracing::warn;

use crate::args::RecordArgs;
use crate::error::MeetError;
use crate::session;

/// Peak below which a track counts as silent in the level display.
const SILENCE_DBFS: f32 = -60.0;

/// Records until Ctrl-C and returns the new recording's directory.
pub fn run(args: RecordArgs) -> Result<PathBuf, MeetError> {
    let stop = Arc::new(AtomicBool::new(false));
    // SIGHUP as well, so that closing the terminal window still completes the files.
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        match signal_hook::flag::register(signal, Arc::clone(&stop)) {
            Ok(_) => {}
            Err(error) => return Err(MeetError::Signal(error)),
        }
    }
    let directory = match session::store(args.store.dir)
        .and_then(|store| session::create(&store, args.name.as_deref()))
    {
        Ok(directory) => directory,
        Err(error) => return Err(error),
    };
    let options = RecordOptions {
        directory: directory.clone(),
        mic: !args.no_mic,
        limit: args.limit,
    };

    let awake = keep_awake();
    eprintln!(
        "Recording to {} - press Ctrl-C to stop",
        directory.display()
    );
    let live = std::io::stderr().is_terminal();
    let result = meet_capture::record(&options, &stop, |status| {
        if live {
            show(status);
        }
    });
    if live {
        eprintln!();
    }
    if let Some(child) = awake {
        release(child);
    }

    let recording = match result {
        Ok(recording) => recording,
        Err(error) => {
            // Removes the directory only if it is empty.
            let _ = std::fs::remove_dir(&directory);
            return Err(MeetError::Capture(error));
        }
    };
    if let Some(failure) = &recording.failure {
        eprintln!("Recording ended early: {failure}");
    }
    if recording.system.is_none() && recording.mic.is_none() {
        let _ = std::fs::remove_dir(&directory);
        return Err(MeetError::NothingCaptured);
    }
    if options.mic && recording.mic.is_none() {
        eprintln!("The microphone delivered no audio");
    }
    eprintln!("Saved {}", timestamp(recording.elapsed.as_secs_f64()));
    println!("{}", directory.display());
    Ok(directory)
}

/// Redraws the status line. The levels show at a glance whether both sides are heard.
fn show(status: Status) {
    let mut line = format!(
        "\r\x1b[K{}  call {}",
        timestamp(status.elapsed.as_secs_f64()),
        meter(status.system_level)
    );
    if let Some(level) = status.mic_level {
        line.push_str(&format!("  mic {}", meter(level)));
    }
    let mut stderr = std::io::stderr().lock();
    // The display is a convenience; recording continues if the terminal is gone.
    let _ = stderr
        .write_all(line.as_bytes())
        .and_then(|()| stderr.flush());
}

/// Draws -60..0 dBFS as ten characters.
fn meter(level: f32) -> String {
    let filled =
        (((level.max(SILENCE_DBFS) - SILENCE_DBFS) / -SILENCE_DBFS) * 10.0).round() as usize;
    let filled = filled.min(10);
    format!("[{}{}]", "#".repeat(filled), "-".repeat(10 - filled))
}

/// Keeps the Mac and its display awake, because display sleep interrupts ScreenCaptureKit.
/// `-w` ties the helper to this process, so it cannot outlive a crash.
fn keep_awake() -> Option<Child> {
    let mut command = Command::new("/usr/bin/caffeinate");
    command
        .args(["-d", "-i", "-w", &std::process::id().to_string()])
        .stdin(Stdio::null());
    match command.spawn() {
        Ok(child) => Some(child),
        Err(error) => {
            warn!(error = %error, "Could not start caffeinate; the Mac may fall asleep");
            None
        }
    }
}

fn release(mut child: Child) {
    // Both fail only if the helper is already gone.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::meter;

    #[test]
    fn meter_covers_its_range() {
        assert_eq!(meter(f32::NEG_INFINITY), "[----------]");
        assert_eq!(meter(-30.0), "[#####-----]");
        assert_eq!(meter(0.0), "[##########]");
        assert_eq!(meter(6.0), "[##########]");
    }
}
