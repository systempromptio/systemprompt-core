//! [`HeldCallVisibility`]: who may see the notice that a call is held.
//!
//! The owner notice of a held call names two subjects: `approval:<call_id>`
//! and, when a session holds the call, `session:<context_id>`. A held call is
//! visible only to its owner (the owner of the session that holds it, who is
//! also its requester, or for a held call no session holds, its requester) and
//! only while it is pending; a session is visible only to its owner. Everyone
//! else, an administrator included, is answered `Hidden`, as is a held call or
//! session that does not exist, so the notification pipeline withholds the
//! notice rather than deliver it to anyone but the owner. The agent-runs member
//! contributes it to the visibility slot the notifications slot reads.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_extension::{ResourceVisibility, Visibility, VisibilityError};
use systemprompt_governance::policy::ApprovalStatus;
use systemprompt_identifiers::{CallId, ContextId, UserId};
use systemprompt_models::notifications::{APPROVAL_SUBJECT, SESSION_SUBJECT, SubjectRef};

use super::repository::{ApprovalLinkRepository, HeldCallRow};
use crate::sessions::{SessionRepository, SessionsError};

const OWNER_SEES: Visibility = Visibility::Visible {
    excerpt_allowed: true,
};

/// The [`ResourceVisibility`] for held calls and the sessions that hold them.
#[derive(Debug, Clone)]
pub struct HeldCallVisibility {
    links: ApprovalLinkRepository,
    sessions: SessionRepository,
}

impl HeldCallVisibility {
    #[must_use]
    pub const fn new(links: ApprovalLinkRepository, sessions: SessionRepository) -> Self {
        Self { links, sessions }
    }

    async fn held_call(
        &self,
        call_id: &CallId,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        let held = self
            .links
            .find_held(call_id)
            .await
            .map_err(|error| failed(APPROVAL_SUBJECT, error))?;
        Ok(match held {
            Some(row)
                if row.status == ApprovalStatus::Pending && owner_of(&row) == Some(reader) =>
            {
                OWNER_SEES
            },
            Some(_) | None => Visibility::Hidden,
        })
    }

    async fn session(
        &self,
        context_id: &ContextId,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        let session = self
            .sessions
            .find_session(context_id)
            .await
            .map_err(|error| failed(SESSION_SUBJECT, error))?;
        Ok(match session {
            Some(session) if session.user_id == *reader => OWNER_SEES,
            Some(_) | None => Visibility::Hidden,
        })
    }
}

fn owner_of(row: &HeldCallRow) -> Option<&UserId> {
    let owner = match row.context_id {
        Some(_) => row.owner.as_ref()?,
        None => &row.requested_by,
    };
    (*owner == row.requested_by).then_some(owner)
}

fn failed(kind: &str, error: SessionsError) -> VisibilityError {
    VisibilityError::Other {
        kind: kind.to_owned(),
        source: Box::new(error),
    }
}

impl HeldCallVisibility {
    pub const KINDS: &'static [&'static str] = &[APPROVAL_SUBJECT, SESSION_SUBJECT];
}

#[async_trait]
impl ResourceVisibility for HeldCallVisibility {
    fn kinds(&self) -> &'static [&'static str] {
        Self::KINDS
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        match subject.kind.as_str() {
            APPROVAL_SUBJECT => {
                self.held_call(&CallId::new(subject.id.as_str()), reader)
                    .await
            },
            SESSION_SUBJECT => match ContextId::try_new(subject.id.as_str()) {
                Ok(context_id) => self.session(&context_id, reader).await,
                Err(_) => Ok(Visibility::Hidden),
            },
            _ => Ok(Visibility::Hidden),
        }
    }
}
