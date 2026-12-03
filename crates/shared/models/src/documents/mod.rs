//! Shared document store models.
//!
//! The format, projection and edit-op vocabulary is defined beside the
//! codec seam in `systemprompt_provider_contracts::documents` and
//! re-exported here, so every layer names one set of types. This module
//! adds what only the store and its clients need: access levels, actions,
//! grant audit events and access request states ([`access`]), the A1 cell
//! range a spreadsheet comment anchors to ([`cells`]), the bridge
//! drive sync protocol ([`drive`]), the AG-UI custom event payloads
//! ([`events`], with the comment edit, delete and mention payloads in
//! [`comment_events`]) and the `document://` URI ([`uri`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod access;
pub mod awareness;
pub mod cells;
pub mod client;
pub mod collab_events;
pub mod comment_events;
pub mod drive;
pub mod events;
pub mod live_pages;
pub mod mentions;
pub mod sharing_events;
pub mod uri;

pub use access::{
    AccessLevel, AccessRequestStatus, ActorKind, AgentEditPolicy, DocumentAction, EditMode,
    GrantEventKind, ProposalStatus, RevisionOriginKind, UnknownDocumentValue,
};
pub use awareness::{
    AwarenessCursor, AwarenessMode, AwarenessState, AwarenessViewport, DocumentAwarenessEvent,
    DocumentLiveClosedEvent, DocumentLiveReadyEvent, DocumentLiveResyncEvent, LiveResyncReason,
};
pub use cells::{CellRange, CellRangeError, MAX_CELL_COLUMN, MAX_CELL_ROW};
pub use comment_events::{
    DocumentCommentDeletedEvent, DocumentCommentMentionedEvent, DocumentCommentReopenedEvent,
    DocumentCommentUpdatedEvent, MENTION_EVENT_VERSION, MENTION_EXCERPT_CHARS,
};
pub use drive::{
    BRIDGE_DEVICE_AUDIENCE, DRIVE_SYNC_AUDIENCE, DriveChange, DriveChangeKind, DriveChanges,
    DriveCommitMeta, DriveCommitResponse, DriveEntry, DriveManifest, DriveMoveRequest,
    DriveProposal, DriveProposals, DriveSyncToken, DriveTrashRequest, DriveTrashResponse,
    PresenceBeacon, PresenceSource, PresenceState,
};
pub use events::{
    DocumentAccessRequestedEvent, DocumentCollabDegradedEvent, DocumentCollabUpdateEvent,
    DocumentCommentCreatedEvent, DocumentCommentResolvedEvent, DocumentConflictEvent,
    DocumentDriveChangedEvent, DocumentEventName, DocumentLockEvent,
    DocumentOwnershipTransferredEvent, DocumentPresenceEvent, DocumentProposalEvent,
    DocumentRevisionCreatedEvent, DocumentSharedEvent, SHARED_EVENT_VERSION,
};
pub use mentions::{DocumentMention, MentionSubject, MentionSubjectError};
pub use systemprompt_provider_contracts::documents::{
    CellValue, ContentAs, DocumentFormat, EditOp, NodeKind, NodeTarget, Projection, ProjectionNode,
    QuoteTarget, UnknownDocumentFormat, content_hash, hash8,
};
pub use uri::{DocumentUri, DocumentUriError};
