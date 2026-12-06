//! Database access layer for the users domain.
//!
//! [`UserRepository`] holds the read and write pools and implements user CRUD,
//! sessions, and federated identity across the `user` submodule; the API-key,
//! device-cert, device push-token, banned-IP, rate-limit-bucket and session
//! repositories live alongside it. Mutating
//! operations take typed parameter structs ([`UpdateUserParams`],
//! [`CreateApiKeyParams`], [`EnrollDeviceCertParams`],
//! [`UpsertDevicePushTokenParams`], [`BanIpParams`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod api_key;
mod api_key_session;
mod banned_ip;
mod credential_inventory;
mod device_cert;
mod device_key;
mod device_push;
mod federated_identity;
mod rate_limit_bucket;
mod role_directory;
mod session;
mod session_traffic;
mod sso_login_events;
pub(crate) mod user;

pub use api_key::{CreateApiKeyParams, EnsuredApiKeyRecord};
pub use banned_ip::{
    BanDuration, BanIpParams, BanIpWithMetadataParams, BannedIp, BannedIpRepository,
};
pub use credential_inventory::CredentialHolder;
pub use device_cert::EnrollDeviceCertParams;
pub use device_push::UpsertDevicePushTokenParams;
pub(crate) use device_push::device_id_of;
pub use federated_identity::{IssuerRekeyOutcome, IssuerRekeyPlan, LinkedFederatedIdentity};
pub use rate_limit_bucket::UserRateLimitBucketRepository;
pub use role_directory::{UsersRoleDirectory, UsersRoleSubjectProvider};
pub use session::SessionRepository;
pub use session_traffic::SessionTrafficRollupRepository;
pub use sso_login_events::{NewSsoLoginEvent, SsoLoginEvent, SsoLoginEventRepository};
pub use user::{
    ArchiveOutcome, ArchiveParams, ArchiveState, DailyLogins, DailySignups, DeclaredUserRow,
    DeclaredUserWrite, EnsuredServiceAccount, MergeResult, NewServiceAccount, PurgeCount,
    PurgeOutcome, SessionActivity, SkippedPurge, UpdateUserParams,
};

use sqlx::PgPool;
use std::sync::Arc;
use systemprompt_database::DbPool;

const MAX_PAGE_SIZE: i64 = 100;

#[derive(Debug, Clone)]
pub struct UserRepository {
    pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
}

impl UserRepository {
    pub fn new(db: &DbPool) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        Self { pool, write_pool }
    }
}
