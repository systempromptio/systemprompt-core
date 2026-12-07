//! Unit tests for systemprompt-client crate
//!
//! Tests cover:
//! - ClientError creation, variants, and is_retryable logic
//! - SystempromptClient construction, token management, and API methods
//! - HTTP request handling (GET, POST, PUT, DELETE)
//! - Error response parsing and network error handling
//! - PhoneClient::list_models over GET /v1/models
//! - Remote CLI execution over SSE (RemoteCliExecutor + OutputSink)

#[cfg(test)]
mod client;
#[cfg(test)]
mod documents_proposals;
#[cfg(test)]
mod documents_sharing;
#[cfg(test)]
mod error;
#[cfg(test)]
mod guarded;
#[cfg(test)]
mod guarded_policy;
#[cfg(test)]
mod http;
#[cfg(test)]
mod models;
#[cfg(test)]
mod remote_cli;
