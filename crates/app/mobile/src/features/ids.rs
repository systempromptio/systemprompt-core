//! The server's typed identifiers and its instants as binding types.
//!
//! Each identifier crosses as its own named type over a string and is
//! validated again when the app hands one back; an instant crosses as a
//! timestamp, formatted by the app.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use chrono::{DateTime, Utc};
use systemprompt_identifiers::engine::{PartId, PermissionId, QuestionId, SessionId};
use systemprompt_identifiers::{
    AgentName, AiToolCallId, ArtifactId, CallId, ClientId, ContextId, DeviceId,
    DocumentAccessRequestId, DocumentCommentId, DocumentFolderId, DocumentId, DocumentInviteId,
    DocumentNodeId, DocumentProposalId, DocumentRevisionId, DocumentUploadId, HostId, McpServerId,
    McpToolName, MessageId, ModelId, NotificationId, NotificationRuleId, NotificationStreamId,
    PhoneFeatureId, PublicLinkId, ScheduledJobId, SkillId, UserId,
};

macro_rules! identifier {
    ($($id:ident),+ $(,)?) => {
        $(
            uniffi::custom_type!($id, String, {
                remote,
                try_lift: |value| Ok($id::try_new(value)?),
                lower: |id| id.as_str().to_owned(),
            });
        )+
    };
}

identifier!(
    AgentName,
    AiToolCallId,
    ArtifactId,
    CallId,
    ClientId,
    ContextId,
    DeviceId,
    DocumentAccessRequestId,
    DocumentCommentId,
    DocumentFolderId,
    DocumentId,
    DocumentInviteId,
    DocumentNodeId,
    DocumentProposalId,
    DocumentRevisionId,
    DocumentUploadId,
    HostId,
    McpServerId,
    McpToolName,
    MessageId,
    ModelId,
    NotificationId,
    NotificationRuleId,
    NotificationStreamId,
    PhoneFeatureId,
    PublicLinkId,
    ScheduledJobId,
    SkillId,
    UserId,
);

// Why: the engine's ids cross the binding as named strings, validated again
// when the app hands one back. Chat names them with or without remote
// control, so they are declared here beside the server's.
macro_rules! engine_identifier {
    ($($id:ident),+ $(,)?) => {
        $(
            uniffi::custom_type!($id, String, {
                remote,
                try_lift: |value| Ok($id::parse(&value)?),
                lower: |id| id.as_str().to_owned(),
            });
        )+
    };
}

engine_identifier!(PartId, PermissionId, QuestionId, SessionId);

type Instant = DateTime<Utc>;

uniffi::custom_type!(Instant, SystemTime, {
    remote,
    try_lift: |at| Ok(DateTime::<Utc>::from(at)),
    lower: |at| SystemTime::from(at),
});
