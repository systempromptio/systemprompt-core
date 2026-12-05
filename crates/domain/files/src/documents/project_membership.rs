//! [`FolderProjectMembership`]: the core [`ProjectMembership`] for brain
//! projects that are document folders.
//!
//! A reader is a member of a folder project when the files domain gives
//! them a level on the live folder through its grant chain
//! (`DocumentAccessService::folder_levels_of`, batched over the readers):
//! the owner and every direct or inherited grantee. This is the rule
//! [`DocumentSourceAccess`](super::DocumentSourceAccess) applies to a
//! document fact's source. For an agent actor the folder's agent cap for
//! that agent, acting for the reader, must also be above `none`, as the
//! source check requires. The folder authz hook is not consulted, because
//! the source check does not consult it, so membership and source access
//! cannot disagree. A key that is not a folder id and a folder that does
//! not exist or is deleted have no members; a failed lookup is an error,
//! which the brain treats as no membership. The files member provides it as
//! the `CoreSeam<dyn ProjectMembership, FolderProjectMembership>` the brain
//! slot reads.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use super::agents::{AgentActor, AgentCap, AgentChannel};
use super::models::SubjectPairs;
use super::repository::DocumentRepositories;
use super::{DocumentAccessService, DocumentsError, Granted};
use async_trait::async_trait;
use systemprompt_extension::brain::{ProjectMembership, ProjectMembershipError};
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::auth::{AuthenticatedUser, RequestActor};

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
