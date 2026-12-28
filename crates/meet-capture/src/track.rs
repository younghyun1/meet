//! One recorded track, kept aligned with the recording's clock.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use meet_audio::{AudioError, WavWriter, resample_linear};

/// Timing error tolerated before the track is corrected, as a fraction of a second.
/// Timestamps jitter by a few milliseconds; correcting that would add clicks.
const TOLERANCE_DIVISOR: i64 = 20;

/// Writes one source to disk.
///
/// Buffers are placed by timestamp. Gaps, such as while the stream restarts or a device
/// changes, become silence, so both tracks stay aligned however long the call lasts.
pub struct Track {
    path: PathBuf,
    /// Host time at which the recording began.
    epoch: f64,
    /// Created on the first buffer, which reveals the rate.
    writer: Mutex<Option<WavWriter>>,
    /// Loudest absolute sample since last read, for the level display.
    peak: AtomicU32,
}

impl Track {
    /// Prepares a track. Nothing is created on disk until audio arrives.
    pub fn new(path: PathBuf, epoch: f64) -> Self {
        Self {
            path,
            epoch,
            writer: Mutex::new(None),
            peak: AtomicU32::new(0),
        }
    }

    /// Adds samples captured at host time `time`.
    pub fn push(&self, time: f64, rate: u32, samples: &[i16]) -> Result<(), AudioError> {
        let peak = samples
            .iter()
            .map(|s| u32::from(s.unsigned_abs()))
            .max()
            .unwrap_or(0);
        self.peak.fetch_max(peak, Ordering::Relaxed);

        let mut guard = self.lock();
        let writer = match &mut *guard {
            Some(writer) => writer,
            empty => match WavWriter::create(&self.path, rate) {
                Ok(writer) => empty.insert(writer),
                Err(error) => return Err(error),
            },
        };
        if writer.sample_rate() == rate {
            place(writer, time - self.epoch, samples)
        } else {
            let samples = resample_linear(samples, rate, writer.sample_rate());
            place(writer, time - self.epoch, &samples)
        }
    }

    /// Loudest sample since the previous call, in -infinity..=0 dBFS.
    pub fn take_level(&self) -> f32 {
        20.0 * (self.peak.swap(0, Ordering::Relaxed) as f32 / 32_768.0).log10()
    }

    /// Pads the track to `time` and closes it. Returns the file, if any audio arrived.
    pub fn finish(&self, time: f64) -> Result<Option<&Path>, AudioError> {
        let mut writer = match self.lock().take() {
            Some(writer) => writer,
            None => return Ok(None),
        };
        match place(&mut writer, time - self.epoch, &[]) {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
        match writer.finish() {
            Ok(()) => Ok(Some(&self.path)),
            Err(error) => Err(error),
        }
    }

    /// A panic elsewhere leaves the writer usable, so poisoning is ignored.
    fn lock(&self) -> MutexGuard<'_, Option<WavWriter>> {
        match self.writer.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Writes `samples` so that the first lands at `offset` seconds.
fn place(writer: &mut WavWriter, offset: f64, samples: &[i16]) -> Result<(), AudioError> {
    let rate = writer.sample_rate();
    let error = (offset * f64::from(rate)) as i64 - writer.len() as i64;
    let tolerance = i64::from(rate) / TOLERANCE_DIVISOR;
    if error > tolerance {
        match writer.write_silence(error as u64) {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
    }
    // Audio older than what is already written would shift everything after it.
    let skip = if error < -tolerance {
        (-error) as usize
    } else {
        0
    };
    match samples.get(skip..) {
        Some(rest) => writer.write(rest),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use meet_audio::read_wav;

    use super::Track;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn fills_gaps_and_pads_the_end() -> TestResult {
        let dir = tempfile::tempdir()?;
        let track = Track::new(dir.path().join("t.wav"), 100.0);
        track.push(100.5, 1000, &[1; 100])?;
        track.push(100.61, 1000, &[2; 100])?; // 10 ms late: jitter, not a gap
        track.push(101.0, 1000, &[3; 100])?;
        assert!(track.finish(102.0)?.is_some());
        let samples = read_wav(&dir.path().join("t.wav"))?.samples;
        assert_eq!(samples.len(), 2000);
        assert_eq!((samples[499], samples[500], samples[600]), (0, 1, 2));
        assert_eq!((samples[999], samples[1000], samples[1100]), (0, 3, 0));
        Ok(())
    }

    #[test]
    fn drops_audio_that_was_already_covered() -> TestResult {
        let dir = tempfile::tempdir()?;
        let track = Track::new(dir.path().join("t.wav"), 0.0);
        track.push(0.0, 1000, &[1; 1000])?;
        track.push(0.5, 1000, &[2; 600])?;
        track.push(0.0, 1000, &[3; 10])?;
        track.finish(0.0)?;
        let samples = read_wav(&dir.path().join("t.wav"))?.samples;
        assert_eq!((samples.len(), samples[999], samples[1000]), (1100, 1, 2));
        Ok(())
    }

    #[test]
    fn survives_a_rate_change() -> TestResult {
        let dir = tempfile::tempdir()?;
        let track = Track::new(dir.path().join("t.wav"), 0.0);
        track.push(0.0, 48_000, &[1; 48_000])?;
        track.push(1.0, 24_000, &[2; 24_000])?;
        track.finish(2.0)?;
        assert_eq!(read_wav(&dir.path().join("t.wav"))?.samples.len(), 96_000);
        Ok(())
    }

    #[test]
    fn silent_source_leaves_no_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let track = Track::new(dir.path().join("t.wav"), 0.0);
        assert!(track.finish(5.0)?.is_none());
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
        Ok(())
    }
}
