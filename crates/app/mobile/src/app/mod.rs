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
    pub app_id: String,
    pub app_version: String,
    pub platform: MobilePlatform,
    pub os_version: String,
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
        self.lifecycle.enter(AppState::Foreground);
    }

    pub fn background(&self) {
        self.lifecycle.enter(AppState::Background);
    }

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

    pub fn signed_in(&self, client: PhoneClient) {
        *self.client.lock().unwrap_or_else(PoisonError::into_inner) = Some(client);
    }

    pub fn signed_out(&self) {
        *self.client.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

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
