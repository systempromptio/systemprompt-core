//! [`ProjectAdmission`]: whether readers are members of a project a fact is
//! scoped to, decided fail-closed, for recall and the brain's reads alike.
//!
//! A key that parses as a document folder id is checked through the
//! injected folder [`ProjectMembership`] (the grant chain the document
//! source check reads, with an agent's folder cap) and through the injected
//! named [`ProjectMembership`] (the governance `project` subject
//! dimension): a reader is a member through either. Any other key is a named
//! project only. An absent seam, an error, a timeout or an answer of another
//! length is no membership from that seam; both failing is no membership.
//!
//! [`ProjectAdmission::admit`] is the intake rule: a project the caller is
//! not a member of becomes `None` before anything reads it, so naming one
//! answers exactly what naming none answers. A new-turn recall admits its
//! principal's project through [`ProjectAdmission::admit_request`] before
//! it builds its context.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use systemprompt_extension::brain::{ProjectMembership, RecallRequest};
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::auth::RequestActor;

/// Decides project membership; the default admits nobody to any project.
#[derive(Clone, Default)]
pub struct ProjectAdmission {
    folders: Option<Arc<dyn ProjectMembership>>,
    named: Option<Arc<dyn ProjectMembership>>,
    timeout: Duration,
}

impl fmt::Debug for ProjectAdmission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectAdmission")
            .field("folders", &self.folders.is_some())
            .field("named", &self.named.is_some())
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl ProjectAdmission {
    #[must_use]
    pub const fn new(
        folders: Option<Arc<dyn ProjectMembership>>,
        named: Option<Arc<dyn ProjectMembership>>,
        timeout: Duration,
    ) -> Self {
        Self {
            folders,
            named,
            timeout,
        }
    }

    pub async fn members(
        &self,
        project: &str,
        readers: &[UserId],
        actor: &RequestActor,
    ) -> Vec<bool> {
        let named = self.ask(self.named.as_ref(), project, readers, actor).await;
        let answer = if DocumentFolderId::try_new(project).is_ok() {
            let folders = self
                .ask(self.folders.as_ref(), project, readers, actor)
                .await;
            either_member(folders, named)
        } else {
            named
        };
        answer.unwrap_or_else(|| vec![false; readers.len()])
    }

    pub async fn admit(
        &self,
        user: &UserId,
        actor: &RequestActor,
        project: Option<String>,
    ) -> Option<String> {
        let project = project?;
        let member = self
            .members(&project, std::slice::from_ref(user), actor)
            .await;
        (member == [true]).then_some(project)
    }

    pub async fn admit_request(&self, request: &RecallRequest) -> RecallRequest {
        let principal = &request.principal;
        let project = self
            .admit(
                &principal.user_id,
                &principal.actor,
                principal.project.clone(),
            )
            .await;
        let mut admitted = request.clone();
        admitted.principal.project = project;
        admitted
    }

    async fn ask(
        &self,
        seam: Option<&Arc<dyn ProjectMembership>>,
        project: &str,
        readers: &[UserId],
        actor: &RequestActor,
    ) -> Option<Vec<bool>> {
        let seam = seam?;
        match tokio::time::timeout(self.timeout, seam.members(project, readers, actor)).await {
            Ok(Ok(answer)) if answer.len() == readers.len() => Some(answer),
            Ok(Ok(_)) => {
                tracing::warn!(
                    project,
                    "Brain project membership answer has the wrong length; no reader is a member"
                );
                None
            },
            Ok(Err(error)) => {
                tracing::warn!(
                    project,
                    error = %error,
                    "Brain project membership check failed; no reader is a member"
                );
                None
            },
            Err(_) => {
                tracing::warn!(
                    project,
                    "Brain project membership check timed out; no reader is a member"
                );
                None
            },
        }
    }
}

fn either_member(folders: Option<Vec<bool>>, named: Option<Vec<bool>>) -> Option<Vec<bool>> {
    match (folders, named) {
        (Some(folders), Some(named)) => Some(
            folders
                .into_iter()
                .zip(named)
                .map(|(folder, name)| folder || name)
                .collect(),
        ),
        (Some(answer), None) | (None, Some(answer)) => Some(answer),
        (None, None) => None,
    }
}
