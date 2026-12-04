//! The session read models: what the engine writes and a client or view
//! reads, as plain data with serde.
//!
//! Messages and their parts, sessions, todos, token counts and the artifacts
//! a session's working pane shows sit at this module's root. Beside them: what
//! a run asks and offers ([`run`]), the question a tool puts to the
//! permission layer ([`permission`]), permission rules and their wildcard
//! match ([`rules`]), a session's governance read model ([`governance`]),
//! how long ago something happened ([`time`]), the unified diff model
//! ([`diff`]), the run phase ([`phase`]), optimistic actions
//! ([`optimistic`]) and the transcript's tool-row summaries
//! ([`transcript`]). Nothing here links an engine, a network client or a
//! window toolkit, so the engine, the device clients and the views read one
//! set of types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod artifact;
pub mod diff;
pub mod governance;
mod message;
pub mod optimistic;
mod part;
pub mod permission;
pub mod phase;
mod record;
pub mod rules;
pub mod run;
pub mod time;
mod todo;
pub mod transcript;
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
pub use record::{DiffSummary, NewSession, Project, RevertMarker, Session};
pub use systemprompt_identifiers::ArtifactId;
pub use systemprompt_identifiers::engine::{
    CallId, IdClock, IdError, MessageId, PartId, ProjectId, SessionId, now_ms,
};
pub use todo::{Todo, TodoPriority, TodoStatus};
pub use usage::{FinishReason, Usage};

pub type JsonMap = serde_json::Map<String, Value>;
