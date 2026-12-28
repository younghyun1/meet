//! Conversion of Core Audio buffers to 16-bit mono.

/// Encoding of one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// 32-bit float in -1..=1.
    Float32,
    /// 16-bit signed integer.
    Int16,
    /// 32-bit signed integer.
    Int32,
}

impl Encoding {
    fn width(self) -> usize {
        match self {
            Self::Float32 | Self::Int32 => 4,
            Self::Int16 => 2,
        }
    }

    /// Decodes one native-endian sample to -1..=1.
    fn decode(self, bytes: &[u8]) -> f32 {
        match (self, bytes) {
            (Self::Float32, &[a, b, c, d]) => f32::from_ne_bytes([a, b, c, d]),
            (Self::Int32, &[a, b, c, d]) => {
                i32::from_ne_bytes([a, b, c, d]) as f32 / 2_147_483_648.0
            }
            (Self::Int16, &[a, b]) => f32::from(i16::from_ne_bytes([a, b])) / 32_768.0,
            _ => 0.0,
        }
    }
}

/// Averages all channels into `out`, replacing its contents.
///
/// Each buffer holds `channels` interleaved channels. Planar audio arrives as several
/// buffers of one channel each. `out` is reused between calls to avoid allocating in the
/// audio path.
pub fn mix_to_mono(encoding: Encoding, buffers: &[(&[u8], usize)], out: &mut Vec<i16>) {
    out.clear();
    let width = encoding.width();
    let frames = buffers
        .iter()
        .map(|(data, channels)| data.len() / (width * (*channels).max(1)))
        .min();
    let total: usize = buffers.iter().map(|(_, channels)| (*channels).max(1)).sum();
    let Some(frames) = frames else {
        return;
    };
    // System audio is requested as one float channel, so this is the path nearly always taken.
    if let (Encoding::Float32, &[(data, 1)]) = (encoding, buffers) {
        out.extend(
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| quantize(f32::from_ne_bytes(*bytes))),
        );
        return;
    }
    let scale = 1.0 / total as f32;
    out.extend((0..frames).map(|frame| {
        let mut sum = 0.0;
        for (data, channels) in buffers {
            let stride = width * (*channels).max(1);
            if let Some(samples) = data.get(frame * stride..(frame + 1) * stride) {
                sum += samples
                    .chunks_exact(width)
                    .map(|bytes| encoding.decode(bytes))
                    .sum::<f32>();
            }
        }
        quantize(sum * scale)
    }));
}

/// Float-to-integer `as` saturates and maps NaN to zero, so no clamp is needed.
fn quantize(sample: f32) -> i16 {
    (sample * 32_767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::{Encoding, mix_to_mono};

    fn floats(samples: &[f32]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_ne_bytes()).collect()
    }

    fn mix(encoding: Encoding, buffers: &[(&[u8], usize)]) -> Vec<i16> {
        let mut out = vec![9; 3];
        mix_to_mono(encoding, buffers, &mut out);
        out
    }

    #[test]
    fn saturates_out_of_range_input() {
        let data = floats(&[0.0, 1.0, -1.0, 7.0, -7.0, f32::NAN]);
        assert_eq!(
            mix(Encoding::Float32, &[(&data, 1)]),
            [0, 32_767, -32_767, 32_767, -32_768, 0]
        );
    }

    #[test]
    fn averages_interleaved_and_planar_channels() {
        let interleaved = floats(&[1.0, 0.0, 0.5, 0.5]);
        assert_eq!(
            mix(Encoding::Float32, &[(&interleaved, 2)]),
            [16_383, 16_383]
        );
        let (left, right) = (floats(&[1.0, 0.5]), floats(&[0.0, 0.5]));
        assert_eq!(
            mix(Encoding::Float32, &[(&left, 1), (&right, 1)]),
            [16_383, 16_383]
        );
    }

    #[test]
    fn decodes_integers_and_ignores_partial_frames() {
        let data: Vec<u8> = [16_384_i16, -16_384]
            .iter()
            .flat_map(|s| s.to_ne_bytes())
            .chain([1])
            .collect();
        assert_eq!(mix(Encoding::Int16, &[(&data, 1)]), [16_383, -16_383]);
        let data = (1_i32 << 30).to_ne_bytes();
        assert_eq!(mix(Encoding::Int32, &[(&data, 1)]), [16_383]);
        assert!(mix(Encoding::Int16, &[]).is_empty());
    }
}
