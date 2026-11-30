//! A whole phone script in one file, for a product outside the Rust test
//! process: everything the builder's phone methods take, as one serde type.
//!
//! The file is JSON. Every section is optional; the crate README gives one
//! complete example. The Android package names a file, read relative to
//! the script's own directory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::bridge::clients::DiscoveryClients;
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_models::documents::client::{DriveFolder, DrivePerson};
use systemprompt_models::notifications::Notification;
use systemprompt_models::sessions::{InstanceModePolicy, ScheduleSummary};

use crate::access::{AppearanceScript, RefusedPairingCode};
use crate::error::ScriptedInstanceError;
use crate::file;
use crate::mobile::{ApprovalScript, DocumentScript, SessionScript};

/// The Android package as a script names it: its version and the file
/// holding its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AndroidPackageFile {
    pub version: String,
    pub path: PathBuf,
}

/// Every phone fixture of one instance. `clients` is the discovery
/// document's section, the attachment limits included.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneScript {
    #[serde(default)]
    pub sessions: Vec<SessionScript>,
    #[serde(default)]
    pub approvals: Vec<ApprovalScript>,
    #[serde(default)]
    pub schedules: Vec<ScheduleSummary>,
    #[serde(default)]
    pub agents: Vec<AgentCard>,
    #[serde(default)]
    pub notifications: Vec<Notification>,
    #[serde(default)]
    pub documents: Vec<DocumentScript>,
    #[serde(default)]
    pub document_folders: Vec<DriveFolder>,
    #[serde(default)]
    pub people: Vec<DrivePerson>,
    #[serde(default)]
    pub refuse_mark_read: bool,
    #[serde(default)]
    pub refuse_push_registration: bool,
    #[serde(default)]
    pub pairing_codes: Vec<String>,
    #[serde(default)]
    pub refused_pairing_codes: Vec<RefusedPairingCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refuse_credential_after_mints: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<AppearanceScript>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_delay_ms: Option<u64>,
    #[serde(default)]
    pub clients: DiscoveryClients,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_policy: Option<PhoneMemberPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_policy: Option<InstanceModePolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android_package: Option<AndroidPackageFile>,
}

impl PhoneScript {
    /// Reads a script, resolving the Android package's path against the
    /// script's directory.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, ScriptedInstanceError> {
        let path = path.as_ref();
        let mut script: Self = file::read_json(path)?;
        if let (Some(package), Some(dir)) = (script.android_package.as_mut(), path.parent()) {
            package.path = dir.join(&package.path);
        }
        Ok(script)
    }

    pub fn from_json(json: &str) -> Result<Self, ScriptedInstanceError> {
        file::parse_json(json)
    }
}
