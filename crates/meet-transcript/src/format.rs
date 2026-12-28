//! Time formatting.

/// Formats seconds as `mm:ss`, or `h:mm:ss` from one hour on.
pub fn timestamp(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::timestamp;

    #[test]
    fn adds_hours_only_when_needed() {
        assert_eq!(timestamp(0.9), "00:00");
        assert_eq!(timestamp(3599.0), "59:59");
        assert_eq!(timestamp(3661.0), "1:01:01");
        assert_eq!(timestamp(-1.0), "00:00");
    }
}
