//! Naming and finding recordings on disk.

use std::path::{Path, PathBuf};

use time::OffsetDateTime;
use time::macros::format_description;

use crate::error::MeetError;

/// System audio file inside a recording.
pub const SYSTEM: &str = "system.wav";
/// Microphone file inside a recording.
pub const MIC: &str = "mic.wav";
/// Transcript file inside a recording.
pub const TRANSCRIPT: &str = "transcript.md";

/// Resolves the directory that holds all recordings.
pub fn store(dir: Option<PathBuf>) -> Result<PathBuf, MeetError> {
    match (dir, std::env::home_dir()) {
        (Some(dir), _) => Ok(dir),
        (None, Some(home)) => Ok(home.join("Meetings")),
        (None, None) => Err(MeetError::NoHome),
    }
}

/// Creates a directory for a new recording, named by local time so that names sort.
pub fn create(store: &Path, name: Option<&str>) -> Result<PathBuf, MeetError> {
    let now = match OffsetDateTime::now_local() {
        Ok(now) => now,
        Err(_) => OffsetDateTime::now_utc(),
    };
    let stamp = match now.format(format_description!(
        "[year]-[month]-[day]_[hour][minute][second]"
    )) {
        Ok(stamp) => stamp,
        Err(_) => now.unix_timestamp().to_string(),
    };
    let directory = match name.map(slug).filter(|slug| !slug.is_empty()) {
        Some(slug) => store.join(format!("{stamp}_{slug}")),
        None => store.join(stamp),
    };
    match std::fs::create_dir_all(&directory) {
        Ok(()) => Ok(directory),
        Err(source) => Err(MeetError::Io {
            path: directory,
            source,
        }),
    }
}

/// Finds the newest recording.
pub fn latest(store: &Path) -> Result<PathBuf, MeetError> {
    let entries = match std::fs::read_dir(store) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(MeetError::NoRecordings(store.to_path_buf()));
        }
        Err(source) => {
            return Err(MeetError::Io {
                path: store.to_path_buf(),
                source,
            });
        }
    };
    let newest = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join(SYSTEM).is_file() || path.join(MIC).is_file())
        .max();
    match newest {
        Some(path) => Ok(path),
        None => Err(MeetError::NoRecordings(store.to_path_buf())),
    }
}

/// Makes a name safe as part of a directory name, in any script.
fn slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars().take(60) {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::{SYSTEM, create, latest, slug};

    #[test]
    fn slugs_are_safe_path_parts() {
        assert_eq!(slug("Q3 / Planning: Infra!"), "q3-planning-infra");
        assert_eq!(slug("../../etc"), "etc");
        assert_eq!(slug("주간 회의"), "주간-회의");
        assert_eq!(slug("///"), "");
    }

    #[test]
    fn finds_the_newest_recording() -> Result<(), Box<dyn std::error::Error>> {
        let store = tempfile::tempdir()?;
        assert!(latest(store.path()).is_err());
        for name in ["2026-01-02_090000", "2026-01-10_080000"] {
            std::fs::create_dir(store.path().join(name))?;
            std::fs::write(store.path().join(name).join(SYSTEM), "")?;
        }
        create(store.path(), Some("empty"))?;
        assert!(latest(store.path())?.ends_with("2026-01-10_080000"));
        Ok(())
    }
}
