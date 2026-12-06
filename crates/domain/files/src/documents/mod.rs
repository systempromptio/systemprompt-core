//! Shared document store: folders, documents, content-addressed revisions,
//! subject-keyed grants, locks, presence, edit sessions, codecs and templates.
//!
//! [`access`] decides who may do what ([`access::DocumentAccessService`]);
//! [`service`] is the application service ([`service::DocumentService`]) that
//! runs every operation through it, with the pure commit logic in
//! [`revision`] and [`nodes`] (stable node ids) and the AG-UI events in
//! [`events`]. [`error`] is the one error type.
//! [`blob_store`] stores revision bytes by content hash over `FileStorage`,
//! and [`jobs`] collects unreferenced blobs and expired presence rows.
//! [`models`] holds the row and request types; [`repository`] holds one
//! repository per table, built once into [`repository::DocumentRepositories`].
//! [`codecs`] holds the core [`DocumentCodec`] implementations and the
//! [`CodecRegistry`] a composition root builds once to pick the codec for each
//! format. [`templates`] holds the [`TemplateRegistry`] that merges template
//! providers with the services catalog, and the core blank templates.
//!
//! [`live`] is the document-scoped live channel (topic `document:<id>`)
//! and the awareness participants share over it; it needs no CRDT engine.
//! [`model`] holds core's engine-agnostic document models (`RichText`) and
//! the server-side validation of live updates. With the `collab` feature,
//! `collab` co-edits HTML and Markdown documents live over whichever
//! [`engine::DocumentEngine`] the composition root selects.
//! [`outline`] writes any projection as Markdown; with the `pdf` feature,
//! `pdf` renders a revision as PDF. [`DocumentFolderIdsIssuer`] issues the
//! `document-folder-ids` conferral.
//!
//! [`TemplateRegistry`]: templates::TemplateRegistry
//! [`DocumentCodec`]: systemprompt_provider_contracts::documents::DocumentCodec
//! [`CodecRegistry`]: codecs::CodecRegistry
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod access;
pub mod agents;
mod blob_adopt;
mod blob_locked;
pub mod blob_store;
mod blob_store_gc;
mod brain_access;
mod brain_content;
pub mod codecs;
#[cfg(feature = "collab")]
pub mod collab;
mod collab_events;
mod comment_events;
pub mod engine;
pub mod error;
pub mod events;
mod folders_read;
pub mod handles;
pub mod jobs;
pub mod live;
pub mod model;
pub mod models;
pub mod nodes;
mod notification_visibility;
pub mod outline;
#[cfg(feature = "pdf")]
pub mod pdf;
mod project_membership;
pub mod repository;
pub mod revision;
pub mod service;
mod sharing_events;
pub mod templates;
pub mod transient;

pub use access::{
    AccessCheck, AccessTarget, DocumentAccessRepositories, DocumentAccessService, Granted,
    MAX_SUBJECT_SEARCH, SubjectDirectory, SubjectDirectoryError, SubjectMatch, SubjectSearch,
    SubjectValidation,
};
pub use brain_access::DocumentSourceAccess;
pub use brain_content::{DocumentSourceContent, DocumentsSourceUnavailable};
pub use error::DocumentsError;
pub use events::DocumentEvents;
pub use folders_read::DocumentFolderIdsIssuer;
pub use handles::{
    DocumentsHandles, DocumentsHandlesBinder, DocumentsHandlesSlot, DocumentsUnbound, bound,
    bound_service,
};
pub use notification_visibility::DocumentVisibility;
pub use project_membership::FolderProjectMembership;
pub use service::{DocumentService, DocumentServiceParts};
