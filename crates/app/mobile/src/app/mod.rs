//! [`App`], the phone composition: constructed once by the app, it owns the
//! lifecycle, the device slice, the known instances and, once someone has
//! signed in, the client every feature surface is handed.
//!
//! On Android the JNI initialiser must run (from the application class) before
//! the core is built; otherwise building it is
//! `MobileError::PlatformNotInitialised`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod features;
mod held;
mod managed;
mod options;
mod pins;
mod platform;
mod signed_in;

pub use features::{ProductFeature, compiled_features};
pub use held::SignedInInstance;
pub use managed::{ManagedConfig, ManagedConfigFault};
pub use options::{PersonSignIn, SignInOptions};

pub(crate) use signed_in::{SignInClaim, SignedIn, SignedInSlot};

use std::path::Path;
use std::sync::Arc;

use semver::Version;
use systemprompt_client::StreamPolicy;
use systemprompt_device::protocol::origin::DebugCleartextHosts;
use systemprompt_harness::client::core::{Lifecycle as Presence, Presence as Present, SystemClock};
use systemprompt_harness::client::sign_in::{
    self as machine, AppIdentity, CredentialVault, KeyPins,
};
use systemprompt_identifiers::HostId;
use systemprompt_models::devices::DevicePlatform;
use url::Url;

use crate::address::CleartextPolicy;
use crate::appearance::Branding;
use crate::error::MobileError;
use crate::instances::{InstanceDiscovery, Instances};
use crate::lifecycle::{AppState, Lifecycle};
use crate::platform::{self as device, DeviceSlice};
use crate::session::Session;
use crate::sign_in::{BrowserLauncher, SignIn, SignInParts};

/// Which phone platform the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MobilePlatform {
    Ios,
    Android,
}

/// What the app says about itself when it constructs the core.
///
/// `cleartext` declares the build and, for a debug build only, the hosts
/// beyond loopback plain HTTP may reach; a release build that lists any is
/// refused with `CleartextPolicyInvalid`.
/// `product_features` are the features the app implements beyond the
/// compiled slices, each naming the feature it stands on; the instance's
/// policy admits or refuses them by the same keys, and one whose feature is
/// not admitted is disabled with it. `host` is the host id of the app's
/// product: the instance HTTP client is built for it, and a phone never claims
/// it on a request.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppFacts {
    pub app_id: String,
    pub app_version: String,
    pub platform: MobilePlatform,
    pub os_version: String,
    pub cleartext: CleartextPolicy,
    pub product_features: Vec<ProductFeature>,
    pub host: HostId,
}

/// How this app's version stands against an instance's minimum.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum VersionCheck {
    Supported,
    BelowMinimum {
        minimum: String,
        update_address: String,
    },
    NotOffered,
}

/// The phone composition.
#[derive(uniffi::Object)]
pub struct App {
    facts: AppFacts,
    version: Version,
    lifecycle: Lifecycle,
    presence: Presence,
    device: DeviceSlice,
    instances: Arc<Instances>,
    cleartext: DebugCleartextHosts,
    vault: Option<Arc<dyn CredentialVault>>,
    pins: Arc<dyn KeyPins>,
    fingerprint: Option<String>,
    signed: Arc<SignedInSlot>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("facts", &self.facts)
            .field("lifecycle", &self.lifecycle)
            .field("device", &self.device)
            .finish_non_exhaustive()
    }
}

#[uniffi::export]
impl App {
    #[uniffi::constructor]
    pub fn new(facts: AppFacts) -> Result<Arc<Self>, MobileError> {
        let data = platform::data_dir(&facts.app_id);
        Self::open(facts, data.as_deref())
    }

