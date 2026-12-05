//! What the sign-in machine is given (the app, its platform and settings) and
//! what it reports: the step, the fault and the state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_client::StreamPolicy;
use systemprompt_device::client::PersonUiClient;
use systemprompt_device::protocol::origin::DebugCleartextHosts;
use systemprompt_identifiers::{HostId, PhoneFeatureId};
use systemprompt_models::bridge::clients::{AttachmentLimits, ClientVersionFloors};
use systemprompt_models::bridge::instance::HostOffer;
use systemprompt_models::devices::DevicePlatform;
use url::Url;

use super::platform::{
    CredentialVault, KeyPins, ManagedConfiguration, MemberPolicySource, PasskeyAuthority,
    PasskeyFailure, PasskeyRequest, PasskeyResponse, VaultError,
};
use crate::client::core::{Clock, Lifecycle, Phase, ProductFeature};
use crate::client::session::SignOutReason;
pub use systemprompt_screens::sign_in::{SignInPath, SignInStage, UpdateOffer};

/// The app as the instance's version floor judges it.
///
/// It also carries the host id its composition presents (sent only by an app
/// that is not a phone) and the debug hosts its build lets discovery and the
/// instance client reach over plain HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIdentity {
    pub host: HostId,
    pub platform: DevicePlatform,
    pub version: semver::Version,
    pub device_name: Option<String>,
    pub device_fingerprint: Option<String>,
    pub cleartext: DebugCleartextHosts,
}

/// The capabilities the binding layer supplies.
#[derive(Debug, Clone)]
pub struct SignInPlatform {
    pub vault: Arc<dyn CredentialVault>,
    pub pins: Arc<dyn KeyPins>,
    pub managed: Arc<dyn ManagedConfiguration>,
    pub passkeys: Option<Arc<dyn PasskeyAuthority>>,
    pub policy: Arc<dyn MemberPolicySource>,
    pub clock: Arc<dyn Clock>,
    pub lifecycle: Lifecycle,
}

/// How this app signs in.
///
/// Who it is, the redirect a browser sign-in returns to, the reconnect policy
/// every session stream is followed with, and the features the app offers (its
/// compiled slices, and its own product features with the feature each stands
/// on), which the instance's policy admits or refuses. `person` is the
/// operator's `person_ui` client a browser sign-in also asks the person's UI
/// session for; without it no person session is opened.
#[derive(Debug, Clone)]
pub struct SignInSettings {
    pub app: AppIdentity,
    pub redirect: Url,
    pub stream_policy: StreamPolicy,
    pub features: Vec<PhoneFeatureId>,
    pub product_features: Vec<ProductFeature>,
    pub person: Option<PersonUiClient>,
}

/// What discovery learned about the instance. No credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceFacts {
    pub address: String,
    pub display_name: Option<String>,
    pub sign_in_hint: Option<String>,
    pub attachments: Option<AttachmentLimits>,
    pub floors: ClientVersionFloors,
    pub host_offer: Option<HostOffer>,
}

/// The step the sign-in is at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStep {
    EnterAddress,
    Discovering {
        address: String,
    },
    BelowMinimumVersion {
        floor: semver::Version,
        running: semver::Version,
        update: Option<UpdateOffer>,
    },
    Options {
        paths: Vec<SignInPath>,
    },
    Browser {
        url: Url,
    },
    Passkey {
        request: PasskeyRequest,
    },
    Pairing,
    Exchanging {
        path: Option<SignInPath>,
    },
    SignedIn,
    Failed {
        at: SignInStage,
        fault: SignInFault,
    },
}

/// Why the last sign-in action failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInFault {
    UnusableAddress,
    NotAnInstance,
    Unreachable,
    Incompatible,
    Locked { instance: String },
    OutOfStep,
    ForeignRedirect,
    Refused,
    CodeExpired,
    CodeRejected,
    RateLimited { retry_after: Option<Duration> },
    Passkey(PasskeyFailure),
    Vault(VaultError),
    NothingKept,
    Certificate(systemprompt_client::CertificateRefusal),
    HostWithheld,
    HostNotEnabledForUser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInState {
    pub step: SignInStep,
    pub phase: Phase<SignInFault>,
    pub locked_instance: Option<String>,
    pub instance: Option<InstanceFacts>,
    pub signed_out: Option<SignOutReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInAction {
    EnterAddress(String),
    Restore(String),
    ChoosePath(SignInPath),
    BrowserRedirect(Url),
    PasskeyAnswered(PasskeyResponse),
    PairingCode(String),
    Back,
    Retry,
    Cancel,
}
