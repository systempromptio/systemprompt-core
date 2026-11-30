//! Postgres persistence for MCP: tool-execution records and aggregate stats,
//! session state, proxy session bindings, and tool-output artifacts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod artifact;
mod artifact_finding;
mod artifact_ingest;
mod artifact_payload;
mod event;
mod external_session;
mod ingest_mark;
mod ownership;
mod proxy_session;
mod session;
mod tool_usage;

pub use artifact::{
    ArtifactCorrelation, ArtifactShape, CreateMcpArtifact, McpArtifactRecord, McpArtifactRepository,
};
pub use artifact_finding::{
    ArtifactFinding, ArtifactFindingRecord, ArtifactFindingRepository, PHASE_TOOL_RESULT,
};
pub use artifact_ingest::ArtifactIngestRepositories;
pub use artifact_payload::{ArtifactPayloadRecord, ArtifactPayloadRepository};
pub use event::{EventRead, MCP_EVENTS_CHANNEL, McpEventRepository, NewEvent};
pub use external_session::ExternalSessionBinding;
pub use ingest_mark::{IngestMark, IngestMarkKey, ToolResultIngestMarkRepository};
pub use ownership::McpOwnerReassignment;
pub use proxy_session::McpProxySessionRepository;
pub use session::{McpSessionRecord, McpSessionRepository};
pub use tool_usage::{IntentStamp, ProximityProbe, ToolUsageRepository};

pub mod prelude {
    pub use super::{CreateMcpArtifact, McpArtifactRecord, McpArtifactRepository};
}
