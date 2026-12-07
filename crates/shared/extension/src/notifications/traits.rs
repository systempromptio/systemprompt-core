//! The notification seam traits and their verdict types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::{NotificationId, NotificationRuleId, UserId};
use systemprompt_models::notifications::{
    Attention, AudienceSubject, Escalate, FeedQuery, MarkRead, MarkReadOutcome, Notification,
    NotificationEvent, NotificationPage, RoutePlan, RuleDecl, StreamDecl, SubjectRef,
};

#[cfg(feature = "sqlx")]
use super::errors::NotificationSinkError;
use super::errors::{
    ChannelError, InboxError, NotificationAudienceError, NotificationRouterError,
    PublishPolicyError, VisibilityError,
};

/// Appends a notification event to the outbox on the caller's connection.
///
/// It also marks read a recipient's unread notifications about a subject that
/// is settled. Injected at composition roots as [`DynNotificationSink`].
///
/// A server built without the notifications fabric injects a sink whose
/// `is_available` is `false` and whose `emit` and `settle_subject` return
/// [`NotificationSinkError::Unavailable`]; producers check availability
/// before their transaction and skip recording rather than roll back.
///
/// `#[async_trait]` keeps the trait dyn-compatible: producers hold it as
/// `Arc<dyn NotificationSink>`.
#[cfg(feature = "sqlx")]
#[async_trait::async_trait]
pub trait NotificationSink: Send + Sync {
    fn is_available(&self) -> bool;

    async fn emit(
        &self,
        conn: &mut sqlx::PgConnection,
        event: &NotificationEvent,
    ) -> Result<(), NotificationSinkError>;

    async fn settle_subject(
        &self,
        conn: &mut sqlx::PgConnection,
        recipient: &UserId,
        subject: &SubjectRef,
    ) -> Result<u64, NotificationSinkError>;
}

#[cfg(feature = "sqlx")]
pub type DynNotificationSink = Arc<dyn NotificationSink>;

/// Plans the recipients of an event; held as `Arc<dyn NotificationRouter>`.
#[async_trait::async_trait]
pub trait NotificationRouter: Send + Sync {
    fn name(&self) -> &'static str;

    async fn route(&self, event: &NotificationEvent) -> Result<RoutePlan, NotificationRouterError>;
}

/// Whether a user belongs to an audience subject; `Unknown` when the
/// resolver cannot say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Membership {
    Member,
    NotMember,
    Unknown,
}

/// Expands an audience subject to users; held as
/// `Arc<dyn NotificationAudienceResolver>`.
///
/// `dimensions` names every custom `Dimension` kind the resolver answers.
/// An install resolver is consulted only for the kinds it declares, and two
/// resolvers declaring the same kind refuse the audience set.
#[async_trait::async_trait]
pub trait NotificationAudienceResolver: Send + Sync {
    fn name(&self) -> &'static str;

    fn handles(&self, subject: &AudienceSubject) -> bool;

    fn dimensions(&self) -> &'static [&'static str];

    async fn members(
        &self,
        subject: &AudienceSubject,
        limit: usize,
    ) -> Result<Vec<UserId>, NotificationAudienceError>;

    async fn is_member(
        &self,
        subject: &AudienceSubject,
        user: &UserId,
    ) -> Result<Membership, NotificationAudienceError>;

    async fn held(&self, _user: &UserId) -> Option<Vec<AudienceSubject>> {
        None
    }
}

/// A publish policy's decision on one publisher and stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishVerdict {
    Admit,
    Refuse { reason: String },
}

/// Decides whether a user may publish to a stream; held as
/// `Arc<dyn PublishPolicy>`.
#[async_trait::async_trait]
pub trait PublishPolicy: Send + Sync {
    fn name(&self) -> &'static str;

    async fn may_publish(
        &self,
        publisher: &UserId,
        stream: &StreamDecl,
    ) -> Result<PublishVerdict, PublishPolicyError>;
}

/// Whether a reader may see a resource, and its excerpt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Hidden,
    Visible { excerpt_allowed: bool },
}

/// Decides per-reader visibility for the resource kinds it names; held as
/// `Arc<dyn ResourceVisibility>`.
#[async_trait::async_trait]
pub trait ResourceVisibility: Send + Sync {
    fn kinds(&self) -> &'static [&'static str];

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError>;

    async fn visible_many(
        &self,
        subject: &SubjectRef,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        let mut verdicts = Vec::with_capacity(readers.len());
        for reader in readers {
            verdicts.push(self.visible(subject, reader).await?);
        }
        Ok(verdicts)
    }
}

/// Delivers persisted notifications to one surface; held as
/// `Arc<dyn NotificationChannel>`.
#[async_trait::async_trait]
pub trait NotificationChannel: Send + Sync {
    fn surface(&self) -> &'static str;

    fn delivers(&self, attention: Attention) -> bool;

    async fn deliver(&self, notification: &Notification, unread: i64) -> Result<(), ChannelError>;
}

/// A user's notification feed, as another capability's surface works it.
///
/// It lists a page, marks read and escalates to the person, and switches
/// named rules among the person's own routing rules (the list `GET` and `PUT`
/// `/api/v1/notifications/rules` serve): `switch_own_rules` removes the
/// person's rules with the given ids and writes the given rules, in one
/// transaction, leaving every other rule of the person's as it is. The
/// notifications member provides it as [`DynNotificationInbox`]; a surface
/// offers its inbox only while one is provided. An inbox that keeps no rules
/// answers `Unavailable`.
///
/// `#[async_trait]` keeps the trait dyn-compatible: surfaces hold it as
/// `Arc<dyn NotificationInbox>`.
#[async_trait::async_trait]
pub trait NotificationInbox: Send + Sync {
    async fn feed(&self, user: &UserId, query: FeedQuery) -> Result<NotificationPage, InboxError>;

    async fn mark_read(
        &self,
        user: &UserId,
        mark: MarkRead,
        surface: &'static str,
    ) -> Result<MarkReadOutcome, InboxError>;

    async fn escalate(
        &self,
        user: &UserId,
        id: &NotificationId,
        escalate: Escalate,
        surface: &'static str,
    ) -> Result<Notification, InboxError>;

    async fn switch_own_rules(
        &self,
        _user: &UserId,
        _clear: Vec<NotificationRuleId>,
        _write: Vec<RuleDecl>,
    ) -> Result<(), InboxError> {
        Err(InboxError::Unavailable)
    }
}

pub type DynNotificationInbox = Arc<dyn NotificationInbox>;
