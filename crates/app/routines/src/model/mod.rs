//! The routines contract: what every backend speaks and every client reads.
//!
//! Ported field for field from the `dynwork.routines` and
//! `dynwork.routines-chat` schemas of the desktop app. Their objects are open
//! (`additionalProperties: true`), so the persisted ones keep unknown keys in
//! `extra` and every value round-trips.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod capabilities;
mod chat;
mod chat_changes;
mod chat_proposal;
mod credential;
mod definition;
mod ids;
mod nullable;
mod numbers;
mod routine;
mod run;

pub use capabilities::{
    AgentPolicy, BackendKind, BackendStatus, EditAction, ModelPolicy, ReplyAction, RoutineActions,
    RoutineBackground, RoutineCapabilities, RoutineChoice, RoutineField, RoutineFieldDisplay,
    RoutineFieldKind, RoutineFieldWhen, RoutineQuota, RoutineScheduleRules,
};
pub use chat::{
    ChatAnswer, ChatAnswerAccepted, ChatPending, ChatRequest, ChatRequestKind, ChatSettings,
    ChatWithdraw,
};
pub use chat_changes::ChatChanges;
pub use chat_proposal::{
    ChatCloudConnector, ChatEvent, ChatNotify, ChatPermissions, ChatProposal, ChatRepeat,
    ChatRetry, ChatSecret, ChatWhere,
};
pub use credential::{RoutineCredential, RoutineCredentialKind};
pub use definition::{
    InstructionKind, RoutineCheck, RoutineDefinition, RoutineEvent, RoutineInstructions,
    RoutineOnce, RoutineRetry, RoutineSchedule, RoutineTemplateRef, RoutineTrigger,
};
pub use ids::{
    BackendId, ChatRequestId, ChatSessionId, DeviceId, OutboxOpId, QuestionId, RoutineId, RunId,
    SyncAccountId,
};
pub use nullable::Nullable;
pub(crate) use nullable::present;
pub use numbers::{JsNumber, NonFinite};
pub use routine::{
    Routine, RoutineChange, RoutineFailure, RoutineFailureCode, RoutineOwner, RoutineRef,
    RoutineStatus, RoutinesState, RunRef,
};
pub use run::{
    RoutineConversation, RoutineCost, RoutineQuestion, RoutineRun, RoutineRunEvent, RoutineRunPage,
    RoutineRunState, RoutineRunTrigger, RoutineTranscript, RoutineUsage,
};

/// Unknown keys of an open schema object, kept so the object round-trips.
pub type OpenFields = std::collections::BTreeMap<String, serde_json::Value>;