    pub fn sign_in(
        &self,
        options: SignInOptions,
        browser: Arc<dyn BrowserLauncher>,
    ) -> Result<Arc<SignIn>, MobileError> {
        let managed = match &options.managed {
            Some(config) => managed::Managed::check(config, &self.cleartext)?,
            None => managed::Managed::unmanaged(),
        };
        let vault = self
            .vault
            .clone()
            .ok_or(MobileError::SecureStorageUnavailable)?;
        let redirect = Url::parse(options.redirect.trim())
            .map_err(|_unreadable| MobileError::InvalidAddress)?;
        let pins = managed.pins(Arc::clone(&self.pins))?;
        let branding = Arc::new(Branding::default());
        let policy: Arc<Branding> = Arc::clone(&branding);
        let platform = machine::SignInPlatform {
            vault,
            pins,
            managed: managed.lock(),
            passkeys: None,
            policy,
            clock: Arc::new(SystemClock),
            lifecycle: self.presence.clone(),
        };
        let settings = machine::SignInSettings {
            app: AppIdentity {
                host: self.facts.host.clone(),
                platform: match self.facts.platform {
                    MobilePlatform::Ios => DevicePlatform::Ios,
                    MobilePlatform::Android => DevicePlatform::Android,
                },
                version: self.version.clone(),
                device_name: options.device_name,
                device_fingerprint: self.fingerprint.clone(),
                cleartext: self.cleartext.clone(),
            },
            redirect,
            stream_policy: StreamPolicy::default(),
            features: compiled_features(),
            product_features: features::product(&self.facts.product_features),
            person: options.person.as_ref().map(PersonSignIn::client),
        };
        let passkey_offered = platform.passkeys.is_some();
        let slot = Arc::clone(&self.signed);
        let established: machine::Established = Arc::new(move |session| {
            slot.hold(Arc::new(SignedIn::new(
                session.clone(),
                session.take_person(),
                Arc::clone(&branding),
            )));
        });
        Ok(SignIn::open(SignInParts {
            machine: machine::SignIn::new(platform, settings).on_established(established),
            browser,
            passkey_offered,
            cleartext: self.cleartext.clone(),
            default_instance: managed.default_instance(),
            signed: Arc::clone(&self.signed),
        }))
    }

    pub fn session(&self) -> Result<Arc<Session>, MobileError> {
        Ok(Session::of(self.signed_in()?, Arc::clone(&self.signed)))
    }

    #[must_use]
    pub fn instances(&self) -> Arc<Instances> {
        Arc::clone(&self.instances)
    }

    #[must_use]
    pub fn check_version(&self, discovery: InstanceDiscovery) -> VersionCheck {
        let release = match self.facts.platform {
            MobilePlatform::Ios => discovery.ios,
            MobilePlatform::Android => discovery.android,
        };
        let Some(release) = release.filter(|release| release.app_id == self.facts.app_id) else {
            return VersionCheck::NotOffered;
        };
        let minimum = release
            .min_version
            .as_deref()
            .and_then(|minimum| Version::parse(minimum).ok());
        match minimum {
            Some(minimum) if self.version < minimum => VersionCheck::BelowMinimum {
                minimum: minimum.to_string(),
                update_address: release.location,
            },
            _ => VersionCheck::Supported,
        }
    }

    pub fn foreground(&self) {
        if self.lifecycle.enter(AppState::Foreground) {
            self.presence.foreground();
        }
    }

    pub fn background(&self) {
        if self.lifecycle.enter(AppState::Background) {
            self.presence.background();
        }
    }

    pub fn shutdown(&self) {
        self.lifecycle.enter(AppState::ShutDown);
        self.presence.background();
        self.signed.clear();
    }
}

impl App {
    pub fn with_data_dir(facts: AppFacts, data: &Path) -> Result<Arc<Self>, MobileError> {
        Self::open(facts, Some(data))
    }

    fn open(facts: AppFacts, data: Option<&Path>) -> Result<Arc<Self>, MobileError> {
        let version = Version::parse(facts.app_version.trim())
            .map_err(|_unparsable| MobileError::InvalidAppVersion)?;
        let cleartext = facts.cleartext.declared()?;
        device::prepare()?;
        let device = DeviceSlice::open(&facts.app_id)?;
        let vault = platform::credential_vault(&device);
        let pins = platform::key_pins(&device, data);
        let fingerprint = platform::device_fingerprint(&device, data);
        let instances = Instances::new(cleartext.clone());
        Ok(Arc::new(Self {
            facts,
            version,
            lifecycle: Lifecycle::new(),
            presence: Presence::new(Present::Background),
            device,
            instances,
            cleartext,
            vault,
            pins,
            fingerprint,
            signed: Arc::new(SignedInSlot::default()),
        }))
    }

    #[must_use]
    pub const fn facts(&self) -> &AppFacts {
        &self.facts
    }

    #[must_use]
    pub const fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    #[must_use]
    pub const fn device(&self) -> &DeviceSlice {
        &self.device
    }

    pub(crate) fn signed_in(&self) -> Result<Arc<SignedIn>, MobileError> {
        self.signed
            .current()
            .filter(|signed_in| !signed_in.is_signed_out())
            .ok_or(MobileError::NotSignedIn)
    }
}
