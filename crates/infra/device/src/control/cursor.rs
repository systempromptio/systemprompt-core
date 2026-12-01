//! [`ControlCursor`]: the last control command this device applied, kept in
//! one file so a restart reads the queue after it.
//!
//! The file holds the cursor as decimal text. It is written to a staging
//! file and renamed over the old one, so a crash leaves either cursor whole.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use tokio::fs;

const STAGING_SUFFIX: &str = ".staging";

/// The cursor file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ControlCursorError {
    #[error("the control cursor {} could not be read or written: {source}", .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the control cursor {} does not hold a number", .path.display())]
    Corrupt { path: PathBuf },
}

#[derive(Debug, Clone)]
pub struct ControlCursor {
    path: PathBuf,
}

impl ControlCursor {
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn load(&self) -> Result<Option<u64>, ControlCursorError> {
        let raw = match fs::read_to_string(&self.path).await {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(self.io(source)),
        };
        raw.trim()
            .parse::<u64>()
            .map(Some)
            .map_err(|_not_a_number| ControlCursorError::Corrupt {
                path: self.path.clone(),
            })
    }

    pub async fn store(&self, applied: u64) -> Result<(), ControlCursorError> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)
                .await
                .map_err(|source| self.io(source))?;
        }
        let mut staging = self.path.clone().into_os_string();
        staging.push(STAGING_SUFFIX);
        let staging = PathBuf::from(staging);
        fs::write(&staging, applied.to_string())
            .await
            .map_err(|source| self.io(source))?;
        fs::rename(&staging, &self.path)
            .await
            .map_err(|source| self.io(source))
    }

    fn io(&self, source: std::io::Error) -> ControlCursorError {
        ControlCursorError::Io {
            path: self.path.clone(),
            source,
        }
    }
}
