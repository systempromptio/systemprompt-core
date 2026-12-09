//! Notification and subscription models.
//!
//! Producers append a [`NotificationEvent`] to the outbox for the
//! [`NOTIFICATIONS_CONSUMER`]; routing yields a [`RoutePlan`] of
//! [`RecipientDecision`]s at an [`Attention`] level, and each recipient
//! receives one [`Notification`]. Streams, subscriptions and rules are
//! declared in YAML ([`declarations`]) and checked by [`validate`].
//! [`AttentionReason`], [`AudienceSubject`] and [`NotificationKind`] travel
//! as single strings; a feed page resumes at a
//! [`KeysetCursor`](crate::api::KeysetCursor). [`push`] holds what a push
//! provider is handed and the bodies of the push token routes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod action;
pub mod attention;
pub mod declarations;
pub mod event;
pub mod feed;
pub mod kind;
pub mod notification;
pub mod push;
mod push_token;
pub mod realtime;
pub mod receipt;
pub mod route;
pub mod simulate;
pub(crate) mod string_form;
pub mod subject;
pub mod target;

pub use action::ActionPrompt;
pub use attention::{Attention, AttentionReason, UnknownNotificationValue};
pub use declarations::{
    DeclError, DigestWindow, NotificationsDoc, QuietHours, RuleAction, RuleDecl, RuleMatch,
    StreamAttention, StreamDecl, SubscriptionDecl, SubscriptionTarget, SubscriptionTargetError,
    validate,
};
pub use event::{
    DirectRecipient, NOTIFICATION_EVENT_VERSION, NOTIFICATIONS_CONSUMER, NotificationEvent,
};
pub use kind::{NotificationKind, NotificationKindError};
pub use notification::{
    DeliveryState, Escalate, FeedQuery, MarkRead, MarkReadOutcome, MarkSeen, MarkUnread,
    MarkUnreadOutcome, Notification, NotificationPage,
};
pub use push::{
    CollapseKey, CollapseKeyError, PushCategory, PushPayload, PushProvider, PushTokenRegistration,
    PushTokenRevocation, RegisterPushTokenRequest, UnknownPushProvider,
};
pub use push_token::{PushToken, PushTokenError};
pub use realtime::{
    NOTIFICATION_CREATED, NOTIFICATION_ESCALATED, NOTIFICATION_READ, NOTIFICATION_UNREAD,
    NotificationCreatedPayload, NotificationEscalatedPayload, NotificationReadPayload,
};
pub use receipt::{
    Receipt, ReceiptState, SURFACE_AGUI, SURFACE_API, SURFACE_BRIDGE, SURFACE_DASHBOARD,
    SURFACE_MCP,
};
pub use route::{RecipientDecision, RoutePlan};
pub use simulate::{SimulateRequest, SimulateResponse, SimulatedRecipient};
pub use subject::{AudienceSubject, SubjectRef};
pub use target::{
    APPROVAL_SUBJECT, DOCUMENT_SUBJECT, NO_TARGET_ERROR_KEY, NotificationTarget, SCHEDULE_SUBJECT,
    SESSION_SUBJECT,
};
