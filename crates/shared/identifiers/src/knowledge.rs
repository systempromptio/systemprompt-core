//! Knowledge base identifiers.
//!
//! Spaces, documents, grants, files, upload slots and index chunks of the
//! knowledge base are UUID-backed and stored as text.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

crate::define_id!(KnowledgeSpaceId, uuid);
crate::define_id!(KnowledgeDocumentId, uuid);
crate::define_id!(KnowledgeGrantId, uuid);
crate::define_id!(KnowledgeAssetId, uuid);
crate::define_id!(KnowledgeUploadId, uuid);
crate::define_id!(KnowledgeChunkId, uuid);
