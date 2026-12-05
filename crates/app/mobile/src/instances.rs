//! [`Instances`]: finding an instance from its address.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_client::SystempromptClient;
use systemprompt_device::protocol::origin::DebugCleartextHosts;
use systemprompt_models::bridge::clients::DiscoveryClients;
use systemprompt_models::bridge::instance::{BridgeDiscovery, DISCOVERY_CONTRACT};

use crate::address::InstanceAddress;
use crate::error::MobileError;
use crate::runtime;

/// Where an instance offers one platform's app and the oldest version it
/// still supports.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppRelease {
    pub app_id: String,
    pub min_version: Option<String>,
    pub location: String,
}

/// What an instance says about itself before anyone has signed in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InstanceDiscovery {
    pub address: String,
    pub display_name: Option<String>,
    pub sign_in_hint: Option<String>,
    pub ios: Option<AppRelease>,
    pub android: Option<AppRelease>,
}

impl InstanceDiscovery {
    fn from_document(address: &InstanceAddress, document: BridgeDiscovery) -> Self {
        let DiscoveryClients { ios, android, .. } = document.clients;
        Self {
            address: address.as_str().to_owned(),
            display_name: document.branding.display_name,
            sign_in_hint: document.branding.sign_in_hint,
            ios: ios.map(|client| AppRelease {
                app_id: client.app_id.as_str().to_owned(),
                min_version: client.min_version.map(|v| v.to_string()),
                location: client.link,
            }),
            android: android.map(|client| AppRelease {
                app_id: client.app_id.as_str().to_owned(),
                min_version: client.min_version.map(|v| v.to_string()),
                location: address.join(&client.download_path),
            }),
        }
    }
}

/// The instances this app knows: the one it last discovered is the active one.
///
/// Owned by [`crate::App`], which hands it out: discovery obeys the
/// app's cleartext policy, so there is no `Instances` without an `App`.
///
/// `discover` fails with exactly one of `InvalidAddress`,
/// `CleartextRefused`, `Network`, `CertificateRefused`, `NotFound` (no
/// instance answers at the address), `Refused`, `VersionTooOld` (another
/// discovery contract) or `Internal`.
#[derive(Debug, uniffi::Object)]
pub struct Instances {
    active: Arc<Mutex<Option<InstanceDiscovery>>>,
    cleartext: DebugCleartextHosts,
}

impl Instances {
    pub(crate) fn new(cleartext: DebugCleartextHosts) -> Arc<Self> {
        Arc::new(Self {
            active: Arc::new(Mutex::new(None)),
            cleartext,
        })
    }
}

#[uniffi::export]
impl Instances {
    pub async fn discover(&self, address: String) -> Result<InstanceDiscovery, MobileError> {
        let active = Arc::clone(&self.active);
        let address = InstanceAddress::parse(&address, &self.cleartext)?;
        runtime::run(async move {
            let document = SystempromptClient::new(address.as_str())?
                .get_bridge_discovery()
                .await?;
            if document.contract != DISCOVERY_CONTRACT {
                return Err(MobileError::VersionTooOld);
            }
            let discovery = InstanceDiscovery::from_document(&address, document);
            *active.lock().unwrap_or_else(PoisonError::into_inner) = Some(discovery.clone());
            Ok(discovery)
        })
        .await
    }

    #[must_use]
    pub fn active(&self) -> Option<InstanceDiscovery> {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
