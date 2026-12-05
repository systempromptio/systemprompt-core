//! [`ProjectAdmission`]: whether readers are members of a project a fact is
//! scoped to, decided fail-closed, for recall, the brain's reads and fact
//! notices alike.
//!
//! A key that parses as a document folder id is a folder: membership is the
//! injected [`ProjectMembership`] (the files member's folder check, the grant
//! chain the document source check reads, with an agent's folder cap). Any
//! other key is a named project: a reader is a member when the governance
//! `project` subject dimension holds that value for them; with no provider
//! for that dimension nobody is. An absent seam, an unbound subject cell, an
//! error, a timeout or an answer of another length is no membership, and
//! the named-project lookups run in reader order, at most
//! [`NAMED_LOOKUP_CONCURRENCY`] at a time, each under the timeout. A key
//! that parses as a folder id is also checked as a named project: a reader
//! is a member through either rule.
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

use futures::stream::{self, StreamExt};
use systemprompt_extension::brain::{ProjectMembership, RecallRequest};
use systemprompt_governance::authz::SubjectSourceCell;
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::auth::RequestActor;

pub const PROJECT_DIMENSION: &str = "project";

pub const NAMED_LOOKUP_CONCURRENCY: usize = 16;

/// Decides project membership; the default admits nobody to any project.
#[derive(Clone, Default)]
pub struct ProjectAdmission {
    folders: Option<Arc<dyn ProjectMembership>>,
    subjects: Option<SubjectSourceCell>,
    timeout: Duration,
}

impl fmt::Debug for ProjectAdmission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectAdmission")
            .field("folders", &self.folders.is_some())
            .field("subjects", &self.subjects.is_some())
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl ProjectAdmission {
    #[must_use]
    pub const fn new(
        folders: Option<Arc<dyn ProjectMembership>>,
        subjects: Option<SubjectSourceCell>,
        timeout: Duration,
    ) -> Self {
        Self {
            folders,
            subjects,
            timeout,
        }
    }

    pub async fn members(
        &self,
        project: &str,
        readers: &[UserId],
        actor: &RequestActor,
    ) -> Vec<bool> {
        let answer = if DocumentFolderId::try_new(project).is_ok() {
            let folders = self.folder_members(project, readers, actor).await;
            let named = self.named_members(project, readers).await;
            either_member(folders, named, readers.len())
        } else {
            self.named_members(project, readers).await
        };
        match answer {
            Some(answer) if answer.len() == readers.len() => answer,
            _ => vec![false; readers.len()],
        }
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

    async fn folder_members(
        &self,
        project: &str,
        readers: &[UserId],
        actor: &RequestActor,
    ) -> Option<Vec<bool>> {
        let folders = self.folders.as_ref()?;
        match tokio::time::timeout(self.timeout, folders.members(project, readers, actor)).await {
            Ok(Ok(answer)) => Some(answer),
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

    async fn named_members(&self, project: &str, readers: &[UserId]) -> Option<Vec<bool>> {
        let set = match self.subjects.as_ref()?.get() {
            Ok(set) => set,
            Err(error) => {
                tracing::warn!(
                    project,
                    error = %error,
                    "Brain project subjects are not ready; no reader is a member"
                );
                return None;
            },
        };
        let provider = set.find(PROJECT_DIMENSION)?;
        let lookups: Vec<_> = readers
            .iter()
            .map(|reader| tokio::time::timeout(self.timeout, provider.values_for(reader)))
            .collect();
        let answers: Vec<_> = stream::iter(lookups)
            .buffered(NAMED_LOOKUP_CONCURRENCY)
            .collect()
            .await;
        Some(
            answers
                .into_iter()
                .map(|answer| match answer {
                    Ok(Ok(values)) => values.iter().any(|value| value == project),
                    Ok(Err(_)) | Err(_) => false,
                })
                .collect(),
        )
    }
}

fn either_member(
    folders: Option<Vec<bool>>,
    named: Option<Vec<bool>>,
    len: usize,
) -> Option<Vec<bool>> {
    let folders = folders.filter(|answer| answer.len() == len);
    let named = named.filter(|answer| answer.len() == len);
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
