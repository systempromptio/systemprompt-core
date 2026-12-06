//! The users member: its schemas and migrations, the IP-ban store, the
//! session store (`DynSessionStore`) **sealed** (it creates a session for any
//! user and revokes all of a user's sessions, so only kernel code and provide
//! fns read it: the API's session, sign-in and JWT paths), the open session
//! telemetry view (`DynSessionTelemetry`: the bot, fingerprint, counter and
//! geo operations the analytics member and the request-analytics middleware
//! use, with no create, revoke or end), the user-role audience resolver the
//! notifications and brain slots append as a core default (`CoreSeam<dyn
//! NotificationAudienceResolver, RoleAudience>`), its four maintenance jobs
//! (one runs the `SessionClassifierSlot` entries), the drainer of its
//! `user_session_activity` projection, the `user_sessions` purge,
//! the role directory governance's `RoleDirectorySlot` holds, the `role`
//! subject-attribute provider, and the purge of its own user-keyed tables a
//! user delete clears. It also provides the AI session provider
//! (`DynAiSessionProvider`) **sealed**: it creates and meters a session for any
//! user it is handed, so only the `ai` member's provide reads it. The gateway
//! session mint (`DynGatewaySessionMint`) is sealed and conferred on
//! `gateway-http`. The sign-in session view (`DynSignInSessions`: create a
//! session for a sign-in, find or attest one, revoke one or all of a user's,
//! mark one converted) is sealed and conferred on `identity-http`. The request
//! authenticator (`DynRequestAuthenticator`) is
//! open: it verifies a request against the kernel's verification keyring, the
//! issuer, the user and session rows and the token revocation cell this member
//! declares (`TokenRevocationsCell`, bound by the kernel to the oauth
//! member's store), and exposes no create, revoke or mint; with no store bound
//! every token id is refused. The
//! per-user rate-limit windows (`DynRateLimitBuckets`) are open: they charge
//! one hit and read back the window's count, with no reset or prune. The push
//! token directory (`DynPushTokenDirectory`: every live token of a user's
//! unrevoked devices, and the removal of one) is **sealed**, since a token is
//! the address a push reaches a device at: the notification channels read it
//! in their factories. The device push service (`Arc<DevicePushService>`) is
//! open: it writes and removes a token only for the active device a caller
//! proves by its enrolment fingerprint. The estate-wide reads
//! (`Arc<UserAdminReadsService>`: user lists, searches, counts, statistics
//! and device records without their tokens) are open, and each method
//! requires an `AdminAuthority`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::NotificationAudienceResolver;
use systemprompt_extension::notifications::DynPushTokenDirectory;
use systemprompt_extension::prelude::*;
use systemprompt_governance::authz::SharedRoleDirectory;
use systemprompt_governance::contract::RoleDirectorySlot;
use systemprompt_traits::authz::SubjectAttributeProvider;
use systemprompt_traits::core_seam::RoleAudience;
use systemprompt_traits::{
    CoreSeam, DynIpBanStore, DynSessionStore, DynSessionTelemetry, DynSessionUsageCounters,
};

use crate::jobs::{
    CleanupAnonymousUsersJob, CleanupInactiveSessionsJob, UserRateLimitPruneJob,
    UserSessionActivityRollupJob,
};
use crate::repository::{
    BannedIpRepository, SessionRepository, UserRepository, UsersRoleDirectory,
    UsersRoleSubjectProvider,
};
use crate::schemas::schemas;
use crate::services::{
    DevicePushService, UserAdminReadsService, UserRoleAudienceResolver, UsersPushTokenDirectory,
};

const GATEWAY_SESSION_MINT_ROW: ConferralName = ConferralName::new("gateway-session-mint");
const IDENTITY_SIGN_IN_SESSIONS_ROW: ConferralName =
    ConferralName::new("identity-sign-in-sessions");

type RoleAudienceSeam = CoreSeam<dyn NotificationAudienceResolver, RoleAudience>;

#[derive(Debug, Clone, Copy, Default)]
pub struct UsersExtension;

