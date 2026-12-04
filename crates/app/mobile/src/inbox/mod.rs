//! The inbox slice: the notification feed newest first with the unread
//! count, marking read and seen, resolving a notification to where it
//! leads, and this device's push token.
//!
//! The app obtains the push token from the operating system and hands it
//! over with [`Inbox::register_push_token`]; a device holds one live token
//! and registering again replaces it. The token is sent to the instance and
//! never handed back; one the contract refuses is reported as
//! [`PushState::Refused`] and never sent. A mark in flight is listed in
//! `marking`, and a failed one is `action_fault`, both naming the ids.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod model;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use semver::Version;
use systemprompt_harness::client::core::features::INBOX;
use systemprompt_harness::client::inbox::{
    Destination, Inbox as Machine, InboxAction, InboxState, MarkFault as MachineMarkFault, Marking,
    PushRegistration, PushTokenOffer, Resolution as MachineResolution, ResolveOutcome,
};
use systemprompt_identifiers::NotificationId;
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::notifications::{
    Notification, PushProvider, PushTokenError, PushTokenRegistration,
};

use crate::app::{App, AppFacts, MobilePlatform};
use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch};
use crate::runtime;

/// Why the contract refused a push token before it was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PushTokenRefusal {
    Empty,
    TooLong { len: u64, max: u64 },
    InvalidCharacter,
}

/// Where this device's push token stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PushState {
    Unregistered,
    Registering,
    Registered { registration: PushTokenRegistration },
    Refused { refusal: PushTokenRefusal },
    Revoked,
    Failed { fault: FeatureFault },
}

/// What resolving a notification came to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ResolutionOutcome {
    Leads { destination: Destination },
    Failed { fault: FeatureFault },
}

/// A notification resolved, and what it came to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Resolution {
    pub notification: NotificationId,
    pub outcome: ResolutionOutcome,
}

/// The last mark that failed, naming its action and ids, and why.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MarkFault {
    pub marking: Marking,
    pub fault: FeatureFault,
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
    pub marking: Vec<Marking>,
    pub action_fault: Option<MarkFault>,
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
        let (_signed_in, context) = features::admitted(self, INBOX)?;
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

    pub async fn resolve(&self, notification: NotificationId) -> Result<Resolution, MobileError> {
        let machine = self.machine.clone();
        runtime::run(async move { Ok(resolution(&machine.resolve(notification).await)) }).await
    }

    pub async fn clear_resolution(&self, notification: NotificationId) -> Result<(), MobileError> {
        self.act(InboxAction::ClearResolution(notification)).await
    }

    pub async fn register_push_token(
        &self,
        provider: PushProvider,
        token: String,
    ) -> Result<(), MobileError> {
        self.act(InboxAction::RegisterPushToken(PushTokenOffer {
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
            PushRegistration::Refused(refused) => PushState::Refused {
                refusal: refusal(*refused),
            },
            PushRegistration::Revoked => PushState::Revoked,
            PushRegistration::Failed(fault) => PushState::Failed {
                fault: features::fault(fault),
            },
        },
        resolved: state.resolved.as_ref().map(resolution),
        marking: state.marking.clone(),
        action_fault: state.action_fault.as_ref().map(mark_fault),
        refreshed_at: state.refreshed_at,
    }
}

fn resolution(resolved: &MachineResolution) -> Resolution {
    Resolution {
        notification: resolved.notification.clone(),
        outcome: match &resolved.outcome {
            ResolveOutcome::Leads(destination) => ResolutionOutcome::Leads {
                destination: destination.clone(),
            },
            ResolveOutcome::Failed(fault) => ResolutionOutcome::Failed {
                fault: features::fault(fault),
            },
        },
    }
}

fn mark_fault(failed: &MachineMarkFault) -> MarkFault {
    MarkFault {
        marking: failed.marking.clone(),
        fault: features::fault(&failed.fault),
    }
}

fn refusal(refused: PushTokenError) -> PushTokenRefusal {
    match refused {
        PushTokenError::Empty => PushTokenRefusal::Empty,
        PushTokenError::TooLong { len, max } => PushTokenRefusal::TooLong {
            len: u64::try_from(len).unwrap_or(u64::MAX),
            max: u64::try_from(max).unwrap_or(u64::MAX),
        },
        PushTokenError::InvalidCharacter => PushTokenRefusal::InvalidCharacter,
    }
}
