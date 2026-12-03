//! [`DocumentGrantsIssuer`]: the issuer of the conferred document-grant
//! capability, which the `documents` member provides sealed under the
//! `document-grants` row of
//! `systemprompt_extension::reserved::INSTALL_CONFERRALS`.
//!
//! A member's handle runs `DocumentService::share`, `revoke` and `grants`
//! as the [`GrantCaller`]'s user, the way the document sharing routes do:
//! the account must be active and is loaded with its current roles, the call
//! runs inside the caller's document actor scope (a person, or an agent the
//! agent document policy caps), a UI session older than the profile's step-up
//! window is refused, and a share records the subject's display name. Every
//! sharing rule of the service (`share` access, level ceilings, subject
//! validation, the grant audit log, the `document.shared` event) applies
//! unchanged. A child host confers nothing, so the issuer is withheld there,
//! as it is on a host that seeds no document store.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_extension::ConferralsWithheld;
use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_files::documents::agents::{DocumentActor, act_as};
use systemprompt_files::documents::models::{DocumentGrant, GrantTarget};
use systemprompt_files::documents::service::ShareRequest;
use systemprompt_files::documents::{
    DocumentService, DocumentsError, DocumentsHandlesSlot, bound_service,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::UiSessionConfig;
use systemprompt_models::auth::{AuthenticatedUser, RequestActor};
use systemprompt_models::document_grants::{
    ConferredShare, DocumentGrantTarget, DocumentGrants, DocumentGrantsError, GrantCaller,
    GrantId, GrantRecord, GrantSubject,
};
use systemprompt_traits::{AuthUser, ConferralIssuer, DynConferralIssuer, MemberGrant};
use systemprompt_users::UserRepository;

use crate::subjects::subject_display;

/// The sealed issuer of every member's document-grant handle.
#[derive(Clone)]
pub struct DocumentGrantsIssuer {
    slot: DocumentsHandlesSlot,
    users: Arc<UserRepository>,
    ui_session: UiSessionConfig,
}

impl std::fmt::Debug for DocumentGrantsIssuer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentGrantsIssuer")
            .field("ui_session", &self.ui_session)
            .finish_non_exhaustive()
    }
}

impl DocumentGrantsIssuer {
    pub(crate) fn provide(
        r: &Resolved<'_>,
    ) -> Result<DynConferralIssuer<dyn DocumentGrants>, ProvideError> {
        if r.optional::<ConferralsWithheld>().is_some() {
            return Err(ProvideError::Withheld);
        }
        let slot = r
            .optional::<DocumentsHandlesSlot>()
            .ok_or(ProvideError::Withheld)?;
        let db = r.get::<DbPool>()?;
        let config = r.get::<Arc<Config>>()?;
        Ok(Arc::new(Self {
            slot,
            users: Arc::new(UserRepository::new(&db)),
            ui_session: config.ui_session,
        }))
    }

    fn service(&self) -> Result<Arc<DocumentService>, DocumentGrantsError> {
        bound_service(&self.slot)
            .map_err(|unbound| DocumentGrantsError::Failed(Box::new(unbound)))?
            .ok_or(DocumentGrantsError::Disabled)
    }

    async fn acting_user(
        &self,
        caller: &GrantCaller,
    ) -> Result<AuthenticatedUser, DocumentGrantsError> {
        if let Some(auth_time) = caller.ui_session_auth_time()
            && self
                .ui_session
                .step_up_required(auth_time, chrono::Utc::now().timestamp())
        {
            return Err(DocumentGrantsError::StepUpRequired {
                max_age_secs: self.ui_session.step_up_max_age_secs,
            });
        }
        let found = self
            .users
            .find_by_id(caller.user())
            .await
            .map_err(|error| DocumentGrantsError::Failed(Box::new(error)))?;
        match found.map(AuthUser::from) {
            Some(user) if user.is_active => Ok(AuthenticatedUser::from_provider_user(user)),
            _ => Err(DocumentGrantsError::InactiveUser),
        }
    }

    async fn share(
        &self,
        caller: &GrantCaller,
        share: ConferredShare,
    ) -> Result<GrantRecord, DocumentGrantsError> {
        let who = self.acting_user(caller).await?;
        let service = self.service()?;
        let display = subject_display(&self.users, &share.subject.kind, &share.subject.value)
            .await
            .map_err(|error| DocumentGrantsError::Failed(Box::new(error)))?;
        let request = ShareRequest {
            target: grant_target(share.target),
            subject_kind: share.subject.kind,
            subject_value: share.subject.value,
            subject_display: Some(display),
            level: share.level,
            valid_until: share.valid_until,
            message: share.message,
            via_agent: None,
        };
        let grant = act_as(
            document_actor(caller.actor()),
            service.share(&who, request, caller.trace()),
        )
        .await
        .map_err(refusal)?;
        Ok(record(grant))
    }

