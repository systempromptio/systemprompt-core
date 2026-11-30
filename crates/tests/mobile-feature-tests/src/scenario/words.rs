//! The small closed vocabularies a scenario file names states by, each
//! matched against the binding type it stands for.

use serde::Deserialize;
use systemprompt_harness::client::approvals::Recording;
use systemprompt_harness::client::inbox::Destination;
use systemprompt_identifiers::{CallId, ContextId, DocumentId};
use systemprompt_mobile::{
    AttachmentProgress, ChatSendFault, Feature, KeyTrust, SignInFault, SignInPath, SignInStep,
    SignOutReason, StreamPhase, SyncState, SyncStop,
};
use systemprompt_scripted_instance::Route;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FeatureWord {
    Chat,
    Runs,
    Approvals,
    Inbox,
    Documents,
    Preferences,
}

impl FeatureWord {
    pub(crate) const fn feature(self) -> Feature {
        match self {
            Self::Chat => Feature::Chat,
            Self::Runs => Feature::Runs,
            Self::Approvals => Feature::Approvals,
            Self::Inbox => Feature::Inbox,
            Self::Documents => Feature::Documents,
            Self::Preferences => Feature::Preferences,
        }
    }
}

/// A managed configuration: the scripted instance as the default instance,
/// its own manifest key pinned when `pin_instance_key`, and whether other
/// instances are allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManagedWord {
    #[serde(default)]
    pub(crate) pin_instance_key: bool,
    pub(crate) other_instances_allowed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PathWord {
    Browser,
    Passkey,
    PairingCode,
}

impl PathWord {
    pub(crate) const fn path(self) -> SignInPath {
        match self {
            Self::Browser => SignInPath::Browser,
            Self::Passkey => SignInPath::Passkey,
            Self::PairingCode => SignInPath::PairingCode,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StepWord {
    EnterAddress,
    BelowMinimumVersion,
    Options,
    Pairing,
    SignedIn,
}

impl StepWord {
    pub(crate) const fn holds(self, step: &SignInStep) -> bool {
        matches!(
            (self, step),
            (Self::EnterAddress, SignInStep::EnterAddress)
                | (
                    Self::BelowMinimumVersion,
                    SignInStep::BelowMinimumVersion { .. }
                )
                | (Self::Options, SignInStep::Options { .. })
                | (Self::Pairing, SignInStep::Pairing)
                | (Self::SignedIn, SignInStep::SignedIn)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SignInFaultWord {
    Locked,
    CodeExpired,
    CodeRejected,
    Refused,
}

impl SignInFaultWord {
    pub(crate) const fn holds(self, fault: &SignInFault) -> bool {
        matches!(
            (self, fault),
            (Self::Locked, SignInFault::Locked { .. })
                | (Self::CodeExpired, SignInFault::CodeExpired)
                | (Self::CodeRejected, SignInFault::CodeRejected)
                | (Self::Refused, SignInFault::Refused)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TrustWord {
    Prompt,
    Trusted,
    Changed,
}

impl TrustWord {
    pub(crate) const fn holds(self, trust: &KeyTrust) -> bool {
        matches!(
            (self, trust),
            (Self::Prompt, KeyTrust::Prompt { .. })
                | (Self::Trusted, KeyTrust::Trusted { .. })
                | (Self::Changed, KeyTrust::Changed { .. })
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SyncWord {
    Synced,
    AwaitingKeyTrust,
    KeyChanged,
}

impl SyncWord {
    pub(crate) const fn holds(self, sync: &SyncState) -> bool {
        matches!(
            (self, sync),
            (Self::Synced, SyncState::Synced { .. })
                | (
                    Self::AwaitingKeyTrust,
                    SyncState::Stopped {
                        stop: SyncStop::AwaitingKeyTrust
                    }
                )
                | (
                    Self::KeyChanged,
                    SyncState::Stopped {
                        stop: SyncStop::KeyChanged
                    }
                )
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SignOutWord {
    UserSignedOut,
    CredentialRefused,
}

impl SignOutWord {
    pub(crate) const fn reason(self) -> SignOutReason {
        match self {
            Self::UserSignedOut => SignOutReason::UserSignedOut,
            Self::CredentialRefused => SignOutReason::CredentialRefused,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecordingWord {
    Recorded,
    DecidedElsewhere,
    Expired,
    TimedOut,
}

impl RecordingWord {
    pub(crate) const fn recording(self) -> Recording {
        match self {
            Self::Recorded => Recording::Recorded,
            Self::DecidedElsewhere => Recording::DecidedElsewhere,
            Self::Expired => Recording::Expired,
            Self::TimedOut => Recording::TimedOut,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StreamWord {
    Live,
    Finished,
}

impl StreamWord {
    pub(crate) fn holds(self, stream: &StreamPhase) -> bool {
        match self {
            Self::Live => *stream == StreamPhase::Live,
            Self::Finished => *stream == StreamPhase::Finished,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProgressWord {
    Uploaded,
    RefusedBySize,
}

impl ProgressWord {
    pub(crate) const fn holds(self, progress: &AttachmentProgress) -> bool {
        matches!(
            (self, progress),
            (Self::Uploaded, AttachmentProgress::Uploaded { .. })
                | (
                    Self::RefusedBySize,
                    AttachmentProgress::Refused {
                        limit: systemprompt_mobile::Limit::Attachment { .. }
                    }
                )
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SendFaultWord {
    Empty,
    AttachmentsRefused,
}

impl SendFaultWord {
    pub(crate) const fn holds(self, fault: &ChatSendFault) -> bool {
        matches!(
            (self, fault),
            (Self::Empty, ChatSendFault::Empty)
                | (Self::AttachmentsRefused, ChatSendFault::AttachmentsRefused)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "to", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum DestinationWord {
    Run { id: ContextId },
    Approval { id: CallId },
    Document { id: DocumentId },
}

impl DestinationWord {
    pub(crate) fn destination(&self) -> Destination {
        match self {
            Self::Run { id } => Destination::Run(id.clone()),
            Self::Approval { id } => Destination::Approval(id.clone()),
            Self::Document { id } => Destination::Document(id.clone()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RouteWord {
    Discovery,
    CodeExchange,
    PatSession,
    Whoami,
    Manifest,
    Sessions,
    Schedules,
    Approvals,
    Notifications,
    PushToken,
    Agents,
    Upload,
    Documents,
    Drive,
    Release,
}

impl RouteWord {
    pub(crate) const fn route(self) -> Route {
        match self {
            Self::Discovery => Route::Discovery,
            Self::CodeExchange => Route::CodeExchange,
            Self::PatSession => Route::PatSession,
            Self::Whoami => Route::Whoami,
            Self::Manifest => Route::Manifest,
            Self::Sessions => Route::Sessions,
            Self::Schedules => Route::Schedules,
            Self::Approvals => Route::Approvals,
            Self::Notifications => Route::Notifications,
            Self::PushToken => Route::PushToken,
            Self::Agents => Route::Agents,
            Self::Upload => Route::Upload,
            Self::Documents => Route::Documents,
            Self::Drive => Route::Drive,
            Self::Release => Route::Release,
        }
    }
}
