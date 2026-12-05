//! The notification contract types the inbox slice reports, as binding
//! types. A push registration names the device and provider; the token is
//! never echoed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_harness::client::inbox::{Destination, MarkAction, Marking};
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, DeviceId, DocumentCommentId, DocumentId, NotificationId,
    NotificationRuleId, NotificationStreamId, UserId,
};
use systemprompt_models::notifications::{
    ActionPrompt, Attention, AttentionReason, DeliveryState, Notification, NotificationKind,
    PushProvider, PushTokenRegistration, SubjectRef,
};

uniffi::custom_type!(NotificationKind, String, {
    remote,
    try_lift: |kind| Ok(NotificationKind::new(kind)?),
    lower: |kind| kind.to_string(),
});

#[uniffi::remote(Record)]
pub struct SubjectRef {
    pub kind: String,
    pub id: String,
}

#[uniffi::remote(Enum)]
pub enum AttentionReason {
    Sender,
    Rule(NotificationRuleId),
    StreamFloor(NotificationStreamId),
    StreamCeiling(NotificationStreamId),
    SubscriptionCeiling,
    QuietHours,
    Default,
    Escalated,
}

#[uniffi::remote(Record)]
pub struct ActionPrompt {
    pub prompt: String,
    pub open_url: Option<String>,
    pub document_id: Option<DocumentId>,
    pub comment_id: Option<DocumentCommentId>,
    pub kind: NotificationKind,
    pub actor: UserId,
}

#[uniffi::remote(Enum)]
pub enum DeliveryState {
    Pending,
    Delivered,
    Held,
}

#[uniffi::remote(Record)]
pub struct Notification {
    pub id: NotificationId,
    pub recipient: UserId,
    pub kind: NotificationKind,
    pub stream: Option<NotificationStreamId>,
    pub actor: UserId,
    pub actor_is_agent: bool,
    pub via_agent: Option<AgentName>,
    pub subjects: Vec<SubjectRef>,
    pub attention: Attention,
    pub attention_reason: AttentionReason,
    pub action: ActionPrompt,
    pub title: String,
    pub body: String,
    pub coalesce_count: i32,
    pub first_event_at: DateTime<Utc>,
    pub last_event_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
    pub seen_at: Option<DateTime<Utc>>,
    pub escalated_from: Option<Attention>,
    pub escalation_note: Option<String>,
    pub held_until: Option<DateTime<Utc>>,
    pub delivery_state: DeliveryState,
}

#[uniffi::remote(Enum)]
pub enum PushProvider {
    Apns,
    Fcm,
}

#[uniffi::remote(Record)]
pub struct PushTokenRegistration {
    pub device_id: DeviceId,
    pub provider: PushProvider,
    pub registered_at: DateTime<Utc>,
}

#[uniffi::remote(Enum)]
pub enum Destination {
    Run(ContextId),
    Approval(CallId),
    Document(DocumentId),
    Feed,
    Unknown,
}

#[uniffi::remote(Enum)]
pub enum MarkAction {
    Read,
    AllRead,
    Seen,
}

#[uniffi::remote(Record)]
pub struct Marking {
    pub action: MarkAction,
    pub ids: Vec<NotificationId>,
}
