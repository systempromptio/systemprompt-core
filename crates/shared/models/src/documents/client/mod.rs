//! The Drive: documents, folders, uploads, comments, revisions, structured
//! edits and the sync feed (PROTOCOL section 12).
//!
//! The user routes under `/api/v1` take the bridge JWT as bearer; the sync feed
//! under `/v1/bridge/drive` takes a short sync token traded for the device
//! token. A key the instance omits and one it sends as `null` mean the same.
//! Timestamps on the user routes are kept as the instance's strings: the Drive
//! only displays and compares them. These are a device client's readings of
//! the routes; [`crate::documents::drive`] holds the sync feed as the instance
//! writes it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod comments;
mod content;
mod documents;
mod edits;
mod errors;
mod external;
mod feed;
mod lifecycle;
mod live;
mod personal;
mod proposals;
mod thumbnails;
mod uploads;

pub use access::{
    AccessCap, CapReading, CapSource, DriveAccess, DriveAccessRequest, DriveAgentCap, DriveGrant,
    DriveGrantMade, FolderInherit, FolderInheritRequest, InheritedFrom, RequestAccessRequest,
    ShareRequest,
};
pub use comments::{
    CommentRequest, DriveAnchor, DriveComment, DriveComments, DriveOutline, DrivePeople,
    DrivePerson, MentionOption, OutlineLine, parse_outline_line,
};
pub use content::{ContentFormat, DocumentBytes, EditOutcome, RenderedPage, revision_of_etag};
pub use documents::{
    CreateDocumentRequest, CreateFolderRequest, DriveContext, DriveContextData, DriveCreated,
    DriveDetail, DriveDocument, DriveFolder, DriveListing, DriveRevision, DriveRevisions,
    DriveScope,
};
pub use edits::{DriveLanded, DriveProposal, DriveProposals, DriveProposed, EditRequest};
pub use errors::{DriveConflictDetail, DriveErrorBody};
pub use external::{
    DriveGrants, DriveInvite, DriveInviteMade, DriveInvites, DrivePublicLink, DrivePublicLinkMade,
    DrivePublicLinks, InviteRequest, PublicLinkRequest,
};
pub use feed::{
    ChangeKind, CommitMeta, CommitOutcome, FeedChange, FeedChanges, FeedEntry, FeedManifest,
    MoveRequest, TrashOutcome, TrashRequest,
};
pub use lifecycle::{
    CopyDocumentRequest, MoveTarget, TransferRequest, UpdateDocumentRequest, UpdateFolderRequest,
};
pub use live::DocumentLiveEvent;
pub use personal::PERSONAL_DOCUMENT_PREFIX;
pub use proposals::{
    DriveProposalChange, DriveProposalDetail, DriveReviewed, ProposalChangeKind, ReviewNote,
};
pub use thumbnails::{
    THUMBNAIL_EDGE_HEADER, THUMBNAIL_KIND_HEADER, THUMBNAIL_SIZE_QUERY, ThumbnailDimensions,
    ThumbnailKind, ThumbnailPlaceholder, ThumbnailSize,
};
pub use uploads::{
    DriveBlob, DriveUpload, DriveUploadPart, INLINE_UPLOAD_LIMIT, ImportBlobRequest,
    OpenUploadRequest,
};
