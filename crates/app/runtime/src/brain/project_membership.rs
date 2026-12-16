//! The core [`ProjectMembership`] seams the brain admits a caller's project
//! through.
//!
//! [`FolderProjectMembership`] answers for a project key that is a document
//! folder id: a reader is a member when the files domain gives them a level
//! on the live folder through its grant chain
//! (`DocumentAccessService::folder_levels_of`, batched over the readers):
//! the owner and every direct or inherited grantee. This is the rule
//! [`DocumentSourceAccess`](super::DocumentSourceAccess) applies to a
//! document fact's source. For an agent actor the folder's agent cap for
//! that agent, acting for the reader, must also be above `none`, as the
//! source check requires. A key that is not a folder id and a folder that
//! does not exist or is deleted have no members; a failed lookup is an
//! error, which the brain treats as no membership.
//!
//! [`NamedProjectMembership`] answers for any key through the governance
//! `project` subject dimension: a reader is a member when the dimension's
//! provider holds that value for them. With no provider for the dimension
//! nobody is a member; a failed or timed-out lookup for one reader is no
//! membership for that reader.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_extension::brain::{ProjectMembership, ProjectMembershipError};
use systemprompt_files::documents::agents::{AgentActor, AgentCap, AgentChannel};
use systemprompt_files::documents::models::SubjectPairs;
use systemprompt_files::documents::repository::DocumentRepositories;
use systemprompt_files::documents::{DocumentAccessService, DocumentsError, Granted};
use systemprompt_governance::authz::SubjectProviderSet;
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::auth::{AuthenticatedUser, RequestActor};

pub const PROJECT_DIMENSION: &str = "project";

const FOLDER_PROJECT: &str = "folder";

/// Decides folder-project membership for readers and an actor.
#[derive(Debug, Clone)]
pub struct FolderProjectMembership {
    access: Arc<DocumentAccessService>,
    repos: Arc<DocumentRepositories>,
}

impl FolderProjectMembership {
    #[must_use]
    pub const fn new(access: Arc<DocumentAccessService>, repos: Arc<DocumentRepositories>) -> Self {
        Self { access, repos }
    }
}

fn failed(error: DocumentsError) -> ProjectMembershipError {
    ProjectMembershipError::Other {
        kind: FOLDER_PROJECT.to_owned(),
        source: Box::new(error),
    }
}

#[async_trait]
impl ProjectMembership for FolderProjectMembership {
    async fn members(
        &self,
        project: &str,
        readers: &[UserId],
        actor: &RequestActor,
    ) -> Result<Vec<bool>, ProjectMembershipError> {
        let nobody = vec![false; readers.len()];
        let Ok(folder_id) = DocumentFolderId::try_new(project) else {
            return Ok(nobody);
        };
        let Some(folder) = self.repos.folders.find(&folder_id).await? else {
            return Ok(nobody);
        };
        let levels = self
            .access
            .folder_levels_of(&folder, readers)
            .await
            .map_err(failed)?;
        let RequestActor::Agent { name, attended } = actor else {
            return Ok(levels.iter().map(Option::is_some).collect());
        };
        let agent = AgentActor {
            name: name.clone(),
            attended: *attended,
            channel: AgentChannel::Direct,
        };
        let mut members = Vec::with_capacity(readers.len());
        for (reader, level) in readers.iter().zip(levels) {
            let Some(level) = level else {
                members.push(false);
                continue;
            };
            let who = AuthenticatedUser::new(reader.clone(), String::new(), String::new(), vec![]);
            let granted = Granted {
                level,
                pairs: SubjectPairs::default(),
                document: None,
                folder: Some(folder.clone()),
                agent_cap: None,
            };
            let effective = self
                .access
                .agent_cap_for(&who, &granted, &agent)
                .await
                .map_err(failed)?;
            members.push(effective.cap != AgentCap::None);
        }
        Ok(members)
    }
}

/// Decides named-project membership through the governance `project`
/// subject dimension.
#[derive(Debug, Clone)]
pub struct NamedProjectMembership {
    subjects: SubjectProviderSet,
    timeout: Duration,
}

impl NamedProjectMembership {
    #[must_use]
    pub const fn new(subjects: SubjectProviderSet, timeout: Duration) -> Self {
        Self { subjects, timeout }
    }
}

#[async_trait]
impl ProjectMembership for NamedProjectMembership {
    async fn members(
        &self,
        project: &str,
        readers: &[UserId],
        _actor: &RequestActor,
    ) -> Result<Vec<bool>, ProjectMembershipError> {
        let Some(provider) = self.subjects.find(PROJECT_DIMENSION) else {
            return Ok(vec![false; readers.len()]);
        };
        let mut members = Vec::with_capacity(readers.len());
        for reader in readers {
            let member = match tokio::time::timeout(self.timeout, provider.values_for(reader)).await
            {
                Ok(Ok(values)) => values.iter().any(|value| value == project),
                Ok(Err(error)) => {
                    tracing::warn!(
                        project,
                        error = %error,
                        "Brain project subject lookup failed; the reader is not a member"
                    );
                    false
                },
                Err(_) => {
                    tracing::warn!(
                        project,
                        "Brain project subject lookup timed out; the reader is not a member"
                    );
                    false
                },
            };
            members.push(member);
        }
        Ok(members)
    }
}
