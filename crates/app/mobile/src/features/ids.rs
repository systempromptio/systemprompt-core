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
use systemprompt_identifiers::{
    AgentName, AiToolCallId, ArtifactId, CallId, ContextId, DeviceId, DocumentCommentId,
    DocumentFolderId, DocumentId, DocumentInviteId, DocumentRevisionId, DocumentUploadId, HostId,
    MessageId, NotificationId, NotificationRuleId, NotificationStreamId, PhoneFeatureId,
    PublicLinkId, ScheduledJobId, SkillId, UserId,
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
    ContextId,
    DeviceId,
    DocumentCommentId,
    DocumentFolderId,
    DocumentId,
    DocumentInviteId,
    DocumentRevisionId,
    DocumentUploadId,
    HostId,
    MessageId,
    NotificationId,
    NotificationRuleId,
    NotificationStreamId,
    PhoneFeatureId,
    PublicLinkId,
    ScheduledJobId,
    SkillId,
    UserId,
);

type Instant = DateTime<Utc>;

uniffi::custom_type!(Instant, SystemTime, {
    remote,
    try_lift: |at| Ok(DateTime::<Utc>::from(at)),
    lower: |at| SystemTime::from(at),
});
