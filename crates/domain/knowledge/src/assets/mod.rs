//! The files of the knowledge base's documents: images and attachments.
//!
//! The bytes go to core's file storage under [`service::STORAGE_PREFIX`],
//! addressed by their SHA-256 so each distinct file is stored once; the
//! knowledge store keeps only the reference ([`store`]). Markdown names a file
//! `asset://<id>` and never holds a URL ([`markdown`]). The type of a file is
//! read from its bytes ([`sniff`]), uploads are held to typed [`limits`], and
//! [`service::AssetService`] checks the reader's access on every read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod limits;
pub mod markdown;
pub mod service;
pub mod sniff;
pub mod store;
