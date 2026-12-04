//! The typed session model: what the engine writes and the shell renders.
//!
//! The types live in `systemprompt-screens` so a view reads them without
//! linking the engine; they are re-exported here at their old paths.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_models::session::{
    Artifact, ArtifactBody, ArtifactId, ArtifactKind, AssistantMessage, Attachment, Cell,
    ChartKind, DiffSummary, FieldKind, FinishReason, FormField, FormSubmission, FormValue, JsonMap,
    ListItem, Message, MessageError, MessageErrorKind, MessagePage, MessageWithParts, NewSession,
    Part, PartBody, Point, Project, RevertMarker, Role, Series, Session, TableColumn, Todo,
    TodoPriority, TodoStatus, ToolState, Usage, UserMessage,
};
