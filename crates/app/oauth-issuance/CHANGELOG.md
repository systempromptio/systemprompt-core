# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Changed

- First-party tokens are issued with the algorithm of the active token key (`EdDSA` for Ed25519, RS256 for RSA), and a trusted issuer's Ed25519 key verifies its `EdDSA` tokens in the subject-token exchange.

## [0.88.0] - 2026-11-30

### Breaking

- `IssuanceError` gains `UnauthorizedClient { grant_type }`. Migrate an exhaustive `match` by adding the arm.

### Fixed

- **Security:** `client_credentials` is issued only to a client that authenticates with a secret and registered the grant. A public client, or one that did not register `client_credentials`, is refused with `unauthorized_client`.

## [0.86.0] - 2026-11-23

### Added

- A refresh of a token issued through a device link carrying a UI session is refused, and its family revoked, once the device key it was issued with is revoked or expires (`UserProvider::device_key_stands`).

## [0.85.0] - 2026-11-21

### Breaking

- `UserTokenParams` gains `session_started_at`, and `sso::mint_browser_session` takes `authenticated_at: DateTime<Utc>` before `analytics`. Migrate by passing the code's issue time (or the consumed refresh token's `session_started_at`) and the time the person signed in.
- `SsoDriver::start` takes `reauth: SsoReauth` after `return_to`, and `sso::oidc::AuthorizeParams` gains `reauth`. Migrate with `SsoReauth::default()` or the `prompt`/`max_age` the login page received.

### Added

- The OIDC provider reads the `id_token` `auth_time` claim into `ExternalIdentity::authenticated_at`, and the SSO session cookie carries it as `auth_time`, never later than the return.
- The OIDC provider sends `prompt=login` when `SsoReauth::force` is set and `max_age` when one is given (a negative value is never sent).

### Fixed

- A refresh no longer re-stamps `auth_time`: every token of the authorization-code and refresh grants carries the grant's sign-in time, for the `sp_web` client as for a UI session.

### Changed

- A UI session's absolute cap counts from the session start (the authorization code's issue) and its `auth_time` is the code's sign-in time; the two were one timestamp.

- A UI session's access lifetime and absolute cap are read from `Config::ui_session` (`security.ui_session.access_ttl_secs`, `absolute_secs`); the defaults are the former fixed 300 seconds and 12 hours.

## [0.84.0] - 2026-11-20

### Breaking

- `UserTokenParams` gains `authenticated_at` and `ui_session`, `UserTokenError` gains `UiSessionResource` and `UiSessionExpired`, and `DeclaredClient` and `ClientValue` gain `person_ui`. Migrate a struct literal by setting them.

### Added

- A declared `person_ui` client's code grant and its refreshes mint a UI session: the `ui` audience only, `ui_session`, a 300-second access token, the sign-in as `auth_time`, and a refresh token capped 12 hours after the sign-in. `DeclaredClient::validate` restricts `person_ui` to public, code-only, native-redirect, non-platform clients.

## [0.81.0] - 2026-11-12

### Breaking

- `UserTokenParams.family_id` is replaced by `refresh_token: &MintedRefreshToken` and `lineage`, `AuthCodeValidationParams` gains `refresh_token_id` and `config`, `token_exchange::validate_resource` moves to `resource::validate_resource`, and `sso::{plan_resolution, ResolutionPlan}` are removed. Migrate by calling `resource::validate_resource` and `UserProvider::resolve_federated`.
- A grant whose `resource` differs from the granted one answers `invalid_target`. Migrate by sending the same `resource` on refresh.

## [0.77.0] - 2026-11-01

### Changed

- `DriveSyncTokenService::exchange` and `DriveSyncError` (`drive_sync`) carry the Drive sync credential exchange previously inline in the API handler; rules and TTL are unchanged.

## [0.76.0] - 2026-10-29

### Fixed

- The OIDC discovery document refreshes single-flight; an expired document is served while one refresh runs.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `SubjectIdentity` gains `interaction: Option<TokenInteraction>`. Migrate struct literals by adding `interaction: None`.
- **Breaking:** `SsoProviderRegistration::factory` returns `Result<Option<Arc<dyn SsoProvider>>, SsoProviderError>`, and `SsoDriver::discover` and `SsoRouteState::build` return `Result`. An enabled provider whose configuration is unusable, or two providers with one id, fail boot. Migrate factories by returning `Ok(None)` when the provider is not configured and `Err(SsoProviderError::config(id, e))` when it is enabled but invalid.

