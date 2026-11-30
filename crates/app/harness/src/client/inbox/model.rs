//! The inbox's state and actions, and where a notification leads.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{CallId, ContextId, DocumentId, NotificationId};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::devices::DeviceClientInfo;
use systemprompt_models::notifications::{
    Notification, PushProvider, PushTokenError, PushTokenRegistration,
};

use crate::client::core::{Fault, Phase};

const RUN_SUBJECTS: [&str; 2] = ["session", "run"];
const APPROVAL_SUBJECTS: [&str; 2] = ["approval", "call"];

/// Where a notification leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    Run(ContextId),
    Approval(CallId),
    Document(DocumentId),
    Feed,
    Unknown,
}

/// What resolving a notification came to: where it leads, or the fault of
/// the feed read it needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveOutcome {
    Leads(Destination),
    Failed(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub notification: NotificationId,
    pub outcome: ResolveOutcome,
}

/// Which mark a [`Marking`] sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkAction {
    Read,
    AllRead,
    Seen,
}

/// A mark sent to the instance and the notifications it names; marking all
/// read names the unread notifications held when it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marking {
    pub action: MarkAction,
    pub ids: Vec<NotificationId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkFault {
    pub marking: Marking,
    pub fault: Fault,
}

/// A push token as the operating system hands it over, before the contract
/// has checked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushTokenOffer {
    pub provider: PushProvider,
    pub token: String,
    pub client: DeviceClientInfo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushRegistration {
    Unregistered,
    Registering,
    Registered(PushTokenRegistration),
    Refused(PushTokenError),
    Revoked,
    Failed(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxState {
    pub phase: Phase,
    pub notifications: Vec<Notification>,
    pub unread: i64,
    pub unread_capped: bool,
    pub next_cursor: Option<KeysetCursor>,
    pub push: PushRegistration,
    pub resolved: Option<Resolution>,
    pub marking: Vec<Marking>,
    pub action_fault: Option<MarkFault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxAction {
    Refresh,
    NextPage,
    MarkRead(Vec<NotificationId>),
    MarkAllRead,
    MarkSeen(Vec<NotificationId>),
    Resolve(NotificationId),
    ClearResolution(NotificationId),
    RegisterPushToken(PushTokenOffer),
    RevokePushToken,
}

pub(super) fn destination_of(notification: &Notification) -> Destination {
    if let Some(document) = &notification.action.document_id {
        return Destination::Document(document.clone());
    }
    notification
        .subjects
        .iter()
        .find_map(|subject| {
            let kind = subject.kind.as_str();
            if APPROVAL_SUBJECTS.contains(&kind) {
                CallId::try_new(subject.id.clone())
                    .ok()
                    .map(Destination::Approval)
            } else if RUN_SUBJECTS.contains(&kind) {
                ContextId::try_new(subject.id.clone())
                    .ok()
                    .map(Destination::Run)
            } else {
                None
            }
        })
        .unwrap_or(Destination::Feed)
}
