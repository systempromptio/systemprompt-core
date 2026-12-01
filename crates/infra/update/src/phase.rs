//! Every phase an update affordance can show, and how a check result or a
//! download report moves it. A user interface renders this value; the
//! transitions are here so every product moves through them the same way.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::bridge::gateway::ReleaseManifest;

use crate::progress::DownloadProgress;
use crate::status::UpdateStatus;

/// What an update affordance shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "phase", rename_all = "kebab-case")]
pub enum UpdatePhase {
    #[default]
    Unknown,
    Disabled,
    Checking,
    UpToDate {
        version: String,
    },
    Available {
        version: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes_url: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    Downloading {
        version: String,
        received: u64,
        total: u64,
    },
    Installing {
        version: String,
    },
    Ready {
        version: String,
    },
    Failed {
        message: String,
    },
}

impl UpdatePhase {
    #[must_use]
    pub fn checked(status: &UpdateStatus, manifest: &ReleaseManifest) -> Self {
        match status {
            UpdateStatus::Current { version } => Self::UpToDate {
                version: version.clone(),
            },
            UpdateStatus::Available { version, notes_url } => Self::Available {
                version: version.clone(),
                notes_url: notes_url.clone(),
                notes: manifest.notes.clone(),
            },
            UpdateStatus::Staged { version } => Self::Ready {
                version: version.clone(),
            },
        }
    }

    #[must_use]
    pub fn downloading(version: &str, progress: DownloadProgress) -> Self {
        Self::Downloading {
            version: version.to_owned(),
            received: progress.received,
            total: progress.total,
        }
    }

    #[must_use]
    pub fn after_check(&self, checked: Self) -> Self {
        match (self, checked) {
            (Self::Disabled | Self::Downloading { .. } | Self::Installing { .. }, _)
            | (Self::Ready { .. }, Self::Failed { .. } | Self::Unknown) => self.clone(),
            (_, checked) => checked,
        }
    }

    #[must_use]
    pub fn percent(&self) -> Option<u8> {
        match self {
            Self::Downloading {
                received, total, ..
            } => Some(
                DownloadProgress {
                    received: *received,
                    total: *total,
                }
                .percent(),
            ),
            _ => None,
        }
    }

    #[must_use]
    pub const fn can_check(&self) -> bool {
        !matches!(
            self,
            Self::Disabled | Self::Checking | Self::Downloading { .. } | Self::Installing { .. }
        )
    }

    #[must_use]
    pub const fn can_install(&self) -> bool {
        matches!(self, Self::Available { .. })
    }

    #[must_use]
    pub const fn can_restart(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    #[must_use]
    pub const fn in_progress(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Installing { .. }
        )
    }

    #[must_use]
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::UpToDate { version }
            | Self::Available { version, .. }
            | Self::Downloading { version, .. }
            | Self::Installing { version }
            | Self::Ready { version } => Some(version),
            Self::Unknown | Self::Disabled | Self::Checking | Self::Failed { .. } => None,
        }
    }
}
