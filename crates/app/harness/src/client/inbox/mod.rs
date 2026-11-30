//! The inbox: the notification feed newest first with the unread count,
//! marking read and seen, resolving a notification to where it leads, and
//! the device's push token.
//!
//! A device holds one live push token: registering again replaces it, and a
//! token the contract refuses is reported as [`PushRegistration::Refused`]
//! without a request. The feed is read on demand; a push the app receives is
//! handed over with [`Inbox::resolve`], which reads the feed when the
//! notification is not yet held and answers the [`Resolution`] it records.
//! A mark in flight is listed in `marking` with the ids it names until the
//! instance answers; one that fails is `action_fault`, naming them too.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod model;

use systemprompt_identifiers::NotificationId;
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::notifications::{
    FeedQuery, MarkRead, MarkSeen, PushToken, RegisterPushTokenRequest,
};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};
use model::destination_of;
pub use model::{
    Destination, InboxAction, InboxState, MarkAction, MarkFault, Marking, PushRegistration,
    PushTokenOffer, Resolution, ResolveOutcome,
};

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
                marking: Vec::new(),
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
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            InboxAction::Refresh => self.refresh(None).await,
            InboxAction::NextPage => {
                if let Some(cursor) = self.state().next_cursor {
                    self.refresh(Some(cursor)).await;
                }
            },
            InboxAction::MarkRead(ids) => self.mark(MarkAction::Read, ids).await,
            InboxAction::MarkAllRead => {
                let ids = self
                    .state()
                    .notifications
                    .iter()
                    .filter(|notification| notification.read_at.is_none())
                    .map(|notification| notification.id.clone())
                    .collect();
                self.mark(MarkAction::AllRead, ids).await;
            },
            InboxAction::MarkSeen(ids) => self.mark(MarkAction::Seen, ids).await,
            InboxAction::Resolve(id) => {
                self.resolve(id).await;
            },
            InboxAction::ClearResolution(id) => self.cell.update(|state| {
                if state
                    .resolved
                    .as_ref()
                    .is_some_and(|resolution| resolution.notification == id)
                {
                    state.resolved = None;
                }
            }),
            InboxAction::RegisterPushToken(offer) => self.register(offer).await,
            InboxAction::RevokePushToken => self.revoke().await,
        }
    }

    pub async fn resolve(&self, id: NotificationId) -> Resolution {
        let resolution = if self.context.is_revoked() {
            self.cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
            Resolution {
                notification: id,
                outcome: ResolveOutcome::Failed(Fault::CredentialRefused),
            }
        } else {
            let read = if self.holds(&id) {
                Ok(())
            } else {
                self.load(None).await
            };
            let outcome = match read {
                Ok(()) => ResolveOutcome::Leads(
                    self.state()
                        .notifications
                        .iter()
                        .find(|notification| notification.id == id)
                        .map_or(Destination::Unknown, destination_of),
                ),
                Err(fault) => ResolveOutcome::Failed(fault),
            };
            Resolution {
                notification: id,
                outcome,
            }
        };
        let recorded = resolution.clone();
        self.cell.update(|state| state.resolved = Some(recorded));
        resolution
    }

    async fn refresh(&self, since: Option<KeysetCursor>) {
        if let Err(fault) = self.load(since).await {
            self.cell
                .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
        }
    }

    async fn load(&self, since: Option<KeysetCursor>) -> Result<(), Fault> {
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
                Ok(())
            },
            Err(error) => Err(self.context.fault(&error)),
        }
    }

    async fn mark(&self, action: MarkAction, ids: Vec<NotificationId>) {
        let marking = Marking { action, ids };
        let sent = marking.clone();
        self.cell.update(|state| state.marking.push(sent));
        let phone = self.context.phone();
        let answer = match action {
            MarkAction::Read => phone
                .mark_notifications_read(&MarkRead {
                    ids: marking.ids.clone(),
                    all: false,
                })
                .await
                .map(Some),
            MarkAction::AllRead => phone
                .mark_notifications_read(&MarkRead {
                    ids: Vec::new(),
                    all: true,
                })
                .await
                .map(Some),
            MarkAction::Seen => phone
                .mark_notifications_seen(&MarkSeen {
                    ids: marking.ids.clone(),
                })
                .await
                .map(|_seen| None),
        };
        let answer = answer.map_err(|error| self.context.fault(&error));
        let now = self.context.now();
        self.cell.update(|state| {
            if let Some(at) = state.marking.iter().position(|held| *held == marking) {
                state.marking.remove(at);
            }
            match &answer {
                Ok(read) => {
                    if let Some(outcome) = read {
                        for notification in &mut state.notifications {
                            if action == MarkAction::AllRead
                                || outcome.ids.contains(&notification.id)
                            {
                                notification.read_at.get_or_insert(now);
                            }
                        }
                        state.unread = outcome.unread;
                    }
                    state.action_fault = None;
                },
                Err(fault) => {
                    state.action_fault = Some(MarkFault {
                        marking: marking.clone(),
                        fault: fault.clone(),
                    });
                },
            }
        });
    }

    fn holds(&self, id: &NotificationId) -> bool {
        self.state()
            .notifications
            .iter()
            .any(|notification| notification.id == *id)
    }

    async fn register(&self, offer: PushTokenOffer) {
        let token = match PushToken::try_new(offer.token) {
            Ok(token) => token,
            Err(refused) => {
                return self
                    .cell
                    .update(|state| state.push = PushRegistration::Refused(refused));
            },
        };
        let request = RegisterPushTokenRequest {
            provider: offer.provider,
            token,
            client: offer.client,
        };
        self.cell
            .update(|state| state.push = PushRegistration::Registering);
        let push = match self.context.phone().register_push_token(&request).await {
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
