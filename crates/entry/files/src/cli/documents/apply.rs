//! How `admin documents grant` applies one grant.
//!
//! Each grant runs through `DocumentService::share`, the path a person's
//! share takes. The operator holds no level on the target, so the share acts
//! as the target's owner, who holds `own`, inside a `DocumentActor::System`
//! scope named after the command and the operator's user id. The grant's
//! `granted_by` is the owner; the grant audit row's reason and the authz
//! audit's job actor both carry the scope's name, so the trail shows that an
//! operator command, not the owner, made the grant. The scope is set only
//! here, so the refusal of a share from an agent session stands.
//!
//! A grant never lowers a level: a user whose unexpired grant already holds
//! the requested level is reported `unchanged`, and one holding a higher level
//! is reported `held at a higher level`; neither grant is written. The
//! comparison is `AccessLevel`'s derived order, its declaration order
//! `view < comment < edit < share < own`. Granting to the target's owner is
//! refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_documents::{USER_SUBJECT_KIND, subject_display};
use systemprompt_files::documents::DocumentsHandles;
use systemprompt_files::documents::agents::{DocumentActor, act_as};
use systemprompt_files::documents::models::GrantTarget;
use systemprompt_files::documents::service::ShareRequest;
use systemprompt_identifiers::{TraceId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_traits::AuthUser;
use systemprompt_users::{User, UserRepository, UserStatus};

use super::error::GrantFailure;
use super::grant::{GrantLine, Grantee};

const OPERATOR_ACTOR: &str = "admin documents grant";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Granted,
    Unchanged,
    HeldHigher,
}

impl Outcome {
    pub(super) const FAILED: &'static str = "failed";

    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Unchanged => "unchanged",
            Self::HeldHigher => "held at a higher level",
        }
    }
}

pub(super) struct Operator<'a> {
    handles: &'a DocumentsHandles,
    users: &'a UserRepository,
    actor: String,
    trace: TraceId,
}

fn active(user: User) -> Option<User> {
    (user.status == UserStatus::Active && !user.is_bot).then_some(user)
}

impl<'a> Operator<'a> {
    pub(super) fn new(
        handles: &'a DocumentsHandles,
        users: &'a UserRepository,
        operator: &UserId,
        trace: TraceId,
    ) -> Self {
        Self {
            handles,
            users,
            actor: format!("{OPERATOR_ACTOR} by operator {}", operator.as_str()),
            trace,
        }
    }

    pub(super) async fn apply(&self, line: &GrantLine) -> Result<Outcome, GrantFailure> {
        let service = self
            .handles
            .service
            .clone()
            .ok_or(GrantFailure::StoreDisabled)?;
        let owner = self.owner(&line.target).await?;
        let grantee = self.grantee(&line.grantee).await?;
        if grantee == owner.id {
            return Err(GrantFailure::GranteeIsOwner { grantee });
        }
        let level = line.level.access();
        Box::pin(act_as(DocumentActor::system(self.actor.clone()), async {
            let held = service.grants(&owner, &line.target, &self.trace).await?;
            let now = Utc::now();
            let strongest = held
                .iter()
                .filter(|grant| {
                    grant.subject_kind == USER_SUBJECT_KIND
                        && grant.subject_value == grantee.as_str()
                        && !grant.is_expired(now)
                })
                .map(|grant| grant.access_level)
                .max();
            match strongest {
                Some(current) if current > level => return Ok(Outcome::HeldHigher),
                Some(current) if current == level => return Ok(Outcome::Unchanged),
                Some(_) | None => {},
            }
            let display = subject_display(self.users, USER_SUBJECT_KIND, grantee.as_str()).await?;
            let request = ShareRequest {
                target: line.target.clone(),
                subject_kind: USER_SUBJECT_KIND.to_owned(),
                subject_value: grantee.as_str().to_owned(),
                subject_display: Some(display),
                level,
                valid_until: None,
                message: None,
                via_agent: None,
            };
            service.share(&owner, request, &self.trace).await?;
            Ok::<Outcome, GrantFailure>(Outcome::Granted)
        }))
        .await
    }

    async fn owner(&self, target: &GrantTarget) -> Result<AuthenticatedUser, GrantFailure> {
        let repositories = &self.handles.repositories;
        let owner = match target {
            GrantTarget::Document(id) => {
                repositories
                    .documents
                    .find(id)
                    .await?
                    .ok_or_else(|| GrantFailure::TargetNotFound {
                        kind: "document",
                        id: id.as_str().to_owned(),
                    })?
                    .owner_user_id
            },
            GrantTarget::Folder(id) => {
                repositories
                    .folders
                    .find(id)
                    .await?
                    .ok_or_else(|| GrantFailure::TargetNotFound {
                        kind: "folder",
                        id: id.as_str().to_owned(),
                    })?
                    .owner_user_id
            },
        };
        let user = self
            .users
            .find_by_id(&owner)
            .await?
            .and_then(active)
            .ok_or(GrantFailure::OwnerInactive { owner })?;
        Ok(AuthenticatedUser::from_provider_user(AuthUser::from(user)))
    }

    async fn grantee(&self, grantee: &Grantee) -> Result<UserId, GrantFailure> {
        match grantee {
            Grantee::Id(id) => self
                .users
                .find_by_id(id)
                .await?
                .and_then(active)
                .map(|user| user.id)
                .ok_or_else(|| GrantFailure::NoUserId {
                    grantee: id.clone(),
                }),
            Grantee::Email(email) => self
                .users
                .find_listed_by_verified_email(email.as_str())
                .await?
                .map(|user| user.id)
                .ok_or_else(|| GrantFailure::NoVerifiedEmail {
                    grantee: email.as_str().to_owned(),
                }),
        }
    }
}
