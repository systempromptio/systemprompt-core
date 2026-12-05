//! # systemprompt-users
//!
//! User management for the systemprompt.io AI governance platform. The crate
//! provides:
//!
//! - **6-tier RBAC** — typed `UserRole` and policy-aware promotion/demotion
//!   helpers in [`UserAdminService`].
//! - **Sessions** — lifecycle management for browser, API, and anonymous
//!   sessions including bulk-end and recent-activity queries.
//! - **API keys** — issuance, hashing, and verification via [`ApiKeyService`].
//! - **Device certificates** — enrollment and rotation via
//!   [`DeviceCertService`].
//! - **IP bans** — typed [`BannedIpRepository`] with metadata-aware queries.
//! - **Rate-limit buckets** — [`UserRateLimitBucketRepository`], the
//!   replica-shared counters behind the global per-user HTTP throttle.
//! - **Cleanup job** — purges anonymous users past the retention window.
//!
//! ## Feature flags
//!
//! | Feature | Default | Effect |
//! |---------|---------|--------|
//! | _none_  | n/a     | The crate exposes a single feature surface; all modules are compiled unconditionally. The `[package.metadata.docs.rs] all-features = true` setting is retained so future feature additions automatically appear in published docs. |
//!
//! ## Layering
//!
//! `systemprompt-users` is a **domain** crate. It depends downward on
//! `systemprompt-database`, `systemprompt-extension`, `systemprompt-models`,
//! `systemprompt-traits`, `systemprompt-provider-contracts`, and
//! `systemprompt-identifiers`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod contract;
pub mod error;
pub(crate) mod extension;
mod ip_ban_store;
pub mod jobs;
pub(crate) mod models;
mod provides;
pub(crate) mod repository;
pub mod revocations;
mod schemas;
pub(crate) mod services;

pub use extension::UsersExtension;
pub use provides::admin_bootstrap;
pub use revocations::TokenRevocationsCell;

pub use error::{Result, UserError, UserResult};
pub use models::{
    AccountKind, ApiKeyKind, ApiKeyLimits, NewApiKey, User, UserActivity, UserApiKey,
    UserCountBreakdown, UserDeviceCert, UserExport, UserRole, UserSession, UserStats, UserStatus,
    UserWithSessions, normalise_email,
};
pub use repository::{
    ArchiveOutcome, ArchiveParams, ArchiveState, BanDuration, BanIpParams, BanIpWithMetadataParams,
    BannedIp, BannedIpRepository, CreateApiKeyParams, CredentialHolder, DailyLogins, DailySignups,
    DeclaredUserRow, DeclaredUserWrite, EnrollDeviceCertParams, EnsuredApiKeyRecord,
    EnsuredServiceAccount, IssuerRekeyOutcome, IssuerRekeyPlan, LinkedFederatedIdentity,
    MergeResult, NewServiceAccount, NewSsoLoginEvent, PurgeCount, PurgeOutcome, SessionActivity,
    SessionRepository, SessionTrafficRollupRepository, SkippedPurge, SsoLoginEvent,
    SsoLoginEventRepository, UpsertDevicePushTokenParams, UserRateLimitBucketRepository,
    UserRepository, UsersRoleDirectory, UsersRoleSubjectProvider,
};
pub use services::{
    ADMIN_DEVICE_LIST_LIMIT, AdminIssuance, ApiKeyLifetime, ApiKeyService,
    DEVICE_FINGERPRINT_FOREIGN_USER, DemoteResult, DeviceCertService, DevicePushError,
    DevicePushService, EnrollDeviceCertServiceParams, EnsuredApiKey, IssueApiKeyParams,
    MAX_OS_VERSION_LEN, OUTCOME_REFUSED, OUTCOME_SUCCESS, PostgresAuthEventSink, PromoteResult,
    PurgedArchive, UpdateUserParams, UserAdminReadsService, UserAdminService,
    UserRoleAudienceResolver, UserService, UsersPushTokenDirectory, UsersServiceAccounts,
};

pub use systemprompt_models::auth::{AdminAuthority, AdminAuthorityKind};
pub use systemprompt_traits::auth::{RoleProvider, UserProvider};

pub(crate) mod sessions;
pub use sessions::{UsersAiSessionProvider, UsersGatewaySessionMint};
