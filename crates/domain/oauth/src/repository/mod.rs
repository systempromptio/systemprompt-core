//! Persistence repositories backing the OAuth domain (clients, codes, tokens,
//! `WebAuthn` credentials).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bridge_host_prefs;
pub mod bridge_session;
pub mod cleanup;
pub mod client;
pub mod exchange_code;
pub mod oauth;
pub mod revocations;
pub mod setup_token;
pub mod webauthn;
pub mod webauthn_challenge;

pub use bridge_host_prefs::{BridgeHostPrefsRepository, EnabledHostPrefs, HostPrefWrite};
pub use bridge_session::{BridgeSessionRepository, BridgeSessionRow, UpsertBridgeSession};
pub use cleanup::{OauthCleanupCounts, OauthCleanupRepository};
pub use client::{
    ClientOwnerScope, ClientRepository, CreateClientParams, DeclaredClientRow, DeclaredClientWrite,
    UpdateClientParams,
};
pub use exchange_code::{
    ConsumedDeviceLink, CreateExchangeCodeParams, DeviceLinkUiGrant, PendingExchangeCode,
    StoredUiGrant,
};
pub use oauth::{
    AuthCodeParams, AuthCodeRedemption, AuthCodeValidationResult, CONSENT_TOKEN_TTL_SECS,
    ConsentBinding, MintAuthCodeParams, OAuthRepository, PostgresReplayGuard,
    REAUTH_MARKER_TTL_SECS, ReauthBinding, RefreshTokenLineage, RefreshTokenParams, SsoStateParams,
    SsoStateRow,
};
pub use revocations::{JtiRevocationCache, JtiRevocationChecker};
pub use setup_token::{
    CreateSetupTokenParams, SetupTokenPurpose, SetupTokenRecord, TokenValidationResult,
};
pub use webauthn::{WebAuthnCredential, WebAuthnCredentialParams};
pub use webauthn_challenge::{
    ConsumedChallenge, LinkChallengeReservation, ReserveLinkChallengeParams, StoreChallengeParams,
    WebAuthnChallengeKind,
};

use systemprompt_database::DbPool;

/// Bundle of the OAuth-domain repositories, constructed once at a composition
/// root and cloned by consumers.
#[derive(Debug, Clone)]
pub struct OAuthRepositories {
    pub oauth: OAuthRepository,
    pub bridge_host_prefs: BridgeHostPrefsRepository,
    pub bridge_sessions: BridgeSessionRepository,
}

impl OAuthRepositories {
    pub fn new(db: &DbPool, pepper: std::sync::Arc<str>) -> Self {
        Self {
            oauth: OAuthRepository::new(db, pepper),
            bridge_host_prefs: BridgeHostPrefsRepository::new(db),
            bridge_sessions: BridgeSessionRepository::new(db),
        }
    }
}
