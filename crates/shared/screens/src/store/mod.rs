//! The typed session model: what the engine writes and a view renders.
//!
//! Plain data with serde: messages and their parts, sessions, todos, token
//! counts and the artifacts a session's working pane shows. The engine stores
//! and reads them (`systemprompt_engine::store` re-exports this module); a view
//! reads them without linking the engine.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod artifact;
mod message;
mod part;
mod session;
mod todo;
mod usage;

use serde_json::Value;

pub use artifact::{
    Artifact, ArtifactBody, ArtifactKind, Cell, ChartKind, FieldKind, FormField, FormSubmission,
    FormValue, ListItem, Point, Series, TableColumn,
};
pub use message::{
    AssistantMessage, Message, MessageError, MessageErrorKind, MessagePage, MessageWithParts, Role,
    UserMessage,
};
pub use part::{Attachment, Part, PartBody, ToolState};
pub use session::{DiffSummary, NewSession, Project, RevertMarker, Session};
pub use systemprompt_identifiers::ArtifactId;
pub use systemprompt_identifiers::engine::{
    CallId, IdClock, IdError, MessageId, PartId, ProjectId, SessionId, now_ms,
};
pub use todo::{Todo, TodoPriority, TodoStatus};
pub use usage::{FinishReason, Usage};

pub type JsonMap = serde_json::Map<String, Value>;
