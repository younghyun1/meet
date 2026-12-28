//! Rate conversion for the rare case of a device changing mid-recording.

/// Converts `input` from `from` Hz to `to` Hz by linear interpolation.
///
/// Used only when a microphone is swapped during a call and the new one runs at another
/// rate; the file keeps its original rate. Interpolation is adequate for speech and keeps
/// no state between blocks. Ordinary conversion is left to `afconvert`.
pub fn resample_linear(input: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || from == 0 || input.is_empty() {
        return input.to_vec();
    }
    let count = (input.len() as u64 * u64::from(to) / u64::from(from)) as usize;
    let step = f64::from(from) / f64::from(to);
    let last = input.len() - 1;
    (0..count)
        .map(|n| {
            let position = n as f64 * step;
            let left = (position as usize).min(last);
            let right = (left + 1).min(last);
            let (a, b) = (f64::from(input[left]), f64::from(input[right]));
            (a + (b - a) * (position - left as f64)) as i16
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::resample_linear;

    #[test]
    fn changes_length_by_the_rate_ratio() {
        assert_eq!(resample_linear(&[5; 240], 24_000, 48_000), vec![5; 480]);
        assert_eq!(resample_linear(&[5; 480], 48_000, 16_000), vec![5; 160]);
    }

    #[test]
    fn interpolates_and_handles_empty_input() {
        assert_eq!(resample_linear(&[0, 100], 1, 2), vec![0, 50, 100, 100]);
        assert!(resample_linear(&[], 1, 2).is_empty());
    }
}
