//! Why a desktop update was not staged or installed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_models::devices::DevicePlatform;

use crate::client::ClientError;

/// Every way reading, staging or installing a desktop update fails.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("there is no desktop app for platform {platform}")]
    NoDesktopApp { platform: DevicePlatform },
    #[error(transparent)]
    Instance(#[from] ClientError),
    #[error("the download answered status {status}")]
    DownloadStatus { status: u16 },
    #[error("the download is larger than the {expected} bytes offered")]
    TooLarge { expected: u64 },
    #[error("the download's SHA-256 is {actual}, not the offered {expected}")]
    DigestMismatch { expected: String, actual: String },
    #[error("the offered version {version:?} cannot name a file")]
    UnsafeVersion { version: String },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("installing an update is not supported on {platform}")]
    Unsupported { platform: DevicePlatform },
}

impl UpdateError {
    pub(crate) fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}
