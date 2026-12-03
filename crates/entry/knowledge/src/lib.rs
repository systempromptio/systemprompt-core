//! `systemprompt-knowledge-entry`: the knowledge base entry surface.
//!
//! - [`paths`]: the route paths, shared by the server and the client.
//! - `backend`: [`backend::KnowledgeBackend`], the port the routes and the
//!   tools call, implemented over the `systemprompt-knowledge` services.
//! - `http`: the user routes under `/api/v1/knowledge` and the admin console
//!   routes under `/api/v1/knowledge/admin`, and
//!   [`extension::KnowledgeHttpExtension`] contributing both.
//! - `mcp`: the knowledge tools, typed inputs and outputs.
//! - `ai`, `job` (`server`): the embedder, answer writer and summarizer over
//!   core's AI service, and the assembly providing them, the indexer and the
//!   `knowledge` MCP toolset.
//! - `client`: [`client::KnowledgeClient`], the typed HTTP client the desktop
//!   and phone call, and [`client::fake::FakeKnowledge`] for view and host
//!   tests. It links no server crate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "server")]
pub mod ai;
#[cfg(feature = "backend")]
pub mod backend;
#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "http")]
pub mod extension;
#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "server")]
pub mod job;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod paths;