impl Extension for UsersExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "users",
            name: "Users",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        for schema in schemas() {
            c.schema(schema);
        }
        user_purges(c);
        crate::jobs::retention::contribute(c);
        c.migrations(extension_migrations!())
            .admin_bootstrap(crate::provides::admin_bootstrap)
            .late_cell::<crate::TokenRevocationsCell>()
            .provide(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let bans: DynIpBanStore = Arc::new(BannedIpRepository::new(&db));
                Ok(bans)
            })
            .provide_sealed(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let sessions: DynSessionStore = Arc::new(SessionRepository::new(&db));
                Ok(sessions)
            })
            .provide(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let telemetry: DynSessionTelemetry = Arc::new(SessionRepository::new(&db));
                Ok(telemetry)
            })
            .provide_sealed(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let sessions: systemprompt_traits::DynAiSessionProvider = Arc::new(
                    crate::UsersAiSessionProvider::from_repository(SessionRepository::new(&db)),
                );
                Ok(sessions)
            })
            .provide_conferred(
                GATEWAY_SESSION_MINT_ROW,
                crate::provides::gateway_session_mint,
            )
            .provide_conferred(
                IDENTITY_SIGN_IN_SESSIONS_ROW,
                crate::provides::sign_in_sessions,
            )
            .provide_sealed(push_token_directory)
            .provide(device_push_service)
            .provide(admin_reads_service)
            .provide(crate::provides::request_authenticator)
            .provide(crate::provides::rate_limit_buckets)
            .provide(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let usage: DynSessionUsageCounters = Arc::new(SessionRepository::new(&db));
                Ok(usage)
            })
            .provide(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let resolver: Arc<dyn NotificationAudienceResolver> = Arc::new(
                    UserRoleAudienceResolver::new(Arc::new(UserRepository::new(&db))),
                );
                Ok(RoleAudienceSeam::new(resolver))
            })
            .subject_attributes(|r: &Resolved<'_>| {
                let db = r.get::<DbPool>()?;
                let provider: Arc<dyn SubjectAttributeProvider> =
                    Arc::new(UsersRoleSubjectProvider::new(db.write_pool()));
                Ok(provider)
            })
            .job(UserRateLimitPruneJob)
            .provide_sealed(crate::provides::user_retention)
            .provide_sealed(crate::provides::service_accounts)
            .provide_sealed_after_governance(crate::provides::user_provider)
            .job(CleanupAnonymousUsersJob)
            .job(CleanupInactiveSessionsJob)
            .job(UserSessionActivityRollupJob)
            .job(crate::jobs::SessionClassifierJob);
        c.slot::<RoleDirectorySlot>().directory(|r: &Resolved<'_>| {
            let db = r.get::<DbPool>()?;
            let directory: SharedRoleDirectory = UsersRoleDirectory::shared(db.write_pool());
            Ok(directory)
        });
        Ok(())
    }
}

fn user_purges(c: &mut Contributions<'_>) {
    for table in [
        "user_rate_limit_buckets",
        "sso_login_events",
        "user_device_push_tokens",
    ] {
        c.user_purge(UserPurgeTable {
            table,
            column: "user_id",
            predicate: None,
        });
    }
}

fn device_push_service(r: &Resolved<'_>) -> Result<Arc<DevicePushService>, ProvideError> {
    let db = r.get::<DbPool>()?;
    Ok(Arc::new(DevicePushService::new(Arc::new(
        UserRepository::new(&db),
    ))))
}

fn admin_reads_service(r: &Resolved<'_>) -> Result<Arc<UserAdminReadsService>, ProvideError> {
    let db = r.get::<DbPool>()?;
    Ok(Arc::new(UserAdminReadsService::new(Arc::new(
        UserRepository::new(&db),
    ))))
}

fn push_token_directory(r: &Resolved<'_>) -> Result<DynPushTokenDirectory, ProvideError> {
    let db = r.get::<DbPool>()?;
    let directory: DynPushTokenDirectory = Arc::new(UsersPushTokenDirectory::new(Arc::new(
        UserRepository::new(&db),
    )));
    Ok(directory)
}
