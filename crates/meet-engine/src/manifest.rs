//! Pinned model files.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::EngineError;

/// The Cohere model files this version was tested with.
const COHERE: &str = include_str!("../models/cohere-transcribe-2.0.json");

/// Files of one model at a fixed revision.
#[derive(Debug, Deserialize)]
pub struct Manifest {
    repository: String,
    revision: String,
    folder: String,
    /// Files to download.
    pub files: Vec<ModelFile>,
}

/// One file.
#[derive(Debug, Deserialize)]
pub struct ModelFile {
    /// Path inside the model directory.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    sha256: String,
}

impl Manifest {
    /// Parses the embedded list.
    pub fn cohere() -> Result<Self, EngineError> {
        match serde_json::from_str(COHERE) {
            Ok(manifest) => Ok(manifest),
            Err(error) => Err(EngineError::Manifest(error)),
        }
    }

    /// Download address of a file.
    pub fn url(&self, file: &ModelFile) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}/{}",
            self.repository, self.revision, self.folder, file.path
        )
    }
}

impl ModelFile {
    /// Hashes `path` and compares it with the pinned checksum.
    pub fn verify(&self, path: &Path) -> Result<(), EngineError> {
        match sha256(path) {
            Ok(found) if found == self.sha256 => Ok(()),
            Ok(_) => Err(EngineError::Checksum {
                path: path.to_path_buf(),
            }),
            Err(source) => Err(EngineError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) => return Err(error),
    };
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => hasher.update(&buffer[..count]),
            Err(error) => return Err(error),
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{Manifest, sha256};

    #[test]
    fn embedded_manifest_is_complete() -> Result<(), crate::EngineError> {
        let manifest = Manifest::cohere()?;
        assert!(
            manifest
                .files
                .iter()
                .all(|f| f.sha256.len() == 64 && f.size > 0)
        );
        for part in [
            "encoder_v3",
            "decoder_cache_external_v5",
            "cross_kv",
            "alignment_head",
        ] {
            let weights = format!("cohere_{part}.mlmodelc/weights/weight.bin");
            assert!(
                manifest.files.iter().any(|f| f.path == weights),
                "{weights}"
            );
        }
        assert!(
            manifest
                .url(&manifest.files[0])
                .contains(&manifest.revision)
        );
        Ok(())
    }

    #[test]
    fn hashes_a_file() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("abc");
        std::fs::write(&path, "abc")?;
        assert_eq!(
            sha256(&path)?,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        Ok(())
    }
}