    async fn revoke(
        &self,
        caller: &GrantCaller,
        target: &DocumentGrantTarget,
        grant: GrantId,
    ) -> Result<(), DocumentGrantsError> {
        let who = self.acting_user(caller).await?;
        let service = self.service()?;
        let target = grant_target(target.clone());
        act_as(
            document_actor(caller.actor()),
            service.revoke(&who, &target, grant, caller.trace()),
        )
        .await
        .map_err(refusal)
    }

    async fn list(
        &self,
        caller: &GrantCaller,
        target: &DocumentGrantTarget,
    ) -> Result<Vec<GrantRecord>, DocumentGrantsError> {
        let who = self.acting_user(caller).await?;
        let service = self.service()?;
        let target = grant_target(target.clone());
        let grants = act_as(
            document_actor(caller.actor()),
            service.grants(&who, &target, caller.trace()),
        )
        .await
        .map_err(refusal)?;
        Ok(grants.into_iter().map(record).collect())
    }
}

fn document_actor(actor: &RequestActor) -> DocumentActor {
    match actor {
        RequestActor::Human => DocumentActor::Human,
        RequestActor::Agent { name, attended } => DocumentActor::agent(name.clone(), *attended),
    }
}

fn grant_target(target: DocumentGrantTarget) -> GrantTarget {
    match target {
        DocumentGrantTarget::Document(id) => GrantTarget::Document(id),
        DocumentGrantTarget::Folder(id) => GrantTarget::Folder(id),
    }
}

fn record(grant: DocumentGrant) -> GrantRecord {
    GrantRecord {
        id: grant.id,
        target: match grant.target {
            GrantTarget::Document(id) => DocumentGrantTarget::Document(id),
            GrantTarget::Folder(id) => DocumentGrantTarget::Folder(id),
        },
        subject: GrantSubject::dimension(grant.subject_kind, grant.subject_value),
        subject_display: grant.subject_display,
        level: grant.access_level,
        granted_by: grant.granted_by,
        valid_until: grant.valid_until,
        created_at: grant.created_at,
    }
}

fn refusal(error: DocumentsError) -> DocumentGrantsError {
    match error {
        DocumentsError::Forbidden { .. }
        | DocumentsError::Agent(_)
        | DocumentsError::OwnNotGrantable
        | DocumentsError::ShareBelowExisting { .. }
        | DocumentsError::ExternalSharingRefused { .. } => {
            DocumentGrantsError::Forbidden(Box::new(error))
        },
        DocumentsError::NotFound { .. } | DocumentsError::Trashed { .. } => {
            DocumentGrantsError::NotFound(Box::new(error))
        },
        DocumentsError::UnknownSubjectKind { .. }
        | DocumentsError::UnknownSubject { .. }
        | DocumentsError::TooLarge { .. }
        | DocumentsError::InvalidParams { .. } => DocumentGrantsError::Invalid(Box::new(error)),
        other => DocumentGrantsError::Failed(Box::new(other)),
    }
}

impl ConferralIssuer<dyn DocumentGrants> for DocumentGrantsIssuer {
    fn issue(&self, grant: &MemberGrant) -> Arc<dyn DocumentGrants> {
        Arc::new(MemberDocumentGrants {
            issuer: self.clone(),
            member: grant.member.clone(),
        })
    }
}

struct MemberDocumentGrants {
    issuer: DocumentGrantsIssuer,
    member: ExtensionId,
}

impl std::fmt::Debug for MemberDocumentGrants {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemberDocumentGrants")
            .field("member", &self.member)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl DocumentGrants for MemberDocumentGrants {
    async fn share(
        &self,
        caller: &GrantCaller,
        share: ConferredShare,
    ) -> Result<GrantRecord, DocumentGrantsError> {
        self.issuer.share(caller, share).await
    }

    async fn revoke(
        &self,
        caller: &GrantCaller,
        target: &DocumentGrantTarget,
        grant: GrantId,
    ) -> Result<(), DocumentGrantsError> {
        self.issuer.revoke(caller, target, grant).await
    }

    async fn list(
        &self,
        caller: &GrantCaller,
        target: &DocumentGrantTarget,
    ) -> Result<Vec<GrantRecord>, DocumentGrantsError> {
        self.issuer.list(caller, target).await
    }
}
