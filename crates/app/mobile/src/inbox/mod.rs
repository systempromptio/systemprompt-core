//! The inbox slice: the notification feed newest first with the unread
//! count, marking read and seen, resolving a notification to where it
//! leads, and this device's push token.
//!
//! The app obtains the push token from the operating system and hands it
//! over with [`Inbox::register_push_token`]; a device holds one live token
//! and registering again replaces it. The token is sent to the instance and
//! never handed back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod model;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use semver::Version;
use systemprompt_harness::client::inbox::{
    Inbox as Machine, InboxAction, InboxState, PushRegistration, Resolution,
};
use systemprompt_identifiers::NotificationId;
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::notifications::{
    Notification, PushProvider, PushToken, PushTokenRegistration, RegisterPushTokenRequest,
};

use crate::app::{App, AppFacts, Feature, MobilePlatform};
use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch};

/// Where this device's push token stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PushState {
    Unregistered,
    Registering,
    Registered { registration: PushTokenRegistration },
    Revoked,
    Failed { fault: FeatureFault },
}

/// The inbox's state. `has_next_page` says whether [`Inbox::next_page`]
/// has more to read.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InboxSnapshot {
    pub phase: FeaturePhase,
    pub notifications: Vec<Notification>,
    pub unread: i64,
    pub unread_capped: bool,
    pub has_next_page: bool,
    pub push: PushState,
    pub resolved: Option<Resolution>,
    pub action_fault: Option<FeatureFault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// Told the inbox's current state when registered, then every state it
/// reports, in order, each on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait InboxListener: Send + Sync {
    fn changed(&self, state: InboxSnapshot);
}

/// The inbox slice of the signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Inbox {
    machine: Machine,
    client: DeviceClientInfo,
}

#[uniffi::export]
impl App {
    pub fn inbox(&self) -> Result<Arc<Inbox>, MobileError> {
        let (_signed_in, context) = features::admitted(self, Feature::Inbox)?;
        let client = client_info(self.facts())?;
        let machine = Machine::new(&context).map_err(features::not_admitted)?;
        Ok(Arc::new(Inbox { machine, client }))
    }
}

impl Inbox {
    fn act(&self, action: InboxAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl Inbox {
    pub fn state(&self) -> InboxSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn InboxListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(InboxAction::Refresh).await
    }

    pub async fn next_page(&self) -> Result<(), MobileError> {
        self.act(InboxAction::NextPage).await
    }

    pub async fn mark_read(&self, ids: Vec<NotificationId>) -> Result<(), MobileError> {
        self.act(InboxAction::MarkRead(ids)).await
    }

    pub async fn mark_all_read(&self) -> Result<(), MobileError> {
        self.act(InboxAction::MarkAllRead).await
    }

    pub async fn mark_seen(&self, ids: Vec<NotificationId>) -> Result<(), MobileError> {
        self.act(InboxAction::MarkSeen(ids)).await
    }

    pub async fn resolve(&self, notification: NotificationId) -> Result<(), MobileError> {
        self.act(InboxAction::Resolve(notification)).await
    }

    pub async fn register_push_token(
        &self,
        provider: PushProvider,
        token: String,
    ) -> Result<(), MobileError> {
        let token = PushToken::try_new(token).map_err(|_refused| MobileError::InvalidPushToken)?;
        self.act(InboxAction::RegisterPushToken(RegisterPushTokenRequest {
            provider,
            token,
            client: self.client.clone(),
        }))
        .await
    }

    pub async fn revoke_push_token(&self) -> Result<(), MobileError> {
        self.act(InboxAction::RevokePushToken).await
    }
}

fn client_info(facts: &AppFacts) -> Result<DeviceClientInfo, MobileError> {
    Ok(DeviceClientInfo {
        platform: match facts.platform {
            MobilePlatform::Ios => DevicePlatform::Ios,
            MobilePlatform::Android => DevicePlatform::Android,
        },
        os_version: facts.os_version.clone(),
        app_version: Version::parse(facts.app_version.trim())
            .map_err(|_unparsable| MobileError::InvalidAppVersion)?,
        app_id: AppIdentifier::try_new(facts.app_id.clone())
            .map_err(|refused| MobileError::internal(&refused))?,
    })
}

fn snapshot(state: &InboxState) -> InboxSnapshot {
    InboxSnapshot {
        phase: features::phase(&state.phase),
        notifications: state.notifications.clone(),
        unread: state.unread,
        unread_capped: state.unread_capped,
        has_next_page: state.next_cursor.is_some(),
        push: match &state.push {
            PushRegistration::Unregistered => PushState::Unregistered,
            PushRegistration::Registering => PushState::Registering,
            PushRegistration::Registered(registration) => PushState::Registered {
                registration: registration.clone(),
            },
            PushRegistration::Revoked => PushState::Revoked,
            PushRegistration::Failed(fault) => PushState::Failed {
                fault: features::fault(fault),
            },
        },
        resolved: state.resolved.clone(),
        action_fault: state.action_fault.as_ref().map(features::fault),
        refreshed_at: state.refreshed_at,
    }
}
