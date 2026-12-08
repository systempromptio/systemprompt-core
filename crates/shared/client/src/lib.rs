//! HTTP API client for systemprompt.io deployments.
//!
//! [`SystempromptClient`] wraps a pre-configured [`reqwest::Client`] and a
//! small set of typed methods for the routes documented in
//! `systemprompt-models::ApiPaths`. [`RemoteCliExecutor`] streams remote CLI
//! command output over server-sent events into a caller-supplied
//! [`OutputSink`]. All errors flow through the [`ClientError`] enum.
//!
//! [`guarded_client`] builds the SSRF-guarded outbound `reqwest::Client` every
//! caller-influenced destination must use: parse-time validation lives in
//! `systemprompt_models::net`, and [`GuardedResolver`] re-applies the block
//! list at connect time on every DNS answer and redirect hop.
//!
//! # Feature flags
//!
//! This crate has no feature flags. `[package.metadata.docs.rs] all-features`
//! is set so future additions render on docs.rs without further changes.
//!
//! # Example
//!
//! ```no_run
//! use systemprompt_client::SystempromptClient;
//!
//! # async fn run() -> systemprompt_client::ClientResult<()> {
//! let client = SystempromptClient::new("https://api.example.com")?;
//! let healthy = client.check_health().await;
//! assert!(healthy);
//! # Ok(()) }
//! ```
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agents;
mod approvals;
mod brain;
mod client;
mod documents;
mod error;
mod governance;
pub mod guarded;
mod models;
mod notifications;
mod phone;
mod remote_cli;
mod runs;
mod streams;
mod tls;

pub use client::SystempromptClient;
pub use documents::{
    DocumentImport, DocumentListing, DocumentLiveStream, PageView, PersonDocumentStream,
    admit as admit_attachment,
};
pub use error::{ClientError, ClientResult};
pub use guarded::{
    DEFAULT_MAX_REDIRECTS, GuardedClient, GuardedClientConfig, GuardedConnectError,
    GuardedResolver, UntrustedClientConfig, guarded_client, guarded_client_builder,
};
pub use phone::{
    LimitRefusal, PhoneClient, PhoneError, PhoneResult, ProtocolFailure, Refusal, TransportFailure,
};
pub use remote_cli::{OutputSink, RemoteCliExecutor, RemoteCliRequest};
pub use streams::{SessionStream, StreamPolicy};
pub use tls::{CertificateRefusal, certificate_refusal};
