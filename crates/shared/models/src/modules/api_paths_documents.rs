//! [`ApiPaths`] constants for one document's routes beyond its read and its
//! comments: its bytes and pages, revisions, structured edits, life cycle,
//! sharing, access requests, public links and invites, and one folder.
//!
//! `DOCUMENT_HELD_WRITE_CHECK` is the check of a remote role's held write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::ApiPaths;

impl ApiPaths {
    pub const DOCUMENT_IMPORT: &'static str = "/api/v1/documents/import";
    pub const DOCUMENT_HELD_WRITE_CHECK: &'static str = "/api/v1/documents/held-writes/check";
    pub const DOCUMENT_CONTENT_ROUTE: &'static str = "/api/v1/documents/{document_id}/content";
    pub const DOCUMENT_EXPORT_MARKDOWN_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/export/markdown";
    pub const DOCUMENT_EXPORT_DOCX_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/export/docx";
    pub const DOCUMENT_RENDERED_ROUTE: &'static str = "/api/v1/documents/{document_id}/rendered";
    pub const DOCUMENT_PREVIEW_ROUTE: &'static str = "/api/v1/documents/{document_id}/preview";
    pub const DOCUMENT_REVISIONS_ROUTE: &'static str = "/api/v1/documents/{document_id}/revisions";
    pub const DOCUMENT_EDITS_ROUTE: &'static str = "/api/v1/documents/{document_id}/edits";
    pub const DOCUMENT_UNTRASH_ROUTE: &'static str = "/api/v1/documents/{document_id}/untrash";
    pub const DOCUMENT_COPY_ROUTE: &'static str = "/api/v1/documents/{document_id}/copy";
    pub const DOCUMENT_TRANSFER_ROUTE: &'static str = "/api/v1/documents/{document_id}/transfer";
    pub const DOCUMENT_ACCESS_ROUTE: &'static str = "/api/v1/documents/{document_id}/access";
    pub const DOCUMENT_GRANTS_ROUTE: &'static str = "/api/v1/documents/{document_id}/grants";
    pub const DOCUMENT_ACCESS_REQUESTS_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/access-requests";
    pub const DOCUMENT_ACCESS_REQUEST_GRANT_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/access-requests/{request_id}/grant";
    pub const DOCUMENT_ACCESS_REQUEST_DECLINE_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/access-requests/{request_id}/decline";
    pub const DOCUMENT_PUBLIC_LINKS_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/public-links";
    pub const DOCUMENT_PUBLIC_LINK_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/public-links/{link_id}";
    pub const DOCUMENT_INVITES_ROUTE: &'static str = "/api/v1/documents/{document_id}/invites";
    pub const DOCUMENT_INVITE_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/invites/{invite_id}";
    pub const DOCUMENT_FOLDER_ROUTE: &'static str = "/api/v1/document-folders/{folder_id}";
}
