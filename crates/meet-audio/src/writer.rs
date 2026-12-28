//! Streaming WAV writer whose file stays playable if the process dies.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::AudioError;

/// Bytes before the first sample: RIFF header, `fmt ` chunk and `data` chunk header.
const HEADER_LEN: u64 = 44;
/// Largest sample payload whose RIFF size (payload + 36) still fits in 32 bits.
const MAX_DATA_BYTES: u64 = u32::MAX as u64 - 36;
/// Samples converted per write. A stack block avoids one allocation per audio callback.
const BLOCK: usize = 1024;

/// Appends 16-bit mono samples to a WAV file.
///
/// The header is rewritten every few seconds, so a crash or power loss costs at most the
/// audio since the last rewrite.
pub struct WavWriter {
    out: BufWriter<File>,
    path: PathBuf,
    sample_rate: u32,
    samples: u64,
    /// Sample count at which the header is next refreshed.
    next_sync: u64,
}

impl WavWriter {
    /// Creates (or truncates) `path`.
    pub fn create(path: &Path, sample_rate: u32) -> Result<Self, AudioError> {
        let file = match File::create(path) {
            Ok(file) => file,
            Err(source) => {
                return Err(AudioError::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        let mut writer = Self {
            out: BufWriter::with_capacity(256 * 1024, file),
            path: path.to_path_buf(),
            sample_rate,
            samples: 0,
            next_sync: sync_interval(sample_rate),
        };
        match writer.out.write_all(&header(sample_rate, 0)) {
            Ok(()) => Ok(writer),
            Err(source) => Err(writer.io(source)),
        }
    }

    /// Sample rate given at creation.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Samples written so far.
    pub fn len(&self) -> u64 {
        self.samples
    }

    /// Whether nothing has been written.
    pub fn is_empty(&self) -> bool {
        self.samples == 0
    }

    /// Appends samples.
    pub fn write(&mut self, samples: &[i16]) -> Result<(), AudioError> {
        match self.reserve(samples.len() as u64) {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
        let mut bytes = [0_u8; BLOCK * 2];
        for block in samples.chunks(BLOCK) {
            for (slot, sample) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(block) {
                slot.copy_from_slice(&sample.to_le_bytes());
            }
            match self.out.write_all(&bytes[..block.len() * 2]) {
                Ok(()) => self.samples += block.len() as u64,
                Err(source) => return Err(self.io(source)),
            }
        }
        self.sync_if_due()
    }

    /// Appends `count` zero samples.
    pub fn write_silence(&mut self, count: u64) -> Result<(), AudioError> {
        match self.reserve(count) {
            Ok(()) => {}
            Err(error) => return Err(error),
        }
        let zeros = [0_u8; BLOCK * 2];
        let mut left = count;
        while left > 0 {
            let now = left.min(BLOCK as u64);
            match self.out.write_all(&zeros[..now as usize * 2]) {
                Ok(()) => {
                    self.samples += now;
                    left -= now;
                }
                Err(source) => return Err(self.io(source)),
            }
        }
        self.sync_if_due()
    }

    /// Writes the final header and hands the data to the operating system.
    pub fn finish(mut self) -> Result<(), AudioError> {
        self.sync()
    }

    fn reserve(&self, extra: u64) -> Result<(), AudioError> {
        if (self.samples + extra) * 2 > MAX_DATA_BYTES {
            Err(AudioError::TooLarge {
                path: self.path.clone(),
            })
        } else {
            Ok(())
        }
    }

    fn sync_if_due(&mut self) -> Result<(), AudioError> {
        if self.samples < self.next_sync {
            return Ok(());
        }
        self.next_sync = self.samples + sync_interval(self.sample_rate);
        self.sync()
    }

    fn sync(&mut self) -> Result<(), AudioError> {
        // Seeking a BufWriter flushes it first, so the header never claims unwritten samples.
        let end = HEADER_LEN + self.samples * 2;
        let header = header(self.sample_rate, self.samples * 2);
        let result = match self.out.seek(SeekFrom::Start(0)) {
            Ok(_) => match self.out.write_all(&header) {
                Ok(()) => match self.out.seek(SeekFrom::Start(end)) {
                    Ok(_) => Ok(()),
                    Err(source) => Err(source),
                },
                Err(source) => Err(source),
            },
            Err(source) => Err(source),
        };
        match result {
            Ok(()) => Ok(()),
            Err(source) => Err(self.io(source)),
        }
    }

    fn io(&self, source: std::io::Error) -> AudioError {
        AudioError::Io {
            path: self.path.clone(),
            source,
        }
    }
}

/// Five seconds of audio between header rewrites.
fn sync_interval(sample_rate: u32) -> u64 {
    u64::from(sample_rate) * 5
}

/// Canonical 44-byte header. `reserve` keeps `data_bytes` within 32 bits.
fn header(sample_rate: u32, data_bytes: u64) -> [u8; HEADER_LEN as usize] {
    let data = data_bytes as u32;
    let mut out = [0_u8; HEADER_LEN as usize];
    out[0..4].copy_from_slice(b"RIFF");
    out[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    out[8..16].copy_from_slice(b"WAVEfmt ");
    out[16..20].copy_from_slice(&16_u32.to_le_bytes());
    out[20..22].copy_from_slice(&1_u16.to_le_bytes()); // PCM
    out[22..24].copy_from_slice(&1_u16.to_le_bytes()); // mono
    out[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    out[28..32].copy_from_slice(&(sample_rate * 2).to_le_bytes());
    out[32..34].copy_from_slice(&2_u16.to_le_bytes());
    out[34..36].copy_from_slice(&16_u16.to_le_bytes());
    out[36..40].copy_from_slice(b"data");
    out[40..44].copy_from_slice(&data.to_le_bytes());
    out
}
