//! The `document.proposal.opened` notification, recorded inside the
//! transaction that stores the proposal.
//!
//! It addresses the document's owner and every member of the `admin` role,
//! never the proposer. Its subject is the document, so the notifications
//! pipeline delivers it only to a recipient who holds a level on the
//! document: the rule a proposal read applies. An administrator is not
//! special-cased; one without a grant on the document is withheld. The
//! recipients are resolved before the proposed revision is written and a
//! directory failure is an error, so a proposal is never stored without its
//! notice. When the injected
//! sink reports itself unavailable no recipient is resolved and no event is
//! recorded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::{AuthenticatedUser, BaseRoles};
use systemprompt_models::documents::ActorKind;
use systemprompt_models::notifications::{
    DirectRecipient, NotificationEvent, NotificationKind, SubjectRef,
};

use super::DocumentService;
use super::notify::EXCERPT_CHARS;
use crate::documents::error::DocumentsError;
use crate::documents::models::{Document, DocumentProposal};

const ROLE_SUBJECT: &str = "role";

pub(super) struct ProposalNotice<'a> {
    pub(super) who: &'a AuthenticatedUser,
    pub(super) document: &'a Document,
    pub(super) proposal: &'a DocumentProposal,
    pub(super) recipients: &'a [UserId],
}

impl DocumentService {
    pub(super) async fn proposal_recipients(
        &self,
        document: &Document,
        proposer: &UserId,
    ) -> Result<Vec<UserId>, DocumentsError> {
        if !self.notifications.is_available() {
            return Ok(Vec::new());
        }
        let mut recipients = vec![document.owner_user_id.clone()];
        for admin in self
            .access
            .subject_members(ROLE_SUBJECT, BaseRoles::ADMIN)
            .await?
        {
            if !recipients.contains(&admin) {
                recipients.push(admin);
            }
        }
        recipients.retain(|user| user != proposer);
        Ok(recipients)
    }

    pub(super) async fn record_proposal_opened(
        &self,
        conn: &mut PgConnection,
        notice: ProposalNotice<'_>,
    ) -> Result<(), DocumentsError> {
        let ProposalNotice {
            who,
            document,
            proposal,
            recipients,
        } = notice;
        if !self.notifications.is_available() {
            tracing::debug!(
                proposal_id = %proposal.id,
                "Notifications unavailable; opened proposal not recorded"
            );
            return Ok(());
        }
        if recipients.is_empty() {
            return Ok(());
        }
        let kind = NotificationKind::new(NotificationKind::PROPOSAL_OPENED)?;
        // JSON: the notification event's payload is its free-form contract field.
        let payload = serde_json::json!({
            "document_name": document.name,
            "proposal_id": proposal.id,
            "proposed_by": who.username,
            "message": proposal.message,
        });
        let event = NotificationEvent::new(kind, who.id.clone(), proposal.created_at)
            .with_subject(SubjectRef::new("document", document.id.as_str()))
            .with_direct_recipients(recipients.iter().map(|user| DirectRecipient {
                user: user.clone(),
                attention: None,
            }))
            .with_title(format!(
                "{} proposed a change to {}",
                who.username, document.name
            ))
            .with_payload(payload)
            .with_actor_is_agent(proposal.actor_kind == ActorKind::Agent);
        let event = match &proposal.message {
            Some(message) => {
                event.with_body(message.chars().take(EXCERPT_CHARS).collect::<String>())
            },
            None => event,
        };
        self.notifications.emit(conn, &event).await?;
        Ok(())
    }
}
