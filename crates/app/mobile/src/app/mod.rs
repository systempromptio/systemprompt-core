//! [`App`], the phone composition: constructed once by the app, it owns the
//! lifecycle, the device slice, the known instances and, once someone has
//! signed in, the client every feature surface is handed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod features;

pub use features::{Feature, compiled_features};

use std::sync::{Arc, Mutex, PoisonError};

use semver::Version;
use systemprompt_client::PhoneClient;

use crate::error::MobileError;
use crate::instances::{InstanceDiscovery, Instances};
use crate::lifecycle::{AppState, Lifecycle};
use crate::platform::{self, DeviceSlice};

/// Which phone platform the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MobilePlatform {
    Ios,
    Android,
}

/// What the app says about itself when it constructs the core.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppFacts {
    /// The app's bundle identifier or package name.
    pub app_id: String,
    /// The app's own release, a semantic version.
    pub app_version: String,
    pub platform: MobilePlatform,
    /// The operating system's version as the platform reports it.
    pub os_version: String,
}

/// How this app's version stands against an instance's minimum.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum VersionCheck {
    /// The instance names no minimum above this version.
    Supported,
    /// The instance requires at least `minimum`; the update is at
    /// `update_address`.
    BelowMinimum {
        minimum: String,
        update_address: String,
    },
    /// The instance offers no app for this platform under this app id.
    NotOffered,
}

/// The phone composition.
#[derive(Debug, uniffi::Object)]
pub struct App {
    facts: AppFacts,
    version: Version,
    lifecycle: Lifecycle,
    device: DeviceSlice,
    instances: Arc<Instances>,
    client: Mutex<Option<PhoneClient>>,
}

#[uniffi::export]
impl App {
    /// Builds the core for this app. On Android the platform must have been
    /// initialised first (the JNI initialiser, called from the application
    /// class); otherwise this is `MobileError::PlatformNotInitialised`.
    #[uniffi::constructor]
    pub fn new(facts: AppFacts) -> Result<Arc<Self>, MobileError> {
        let version = Version::parse(facts.app_version.trim())
            .map_err(|_unparsable| MobileError::InvalidAppVersion)?;
        platform::prepare()?;
        let device = DeviceSlice::open(&facts.app_id)?;
        Ok(Arc::new(Self {
            facts,
            version,
            lifecycle: Lifecycle::new(),
            device,
            instances: Instances::new(),
            client: Mutex::new(None),
        }))
    }

    /// The instances this app knows.
    #[must_use]
    pub fn instances(&self) -> Arc<Instances> {
        Arc::clone(&self.instances)
    }

    /// Compares this app's version with the minimum `discovery` names for
    /// this platform.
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

    /// The app came to the foreground.
    pub fn foreground(&self) {
        self.lifecycle.enter(AppState::Foreground);
    }

    /// The app went to the background.
    pub fn background(&self) {
        self.lifecycle.enter(AppState::Background);
    }

    /// The app is going away: every state machine stops and the lifecycle
    /// never moves again.
    pub fn shutdown(&self) {
        self.lifecycle.enter(AppState::ShutDown);
        *self.client.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl App {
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

    /// Keeps the client a sign-in produced; every feature surface is handed
    /// a clone of it.
    pub fn signed_in(&self, client: PhoneClient) {
        *self.client.lock().unwrap_or_else(PoisonError::into_inner) = Some(client);
    }

    /// Forgets the signed-in client.
    pub fn signed_out(&self) {
        *self.client.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The client for `feature`: refused when the feature is not compiled in
    /// or when no one is signed in.
    pub fn client_for(&self, feature: Feature) -> Result<PhoneClient, MobileError> {
        if !compiled_features().contains(&feature) {
            return Err(MobileError::FeatureNotAdmitted { feature });
        }
        self.client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or(MobileError::NotSignedIn)
    }
}
