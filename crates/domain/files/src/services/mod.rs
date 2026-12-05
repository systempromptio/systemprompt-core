//! Application services for the files domain.
//!
//! Exposes the [`FileUploadService`] upload pipeline with its
//! request/validation surface, [`FileDeleteService`], which removes a file's
//! stored object together with its row, and [`FilesAiPersistenceProvider`],
//! which persists AI-generated files through the provider framework, and
//! [`FileAdminReadsService`], the reads over every owner's files, each on a
//! proven `AdminAuthority`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod admin_reads;
mod ai_provider;
mod delete;
mod upload;

pub use admin_reads::FileAdminReadsService;
pub use ai_provider::FilesAiPersistenceProvider;
pub use delete::{FileDeleteError, FileDeleteService, StoredObjectOutcome};
pub use upload::{
    FileCategory, FileUploadError, FileUploadRequest, FileUploadRequestBuilder, FileUploadService,
    FileValidationError, FileValidator, UploadedFile,
};
