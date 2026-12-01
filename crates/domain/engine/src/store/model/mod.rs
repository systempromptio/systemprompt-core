//! The typed session model: what the engine writes and the shell renders.
//!
//! The types live in `systemprompt-screens` so a view reads them without
//! linking the engine; they are re-exported here at their old paths.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_screens::store::{
    Artifact, ArtifactBody, ArtifactId, ArtifactKind, AssistantMessage, Attachment, Cell, ChartKind,
    FieldKind, FormField, FormSubmission, FormValue, ListItem, Point, Series, TableColumn, DiffSummary, FinishReason, JsonMap, Message, MessageError,
    MessageErrorKind, MessagePage, MessageWithParts, NewSession, Part, PartBody, Project,
    RevertMarker, Role, Session, Todo, TodoPriority, TodoStatus, ToolState, Usage, UserMessage,
};