### Added

- A generic OpenID Connect console sign-in provider (`sso::oidc`, id `oidc`): authorization code with PKCE (S256), `state` and `nonce`, discovery and JWKS fetched through the guarded outbound client.
- Token exchange and ID-JAG subject tokens from trusted issuers verify ES256 (P-256) as well as RS256 signatures.
- First-party web logins (SSO, and OAuth tokens for the `sp_web` client) mint the signed `browser_session` claim; token exchange carries the `interaction` claim.

## [0.73.0] - 2026-10-25

### Breaking

- **Breaking:** `token_exchange::subject::shared_jwks_client` is removed in favour of `JwksCache`, one JWKS client per trusted issuer owned by the `/oauth/token` route; `TokenIssuanceOrchestrator::new`, `handle_token_exchange`, `validate_subject_token`, `validate_id_jag_subject`, `validate_oidc_subject` and `issue_id_jag` take a `&JwksCache`. Migrate by building one `JwksCache::new()` where the OAuth routes are mounted.
- **Breaking:** `IdJagGrant` carries the `SigningKeys` it signs with (`IdJagGrant::keys`). Migrate by passing `ctx.signing_keys()`.
- **Breaking:** SSO request, owner, user and client message ids decode as typed identifiers. Migrate by reading the values through `as_str()`.
- `ClientCredentialsError::ConfigUnavailable`, `UserTokenError::Config` and `ConnectorGrantError::Secrets` are removed, because the config and secrets arrive as arguments; `UserTokenParams` gains `config: &Arc<Config>`. `credential::cache::token_for` is the method `TokenCache::token_for(&self, key, mint)`. Migrate by adding `config` to `UserTokenParams` literals, dropping the removed match arms, and calling `token_for` on the `TokenCache` the caller owns.

## [0.69.0] - 2026-10-15

### Fixed

- Token exchange keeps one JWKS client per trusted-issuer host allowlist for the process, so the issuer's `Cache-Control` TTL and kid-miss refetch throttle apply; an `id_token` for several audiences must name this client as `azp` (OIDC Core §3.1.3.7) and must carry `iat`.

## [0.67.0] - 2026-10-13

### Added

- `sso` module: `SsoDriver` (`StartOutcome`, `FinishOutcome`) owns state correlation, replay protection, identity policy, federated resolution, session minting and the login audit for every registered `SsoProvider`. `plan_resolution` (`ResolutionPlan`, `ResolvedUser`) orders the outcomes: federated link, verified-email link, provision, refuse. `RoleResolver` (`DirectoryOnlyRoleResolver` by default) lets a downstream merge out-of-band grants before roles are assigned; `SsoHookContext` carries what a hook sees. Registrations through `register_sso_provider!`, `register_auth_event_sink!` and `register_role_resolver!` (`SsoProviderRegistration`, `AuthEventSinkRegistration`, `RoleResolverRegistration`). Cookie binding (`BINDER_COOKIE_NAME`, `CookieSpec`, `binder_from_cookie_header`), `mint_browser_session`, `BrowserSessionSubject`, `permissions_for_roles`, `sanitize_return_to` and `SSO_STATE_TTL_SECS`.
- A crate-private repository bundle composes the SSO state, replay and login-event repositories for the driver.

### Changed

- `MintedSession::session_id` is a `SessionId`.

## [0.66.0] - 2026-10-13

### Changed

- The authorization-code and refresh grants refuse a service account (`OauthError::ServiceAccountInteractive`, `access_denied`).

## [0.63.0] - 2026-10-07

### Added

- New crate. Token issuance for `/oauth/token` moves here from `systemprompt-api`'s `routes::oauth::endpoints::token::{generation, validation, handler}`: `TokenIssuanceOrchestrator` dispatches by `grant_type`, `IssuanceError` is the typed failure (formerly the API's `TokenError`), and `TokenRequest`, `TokenResponse` and `RequestOrigin` are the grant input, issued token and request origin.
- `user_tokens::generate_tokens_by_user_id` takes `UserTokenParams { origin: RequestOrigin, .. }` and, like `resolve_user_permissions`, fails with the typed `UserTokenError`.
