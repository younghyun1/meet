//! WAV reader for the 16-bit mono files used between pipeline stages.

use std::path::Path;

use crate::AudioError;

/// Decoded file contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WavAudio {
    /// Samples per second.
    pub sample_rate: u32,
    /// Mono samples.
    pub samples: Vec<i16>,
}

/// Reads a 16-bit mono PCM WAV file.
pub fn read_wav(path: &Path) -> Result<WavAudio, AudioError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(source) => {
            return Err(AudioError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    match parse(&bytes) {
        Ok(audio) => Ok(audio),
        Err(reason) => Err(AudioError::Format {
            path: path.to_path_buf(),
            reason,
        }),
    }
}

/// Walks the chunk list, since `afconvert` puts a filler chunk before `data`.
fn parse(bytes: &[u8]) -> Result<WavAudio, &'static str> {
    if bytes.get(0..4) != Some(b"RIFF".as_slice()) || bytes.get(8..12) != Some(b"WAVE".as_slice()) {
        return Err("missing RIFF/WAVE header");
    }
    let mut at = 12_usize;
    let mut sample_rate = None;
    while let (Some(id), Some(size)) = (bytes.get(at..at + 4), u32_at(bytes, at + 4)) {
        let body = at + 8;
        if id == b"fmt " {
            match (
                u16_at(bytes, body + 2),
                u32_at(bytes, body + 4),
                u16_at(bytes, body + 14),
            ) {
                (Some(1), Some(rate), Some(16)) if rate > 0 => sample_rate = Some(rate),
                _ => return Err("expected one channel of 16-bit samples"),
            }
        } else if id == b"data" {
            let Some(sample_rate) = sample_rate else {
                return Err("data chunk before fmt chunk");
            };
            // A recording cut short can claim more data than the file holds; keep what is there.
            let end = body.saturating_add(size as usize).min(bytes.len());
            let samples = bytes[body..end]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes(*pair))
                .collect();
            return Ok(WavAudio {
                sample_rate,
                samples,
            });
        }
        // Chunks are padded to an even length.
        at = body
            .saturating_add(size as usize)
            .saturating_add(size as usize & 1);
    }
    Err("no data chunk")
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    match bytes.get(at..at + 2) {
        Some(&[a, b]) => Some(u16::from_le_bytes([a, b])),
        _ => None,
    }
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    match bytes.get(at..at.checked_add(4)?) {
        Some(&[a, b, c, d]) => Some(u32::from_le_bytes([a, b, c, d])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, read_wav};
    use crate::{AudioError, WavWriter};

    #[test]
    fn round_trips_samples_and_silence() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.wav");
        let mut writer = WavWriter::create(&path, 16_000)?;
        let tone: Vec<i16> = (0..3000).map(|n| n as i16 - 1500).collect();
        writer.write(&tone)?;
        writer.write_silence(2000)?;
        writer.write(&[i16::MIN, i16::MAX])?;
        assert_eq!(writer.len(), 5002);
        writer.finish()?;

        let audio = read_wav(&path)?;
        assert_eq!(audio.sample_rate, 16_000);
        assert_eq!(audio.samples[..3000], tone);
        assert!(audio.samples[3000..5000].iter().all(|s| *s == 0));
        assert_eq!(audio.samples[5000..], [i16::MIN, i16::MAX]);
        Ok(())
    }

    #[test]
    fn unfinished_recording_is_readable() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.wav");
        let mut writer = WavWriter::create(&path, 100)?;
        writer.write(&[7; 600])?;
        // Skips every destructor, as a crash would.
        std::mem::forget(writer);
        assert_eq!(read_wav(&path)?.samples.len(), 600);
        Ok(())
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(parse(b"").is_err());
        assert!(parse(b"RIFF\0\0\0\0WAVE").is_err());
        assert!(parse(b"RIFF\0\0\0\0WAVEdata\xff\xff\xff\xff").is_err());
    }

    #[test]
    fn refuses_to_outgrow_the_format() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let mut writer = WavWriter::create(&dir.path().join("a.wav"), 48_000)?;
        let result = writer.write_silence(u64::from(u32::MAX));
        assert!(matches!(result, Err(AudioError::TooLarge { .. })));
        assert!(writer.is_empty());
        Ok(())
    }
}
