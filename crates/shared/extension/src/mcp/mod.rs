//! The MCP tool contract.
//!
//! Typed tool handlers, their artifact output schema, declarative toolsets,
//! the execution seam a toolset runs a handler through (for a hop-verified
//! caller only), the access-recorder
//! slot, and the session store and event store the toolset host reads. Compiled
//! with the `mcp` feature; the MCP member provides the
//! execution implementation (`ToolExecutions`), and the toolset host and the
//! members that contribute toolsets name only this module.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod artifacts;
mod caller;
pub mod capabilities;
mod events;
mod execution;
mod handler;
mod model_text;
mod recorder;
mod recorders;
mod references;
mod refusal;
mod schema;
mod session_store;
mod toolset;

pub use caller::VerifiedCaller;
pub use events::{
    DynMcpEventStore, EventRead, McpEventPublisher, McpEventStore, McpEventStoreError,
    McpEventStoreResult, NewEvent,
};
pub use execution::{
    DynToolExecution, DynToolExecutions, ToolExecution, ToolExecutions, ToolOutput, ToolRun,
    execute,
};
pub use handler::{McpToolHandler, declared_output_schema, object_input_schema};
pub use model_text::{FittedResult, MODEL_TEXT_BUDGET, body_text, fit_result, model_text};
pub use recorder::{McpAccessEvent, McpAccessOutcome, McpAccessRecorder, SharedMcpAccessRecorder};
pub use recorders::{AccessRecorderSlot, AccessRecorderSlotBuilder, AccessRecorders};
pub use references::{
    MAX_DECLARED_REFERENCES, REFERENCES_META_KEY, ReferenceRelation, SessionReference, reference,
    references_of,
};
pub use refusal::{
    REFUSAL_CLASS_KEY, RefusalClass, refusal_content, refusal_tool_result, refused, tagged_code,
    tagged_content,
};
pub use schema::McpOutputSchema;
pub use session_store::{
    DynMcpSessionStore, McpSessionStore, McpSessionStoreError, McpSessionStoreResult,
};
pub use toolset::{McpToolset, ResourceList, ResourceRead, ToolsetCall};
