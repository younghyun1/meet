//! Runs a recording from start to finish.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use objc2_core_media::CMClock;
use tracing::warn;

use crate::stream::{Event, Stream, Tracks};
use crate::track::Track;
use crate::{CaptureError, permission};

/// How often the stop flag is checked and the status reported.
const TICK: Duration = Duration::from_millis(250);
/// Consecutive restarts attempted before giving up.
const MAX_RESTARTS: u32 = 10;
/// Pause between restarts, for a display or device change to settle.
const RESTART_DELAY: Duration = Duration::from_secs(1);
/// Uptime after which a stream counts as healthy again.
const HEALTHY: Duration = Duration::from_secs(60);

/// What to record.
#[derive(Debug, Clone)]
pub struct RecordOptions {
    /// Existing directory that receives `system.wav` and `mic.wav`.
    pub directory: PathBuf,
    /// Also record the microphone.
    pub mic: bool,
    /// Stop after this long.
    pub limit: Option<Duration>,
}

/// Progress of a running recording.
#[derive(Debug, Clone, Copy)]
pub struct Status {
    /// Time since the start.
    pub elapsed: Duration,
    /// Peak of system audio since the last status, in dBFS.
    pub system_level: f32,
    /// Peak of the microphone since the last status, in dBFS.
    pub mic_level: Option<f32>,
}

/// A finished recording.
#[derive(Debug)]
pub struct Recording {
    /// System audio, if any was delivered.
    pub system: Option<PathBuf>,
    /// Microphone audio, if any was delivered.
    pub mic: Option<PathBuf>,
    /// Length of the recording.
    pub elapsed: Duration,
    /// Set when recording ended because of a failure. The audio up to then is intact.
    pub failure: Option<CaptureError>,
}

/// Records until `stop` is set, the limit passes, or the user stops it from the menu bar.
///
/// The stream is restarted when macOS interrupts it, for instance when a monitor is
/// unplugged. The interruption becomes silence of the same length in the files.
pub fn record(
    options: &RecordOptions,
    stop: &AtomicBool,
    mut on_status: impl FnMut(Status),
) -> Result<Recording, CaptureError> {
    match permission::ensure(options.mic) {
        Ok(()) => {}
        Err(error) => return Err(error),
    }
    let epoch = host_time();
    let started = Instant::now();
    let track = |name: &str| Arc::new(Track::new(options.directory.join(name), epoch));
    let tracks = Tracks {
        system: track("system.wav"),
        mic: options.mic.then(|| track("mic.wav")),
    };
    let (sender, events) = mpsc::channel();

    // The first start is not retried: its failure is a setup problem to report at once.
    let mut stream = match Stream::start(tracks.clone(), sender.clone()) {
        Ok(stream) => Some(stream),
        Err(error) => return Err(error),
    };
    let mut stream_started = Instant::now();
    let mut restarts = 0;
    let mut failure = None;

    while !stop.load(Ordering::Relaxed)
        && options.limit.is_none_or(|limit| started.elapsed() < limit)
    {
        let reason = match events.recv_timeout(TICK) {
            Err(RecvTimeoutError::Timeout) => {
                on_status(Status {
                    elapsed: started.elapsed(),
                    system_level: tracks.system.take_level(),
                    mic_level: tracks.mic.as_ref().map(|mic| mic.take_level()),
                });
                continue;
            }
            // Unreachable while `sender` is alive.
            Err(RecvTimeoutError::Disconnected) | Ok(Event::UserStopped) => break,
            Ok(Event::Failed(error)) => {
                failure = Some(error);
                break;
            }
            Ok(Event::Interrupted(reason)) => reason,
        };
        if stream_started.elapsed() > HEALTHY {
            restarts = 0;
        }
        restarts += 1;
        warn!(reason, restarts, "Capture was interrupted; restarting");
        drop(stream.take());
        if restarts > MAX_RESTARTS {
            failure = Some(CaptureError::Framework(reason));
            break;
        }
        std::thread::sleep(RESTART_DELAY);
        stream_started = Instant::now();
        match Stream::start(tracks.clone(), sender.clone()) {
            Ok(restarted) => stream = Some(restarted),
            // Queued as another interruption, so it counts against the same limit.
            Err(error) => {
                let _ = sender.send(Event::Interrupted(error.to_string()));
            }
        }
    }

    // Stop callbacks before closing the files they write to.
    drop(stream);
    let elapsed = started.elapsed();
    let end = host_time();
    let mut finish = |track: &Track| match track.finish(end) {
        Ok(path) => path.map(PathBuf::from),
        Err(error) => {
            failure = Some(CaptureError::Audio(error));
            None
        }
    };
    let system = finish(&tracks.system);
    let mic = tracks.mic.as_deref().and_then(&mut finish);
    Ok(Recording {
        system,
        mic,
        elapsed,
        failure,
    })
}

/// Current time on the clock ScreenCaptureKit stamps audio with.
fn host_time() -> f64 {
    // SAFETY: the host clock always exists, and reading it has no preconditions.
    unsafe { CMClock::host_time_clock().time().seconds() }
}
