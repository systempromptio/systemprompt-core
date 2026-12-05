//! Live pages: the capabilities an HTML document declares and the wire shapes
//! of the broker that runs its MCP tool calls as the person viewing it.
//!
//! [`manifest`] is the declaration in the artifact runtime contract's shape,
//! [`policy`] the operator's allow-list of servers and tools, [`cache`] a
//! read's freshness rules and call identity, [`refusal`] the stable error
//! keys a page's runtime switches on, and [`wire`] the request and answer
//! bodies of each route.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod cache;
pub mod manifest;
pub mod policy;
pub mod refusal;
pub mod wire;

pub use cache::{CacheOption, CacheTuning, Freshness, input_hash, schema_digest};
pub use manifest::{
    ArtifactDeclaration, CONTRACT_VERSION, Capabilities, DeclarationRefused, McpDeclaration,
    ServerDeclaration, UserDeclaration, UserScope, is_name,
};
pub use policy::{LivePagesPolicy, LivePagesPolicyError};
pub use refusal::{LivePageCode, LivePageRefusalBody};
pub use wire::{
    ApprovalGrant, ApproveRequest, CallRequest, ConsentDecision, ConsentState, DecideRequest,
    LivePageManifestView, LivePagePermissions, LivePageViewer, PublishRequest, Published,
    ServerName,
};
