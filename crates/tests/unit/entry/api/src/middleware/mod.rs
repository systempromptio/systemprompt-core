//! Unit tests for API middleware components
//!
//! Tests cover:
//! - Bot detection from user agent strings
//! - Scanner request detection from paths and user agents
//! - Trailing slash redirect logic
//! - Content negotiation accept header parsing
//! - Security headers config defaults
//! - Rate limit config construction and tier multipliers
//! - Session tracking skip logic
//! - Per-flavour context middleware admission contracts
//! - CORS error variants
//! - The restricted-role gate

mod analytics_queue;
mod authz_policy;
mod bearer_window;
mod bot_detection_functions;
mod bot_detector;
mod content_negotiation;
mod context_flavours;
mod cors_config;
mod declared_mount;
mod edge_bounds;
mod edge_keyed_limiter;
mod edge_pre_auth_limit;
mod handler_verified_mount;
mod header_source;
mod jwt_params;
mod jwt_revocation_db;
mod negotiation_middleware;
mod payload_context_source;
mod rate_limit_buckets;
mod rate_limit_memory_capacity;
mod rate_limit_memory_shards;
mod restricted_roles;
mod router_ext;
mod security_headers;
pub(crate) mod security_trace_served_by;
mod session_tracking;
mod shared_rate_scope;
mod should_redirect;
mod site_auth;
mod trailing_slash;
