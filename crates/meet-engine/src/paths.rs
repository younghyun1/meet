//! Where the engine and its models live.

use std::path::{Path, PathBuf};

use crate::EngineError;

/// Directory layout of an installation.
#[derive(Debug, Clone)]
pub struct Installation {
    root: PathBuf,
}

impl Installation {
    /// Uses `$XDG_DATA_HOME/meet`, or `~/.local/share/meet`.
    pub fn locate() -> Result<Self, EngineError> {
        if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            return Ok(Self {
                root: Path::new(&data).join("meet"),
            });
        }
        match std::env::home_dir() {
            Some(home) => Ok(Self {
                root: home.join(".local/share/meet"),
            }),
            None => Err(EngineError::NoHome),
        }
    }

    /// Directory holding everything below.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Checkout of the engine's source.
    pub fn engine_source(&self) -> PathBuf {
        self.root.join("FluidAudio")
    }

    /// Path of the engine executable, whether or not it exists yet.
    pub fn engine_path(&self) -> PathBuf {
        self.engine_source().join(".build/release/fluidaudiocli")
    }

    /// Directory of the Cohere model.
    pub fn cohere_model(&self) -> PathBuf {
        self.root.join("models/cohere-transcribe-2.0")
    }

    /// Path of the engine executable, or an error telling the user to install it.
    pub fn engine(&self) -> Result<PathBuf, EngineError> {
        existing(self.engine_path())
    }

    /// Directory of the Cohere model, or an error telling the user to install it.
    pub fn installed_cohere_model(&self) -> Result<PathBuf, EngineError> {
        existing(self.cohere_model())
    }
}

fn existing(path: PathBuf) -> Result<PathBuf, EngineError> {
    if path.exists() {
        Ok(path)
    } else {
        Err(EngineError::NotInstalled(path))
    }
}
