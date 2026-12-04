//! The document-grant capability core confers on a member.
//!
//! A member shares, revokes and lists the grants on a document or folder as
//! a named user, in process, under the authorisation the document sharing
//! routes apply to that user.
//!
//! A [`GrantCaller`] is who the call acts as. Built from a request
//! ([`GrantCaller::from_request`]) it carries the request's user, trace, actor
//! and UI-session sign-in time, so a person's UI session past the profile's
//! step-up window is refused exactly as the route refuses it. Built for a
//! member's own work ([`GrantCaller::agent`]) it acts as an unattended agent
//! for the user, which the agent document policy caps.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AgentName, DocumentFolderId, DocumentId, TraceId, UserId};
use systemprompt_traits::BoxedSource;
use uuid::Uuid;

use crate::auth::{RequestActor, caller_actor};
use crate::documents::AccessLevel;
use crate::execution::context::RequestContext;

/// The id of one stored grant, as the document store keys it.
pub type GrantId = Uuid;

pub const USER_GRANT_SUBJECT: &str = "user";
pub const ROLE_GRANT_SUBJECT: &str = "role";

/// Who a conferred grant call acts as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantCaller {
    user: UserId,
    trace: TraceId,
    actor: RequestActor,
    ui_session_auth_time: Option<i64>,
}

impl GrantCaller {
    #[must_use]
    pub fn from_request(ctx: &RequestContext) -> Self {
        Self {
            user: ctx.user_id().clone(),
            trace: ctx.trace_id().clone(),
            actor: caller_actor(ctx),
            ui_session_auth_time: ctx.ui_session_auth_time(),
        }
    }

    #[must_use]
    pub const fn agent(user: UserId, trace: TraceId, name: AgentName) -> Self {
        Self {
            user,
            trace,
            actor: RequestActor::Agent {
                name,
                attended: false,
            },
            ui_session_auth_time: None,
        }
    }

    #[must_use]
    pub const fn user(&self) -> &UserId {
        &self.user
    }

    #[must_use]
    pub const fn trace(&self) -> &TraceId {
        &self.trace
    }

    #[must_use]
    pub const fn actor(&self) -> &RequestActor {
        &self.actor
    }

    #[must_use]
    pub const fn ui_session_auth_time(&self) -> Option<i64> {
        self.ui_session_auth_time
    }
}

/// The document or folder a grant is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentGrantTarget {
    Document(DocumentId),
    Folder(DocumentFolderId),
}

/// The subject a grant names: a user, a role, or a registered dimension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantSubject {
    pub kind: String,
    pub value: String,
}

impl GrantSubject {
    #[must_use]
    pub fn user(user: &UserId) -> Self {
        Self {
            kind: USER_GRANT_SUBJECT.to_owned(),
            value: user.as_str().to_owned(),
        }
    }

    #[must_use]
    pub fn role(role: impl Into<String>) -> Self {
        Self {
            kind: ROLE_GRANT_SUBJECT.to_owned(),
            value: role.into(),
        }
    }

    #[must_use]
    pub fn dimension(kind: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            value: value.into(),
        }
    }
}

/// One share a member asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConferredShare {
    pub target: DocumentGrantTarget,
    pub subject: GrantSubject,
    pub level: AccessLevel,
    pub valid_until: Option<DateTime<Utc>>,
    pub message: Option<String>,
}

/// One stored grant as the capability reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantRecord {
    pub id: GrantId,
    pub target: DocumentGrantTarget,
    pub subject: GrantSubject,
    pub subject_display: Option<String>,
    pub level: AccessLevel,
    pub granted_by: UserId,
    pub valid_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum DocumentGrantsError {
    #[error("the acting user is not an active account")]
    InactiveUser,
    #[error("this action needs a sign-in no older than {max_age_secs} seconds")]
    StepUpRequired { max_age_secs: i64 },
    #[error("the document store is not enabled on this host")]
    Disabled,
    #[error("the acting user may not make this sharing change")]
    Forbidden(#[source] BoxedSource),
    #[error("the target or grant does not exist")]
    NotFound(#[source] BoxedSource),
    #[error("the share request is invalid")]
    Invalid(#[source] BoxedSource),
    #[error("the sharing change failed")]
    Failed(#[source] BoxedSource),
}

/// Shares, revokes and lists document and folder grants as a [`GrantCaller`].
///
/// `#[async_trait]` keeps the trait `dyn`-compatible: core's issuer hands
/// each member an `Arc<dyn DocumentGrants>`.
#[async_trait]
pub trait DocumentGrants: Send + Sync + std::fmt::Debug {
    async fn share(
        &self,
        caller: &GrantCaller,
        share: ConferredShare,
    ) -> Result<GrantRecord, DocumentGrantsError>;

    async fn revoke(
        &self,
        caller: &GrantCaller,
        target: &DocumentGrantTarget,
        grant: GrantId,
    ) -> Result<(), DocumentGrantsError>;

    async fn list(
        &self,
        caller: &GrantCaller,
        target: &DocumentGrantTarget,
    ) -> Result<Vec<GrantRecord>, DocumentGrantsError>;
}
