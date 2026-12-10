//! The change feed's events, one per committed write.
//!
//! A streamed text delta carries the byte length of its part's text once the
//! delta is appended, so a reader that also reads the part whole can tell
//! which deltas it already holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use crate::store::id::{MessageId, PartId, ProjectId, SessionId};
use systemprompt_models::session::{Artifact, ArtifactId, Message, Part, Project, Session, Todo};

/// A committed write, published on [`crate::store::Store::subscribe`] after its
/// transaction commits.
///
/// Sessions are boxed to keep the enum small. Deleting a session removes its
/// messages, parts, todos and artifacts with it; only one `SessionDeleted` per
/// session is sent for that.
///
/// The serde encoding, adjacently tagged (`change` names the variant, `row`
/// holds its body), is a stored format: the session record keeps it and later
/// builds read it back, so a variant or field is never renamed or removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "change", content = "row", rename_all = "snake_case")]
pub enum Change {
    ProjectUpdated(Project),
    ProjectDeleted {
        id: ProjectId,
    },
    SessionCreated(Box<Session>),
    SessionUpdated(Box<Session>),
    SessionDeleted {
        id: SessionId,
        project_id: ProjectId,
        parent_id: Option<SessionId>,
    },
    MessageUpdated(Message),
    MessageRemoved {
        session_id: SessionId,
        message_id: MessageId,
    },
    PartUpdated(Part),
    PartRemoved {
        session_id: SessionId,
        message_id: MessageId,
        part_id: PartId,
    },
    PartDelta {
        session_id: SessionId,
        message_id: MessageId,
        part_id: PartId,
        delta: String,
        len: usize,
    },
    TodosUpdated {
        session_id: SessionId,
        todos: Vec<Todo>,
    },
    ArtifactUpdated(Artifact),
    ArtifactRemoved {
        session_id: SessionId,
        artifact_id: ArtifactId,
    },
}

impl Change {
    #[must_use]
    pub const fn is_recorded(&self) -> bool {
        !matches!(self, Self::PartDelta { .. })
    }

    pub fn session_id(&self) -> Option<&SessionId> {
        match self {
            Self::ProjectUpdated(_) | Self::ProjectDeleted { .. } => None,
            Self::SessionCreated(session) | Self::SessionUpdated(session) => Some(&session.id),
            Self::SessionDeleted { id, .. } => Some(id),
            Self::MessageUpdated(message) => Some(message.session_id()),
            Self::PartUpdated(part) => Some(&part.session_id),
            Self::ArtifactUpdated(artifact) => Some(&artifact.session_id),
            Self::MessageRemoved { session_id, .. }
            | Self::PartRemoved { session_id, .. }
            | Self::PartDelta { session_id, .. }
            | Self::TodosUpdated { session_id, .. }
            | Self::ArtifactRemoved { session_id, .. } => Some(session_id),
        }
    }
}
