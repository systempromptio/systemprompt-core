//! The inbox: the notification feed newest first with the unread count,
//! marking read and seen, resolving a notification to where it leads, and
//! the device's push token.
//!
//! A device holds one live push token: registering again replaces it. The
//! feed is read on demand; a push the app receives is handed over with
//! [`InboxAction::Resolve`], which reads the feed when the notification is
//! not yet held.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{CallId, ContextId, DocumentId, NotificationId};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::notifications::{
    FeedQuery, MarkRead, MarkSeen, Notification, PushTokenRegistration, RegisterPushTokenRequest,
};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

/// The subject kinds a notification names its run or approval by.
const RUN_SUBJECTS: [&str; 2] = ["session", "run"];
const APPROVAL_SUBJECTS: [&str; 2] = ["approval", "call"];

/// Where a notification leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    Run(ContextId),
    Approval(CallId),
    Document(DocumentId),
    /// The notification names nothing this surface opens.
    Feed,
    /// No notification with that id is in the caller's feed.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub notification: NotificationId,
    pub destination: Destination,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushRegistration {
    Unregistered,
    Registering,
    Registered(PushTokenRegistration),
    Revoked,
    Failed(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxState {
    pub phase: Phase,
    /// Every page loaded so far, newest first.
    pub notifications: Vec<Notification>,
    pub unread: i64,
    pub unread_capped: bool,
    pub next_cursor: Option<KeysetCursor>,
    pub push: PushRegistration,
    pub resolved: Option<Resolution>,
    pub action_fault: Option<Fault>,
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
    RegisterPushToken(RegisterPushTokenRequest),
    RevokePushToken,
}

#[derive(Debug, Clone)]
pub struct Inbox {
    cell: StateCell<InboxState>,
    context: ClientContext,
}

impl Inbox {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Inbox)?;
        Ok(Self {
            cell: StateCell::new(InboxState {
                phase: Phase::Loading,
                notifications: Vec::new(),
                unread: 0,
                unread_capped: false,
                next_cursor: None,
                push: PushRegistration::Unregistered,
                resolved: None,
                action_fault: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> InboxState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<InboxState> {
        &self.cell
    }

    pub async fn act(&self, action: InboxAction) {
        match action {
            InboxAction::Refresh => self.load(None).await,
            InboxAction::NextPage => {
                if let Some(cursor) = self.state().next_cursor {
                    self.load(Some(cursor)).await;
                }
            },
            InboxAction::MarkRead(ids) => self.mark_read(MarkRead { ids, all: false }).await,
            InboxAction::MarkAllRead => {
                self.mark_read(MarkRead {
                    ids: Vec::new(),
                    all: true,
                })
                .await;
            },
            InboxAction::MarkSeen(ids) => {
                if let Err(error) = self
                    .context
                    .phone()
                    .mark_notifications_seen(&MarkSeen { ids })
                    .await
                {
                    let fault = self.context.fault(&error);
                    self.cell.update(|state| state.action_fault = Some(fault));
                }
            },
            InboxAction::Resolve(id) => self.resolve(id).await,
            InboxAction::RegisterPushToken(request) => self.register(&request).await,
            InboxAction::RevokePushToken => self.revoke().await,
        }
    }

    async fn load(&self, since: Option<KeysetCursor>) {
        let appending = since.is_some();
        let query = FeedQuery {
            since,
            ..FeedQuery::default()
        };
        match self.context.phone().notification_feed(&query).await {
            Ok(page) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    if appending {
                        state.notifications.extend(page.notifications);
                    } else {
                        state.notifications = page.notifications;
                    }
                    state.unread = page.unread;
                    state.unread_capped = page.unread_capped;
                    state.next_cursor = page.next_cursor;
                    state.refreshed_at = Some(now);
                    state.phase = Phase::loaded(!state.notifications.is_empty());
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }

    async fn mark_read(&self, request: MarkRead) {
        match self.context.phone().mark_notifications_read(&request).await {
            Ok(outcome) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    for notification in &mut state.notifications {
                        if request.all || outcome.ids.contains(&notification.id) {
                            notification.read_at.get_or_insert(now);
                        }
                    }
                    state.unread = outcome.unread;
                    state.action_fault = None;
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| state.action_fault = Some(fault));
            },
        }
    }

    async fn resolve(&self, id: NotificationId) {
        if !self.holds(&id) {
            self.load(None).await;
        }
        let destination = self
            .state()
            .notifications
            .iter()
            .find(|notification| notification.id == id)
            .map_or(Destination::Unknown, destination_of);
        self.cell.update(|state| {
            state.resolved = Some(Resolution {
                notification: id,
                destination,
            });
        });
    }

    fn holds(&self, id: &NotificationId) -> bool {
        self.state()
            .notifications
            .iter()
            .any(|notification| notification.id == *id)
    }

    async fn register(&self, request: &RegisterPushTokenRequest) {
        self.cell.update(|state| state.push = PushRegistration::Registering);
        let push = match self.context.phone().register_push_token(request).await {
            Ok(registration) => PushRegistration::Registered(registration),
            Err(error) => PushRegistration::Failed(self.context.fault(&error)),
        };
        self.cell.update(|state| state.push = push);
    }

    async fn revoke(&self) {
        let push = match self.context.phone().revoke_push_token().await {
            Ok(_revocation) => PushRegistration::Revoked,
            Err(error) => PushRegistration::Failed(self.context.fault(&error)),
        };
        self.cell.update(|state| state.push = push);
    }
}

/// Where `notification` leads: the document its action names, else the
/// run or approval its subjects name.
fn destination_of(notification: &Notification) -> Destination {
    if let Some(document) = &notification.action.document_id {
        return Destination::Document(document.clone());
    }
    notification
        .subjects
        .iter()
        .find_map(|subject| {
            let kind = subject.kind.as_str();
            if APPROVAL_SUBJECTS.contains(&kind) {
                CallId::try_new(subject.id.clone()).ok().map(Destination::Approval)
            } else if RUN_SUBJECTS.contains(&kind) {
                ContextId::try_new(subject.id.clone()).ok().map(Destination::Run)
            } else {
                None
            }
        })
        .unwrap_or(Destination::Feed)
}
