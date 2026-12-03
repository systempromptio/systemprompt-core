//! Self-update error taxonomy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("this platform has no published build")]
    UnsupportedPlatform,
    #[error("the release channel {name:?} is not a valid channel name")]
    InvalidChannel { name: String },
    #[error("the feed advertised an unparseable version {version:?}: {source}")]
    BadRemoteVersion {
        version: String,
        source: semver::Error,
    },
    #[error("this build carries an unparseable version {version:?}: {source}")]
    BadLocalVersion {
        version: String,
        source: semver::Error,
    },
    #[error("the instance states an unparseable version floor {version:?}: {source}")]
    BadFloorVersion {
        version: String,
        source: semver::Error,
    },
    #[error("update check failed: {0}")]
    Feed(#[source] Box<reqwest::Error>),
    #[error("the update feed answered status={status}")]
    FeedStatus { status: reqwest::StatusCode },
    #[error("the update feed answered with an unreadable manifest: {0}")]
    FeedDecode(#[source] Box<reqwest::Error>),
    #[error("download failed: {0}")]
    Download(#[source] Box<reqwest::Error>),
    #[error("the update server refused the download: status={status}")]
    DownloadStatus { status: reqwest::StatusCode },
    #[error("the download was cancelled")]
    Cancelled,
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("size mismatch: expected {expected} bytes, got {actual}")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("could not resolve the update download directory")]
    NoUpdateDir,
    #[error("{path} is not writable; {hint}")]
    NotWritable { path: PathBuf, hint: String },
    #[error("could not locate the running {what}: {detail}")]
    LocateInstall { what: &'static str, detail: String },
    #[error("could not locate the running executable: {0}")]
    LocateExe(#[source] std::io::Error),
    #[error("{stage} failed: could not run {tool}: {source}")]
    Tool {
        stage: &'static str,
        tool: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "{failure}; rollback cannot remove {}: {source}; previous app remains at {}",
        target.display(),
        backup.display()
    )]
    RollbackRemove {
        failure: Box<Self>,
        target: PathBuf,
        backup: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{failure}; rollback failed: {source}; previous app remains at {}", backup.display())]
    RollbackRestore {
        failure: Box<Self>,
        backup: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("signature verification failed: {detail}")]
    Signature { detail: String },
    #[error("unpacking the download failed: {detail}")]
    Unpack { detail: String },
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("relaunch failed: {0}")]
    Relaunch(#[source] std::io::Error),
    #[error("could not start the installer {}: {source}", path.display())]
    Installer {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("this install updates through its installer, not by replacing its files")]
    InstallerOnly,
    #[error(
        "could not replace the program file in {}; quit the app and run the installer again",
        dir.display()
    )]
    ReplaceBlocked {
        dir: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl UpdateError {
    #[must_use]
    pub fn user_message(&self, app: &str) -> String {
        match self {
            Self::Feed(_) | Self::FeedStatus { .. } | Self::FeedDecode(_) => {
                "The update server could not be reached. Check your connection and try again."
                    .to_owned()
            },
            Self::Download(_) | Self::DownloadStatus { .. } => {
                "The update could not be downloaded. Check your connection and try again."
                    .to_owned()
            },
            Self::Cancelled => "The update was cancelled.".to_owned(),
            Self::ChecksumMismatch { .. }
            | Self::SizeMismatch { .. }
            | Self::Signature { .. }
            | Self::Unpack { .. } => {
                "The downloaded update failed verification and was not installed. Try again later."
                    .to_owned()
            },
            Self::NotWritable { path, hint } => {
                format!("{app} cannot update itself at {}; {hint}.", path.display())
            },
            Self::ReplaceBlocked { dir, .. } => format!(
                "{app} could not replace its program file in {}; quit {app} and run the \
                 installer again",
                dir.display()
            ),
            Self::RollbackRemove { backup, .. } | Self::RollbackRestore { backup, .. } => format!(
                "The update could not be installed and the previous version could not be put \
                 back automatically. Quit {app} and run the installer again; the previous \
                 version is at {}.",
                backup.display()
            ),
            Self::Io { path, .. } => format!(
                "The update could not be written at {}. Check free disk space and permissions, \
                 then try again.",
                path.parent().unwrap_or(path).display()
            ),
            Self::Relaunch(_) => format!(
                "The update is installed but {app} could not start it. Quit {app} and open it \
                 again."
            ),
            Self::Installer { .. } => format!(
                "The {app} installer could not be started. Download the latest version from \
                 your administrator and run the installer."
            ),
            Self::UnsupportedPlatform
            | Self::InvalidChannel { .. }
            | Self::BadRemoteVersion { .. }
            | Self::BadLocalVersion { .. }
            | Self::BadFloorVersion { .. }
            | Self::NoUpdateDir
            | Self::LocateInstall { .. }
            | Self::LocateExe(_)
            | Self::Tool { .. }
            | Self::InstallerOnly => format!(
                "{app} could not update itself. Download the latest version from your \
                 administrator and run the installer."
            ),
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
