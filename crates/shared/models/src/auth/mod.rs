//! Authentication and authorization value types.
//!
//! JWT and cloud claim shapes, the [`AuthenticatedUser`] request
//! identity, [`Permission`] parsing, base role definitions, and the
//! OAuth/PKCE enums (`ResponseType`, `PkceMethod`), and the
//! [`RequestActor`] a bearer credential acts as. `GrantType` lives
//! in `systemprompt_oauth` since it carries RFC 8693 token-exchange.
//! Public functions return [`AuthRequestError`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod actor;
pub mod claims;
pub mod cloud_claims;
pub mod enums;
pub mod mcp_hop;
pub mod permission;
pub mod purpose;
pub mod roles;
pub mod token_authority;
pub mod types;

pub use actor::{RequestActor, UNNAMED_AGENT, agent_name, bearer_actor};
pub use claims::{
    ActClaim, CustomClaims, JwtClaims, MAX_ACT_CHAIN_DEPTH, RegisteredClaims, TokenInteraction,
};
pub use cloud_claims::CloudAuthClaims;
pub use enums::{
    AccountKind, JwtAudience, RateLimitTier, TokenType, UserRole, UserStatus, UserType,
};
pub use mcp_hop::{
    MCP_HOP_MAX_LIFETIME, MCP_HOP_TOKEN_TYPE, MCP_HOP_TTL, McpHopClaims, McpHopIdentity,
    mcp_hop_audience,
};
pub use permission::{
    Permission, parse_permissions, parse_roles, permissions_to_string, roles_to_string,
    validate_required_scopes,
};
pub use purpose::{
    CORE_PURPOSE_FAMILIES, DOCUMENT_DOWNLOAD_PURPOSE, DOCUMENT_UPLOAD_DOWNLOAD_PURPOSE,
    DOCUMENT_UPLOAD_PURPOSE, IssuablePurposes, MAX_PURPOSE_BYTES, PurposePattern,
    PurposePatternError,
};
pub use roles::BaseRoles;
pub use token_authority::{TokenAuthority, TokenError, TokenResult, UserJwtRequest};
pub use types::{AuthRequestError, AuthenticatedUser, BEARER_PREFIX, PkceMethod, ResponseType};
