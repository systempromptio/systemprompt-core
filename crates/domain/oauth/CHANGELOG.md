# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Changed

- A trusted issuer may sign with `EdDSA`; discovery's `id_token_signing_alg_values_supported` lists the algorithms of the active and staged keys.

## [0.87.0] - 2026-11-24

### Fixed

- Allow and Deny on the `/oauth/authorize` consent page are accepted from a browser. The page declared the `no-referrer` policy, under which a browser posts its form with `Origin: null`, and the endpoint answered `403` (since 0.85.0). The consent page and the passkey page now declare `same-origin`, whatever the profile's `referrer_policy`. The endpoint's `Origin` check is unchanged.

## [0.86.0] - 2026-11-23

### Added

- A device link can carry a person's UI session: `issue_device_link_code` takes a `person_ui` client's PKCE request (`DeviceLinkUiRequest`) and the browser sign-in time, refusing an undeclared client, an unregistered redirect, a non-S256 challenge and an undeclared scope. New: `OAuthRepository::{create_device_link_code, consume_device_link_code, mint_device_authorization_code, refresh_token_device_key, revoke_refresh_token_family_of}` and `repository::{DeviceLinkUiGrant, StoredUiGrant, ConsumedDeviceLink}`. Migration `028_device_link_ui_session` records the UI grant on the exchange code and the device key on refresh tokens.

## [0.85.0] - 2026-11-21

### Breaking

- `AuthCodeParams` and `MintAuthCodeParams` gain `authenticated_at`, `AuthCodeValidationResult` gains `authenticated_at`, and `RefreshTokenParams` and `ConsumedRefreshToken` gain `session_started_at`. Migrate a code mint by stating when the person signed in, and a refresh-token store by passing the code's `issued_at` or the consumed token's `session_started_at`.
- `generate_jwt` refuses a `JwtConfig` with `browser_session` or `ui_session` set and `auth_time: None` (`TokenError::SignInTimeMissing`). Migrate by setting `auth_time`.

### Added

- Migration `026` adds `oauth_auth_codes.authenticated_at` and `oauth_refresh_tokens.session_started_at` (DDL only; a row that predates them takes the migration time). A stored code's sign-in time is never later than its issue.
- Migration `027` and `schema/oauth_consents.sql` add `oauth_consents` (one row per user and client, a `TEXT[]` of scopes, cascading with the user and the client).
- `OAuthRepository::is_declared_client`, `consent_covers` and `record_consent` (an upsert that unions the scopes). Consent is read and written only for an active client that carries its declaration stamp; `record_consent` answers `false` and writes nothing for any other.
- `OAuthRepository::consent_token` and `consent_token_matches` over a `ConsentBinding`: the at-rest HMAC of the person, session and authorization request (client, redirect, scope, `state`, PKCE challenge and method, response type, resource) with an expiry of at most `CONSENT_TOKEN_TTL_SECS`, compared in constant time.
- `OAuthRepository::reauth_marker` and `verified_reauth_since` over a `ReauthBinding`: the re-authentication marker `/authorize` hands the login page, `<unix seconds>.<hmac>` under its own domain, honoured for at most `REAUTH_MARKER_TTL_SECS`; anything that does not verify yields `None`.
- `templates/consent.html` and `TemplateService::load_consent_template`.
- `ClientRepository::upsert_declared_on` deletes a client's consents when its `person_ui` changes, and `release_declared_on` deletes them.

### Fixed

- The passkey pages (`webauthn_oauth.html`, `link_passkey.html`) post the credential's binary fields as unpadded base64url strings, the only form `webauthn-rs` 0.6.2 reads; they sent byte arrays, which the finish endpoints refused with a 400.
- `TemplateService::render` escapes `{` and `}` in substituted values, so a value naming another placeholder is not expanded.

## [0.84.0] - 2026-11-20

### Breaking

- `RefreshTokenParams` gains `authenticated_at`, `ConsumedRefreshToken` gains `authenticated_at`, `AuthCodeValidationResult` gains `issued_at`, `DeclaredClientWrite` and `DeclaredClientRow` gain `person_ui`, and `JwtConfig` gains `ui_session` and `auth_time`. Migrate a struct literal by setting them.

### Added

- `ClientRepository::is_person_ui` and `OAuthRepository::is_person_ui_client`: true only for an active, still-declared client whose `person_ui` is set. Changing a declared client's `person_ui` revokes its refresh tokens. Migration `025_person_ui_clients` adds `oauth_clients.person_ui` and `oauth_refresh_tokens.authenticated_at`.

## [0.81.0] - 2026-11-12

### Breaking

- `ClientRepository::{list_paginated, count}` and `OAuthRepository::{list_clients_paginated, count_clients}` take a `ClientOwnerScope`. Migrate by passing the caller's scope.
- `validate_authorization_code` takes an `AuthCodeRedemption`, `RefreshTokenParams.family_id` is replaced by `resource` and `lineage`, `OauthError` gains `CimdTarget`, and `IdJagGrant` and `IdJagClaims` gain the upstream issuer. Migrate by building `RefreshTokenParams` with a `RefreshTokenLineage`.
- `JwtValidationProviderImpl::new` and `from_config` take a `VerificationKeyring`, and `generate_token` is removed. Migrate by minting through the API's `TokenAuthority`.

### Changed

- `webauthn-rs` is 0.6.2.

## [0.76.0] - 2026-10-29

### Breaking

- **Breaking:** `UpsertBridgeSession` and `BridgeSessionRow` gain `release_version: Option<String>` and `state` (`Option<BridgeState>` on the upsert, the stored `Option<String>` on the row). Migrate struct literals by adding `release_version: None, state: None`.

### Added

- The bridge heartbeat stores `release_version` and `state` on `bridge_sessions` (migration `023`).

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `BridgeAuthResult` gains `device_token`. Migrate struct literals by adding the field.

### Added

- OAuth clients record their declared source (migration `022_oauth_client_declared_source`), so the `identity` config plane can manage static clients.
- The `browser_session` and `interaction` claims, and the private bridge `device_token` that alone trades for the Drive sync token.

### Changed

- While `config_planes.authority.identity` is `file`, the client write paths refuse with `config_plane_file_managed`.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `EnabledHostPrefs::any_enabled_row` becomes `unknown_enabled_row`, and `admits` and `BridgeHostPrefsRepository::set_enabled` take `&InstanceHosts` instead of a host slice. Migrate by passing `ServicesConfig::instance_hosts()`.

### Changed

- A host with `external_agents.<host>.default_enabled: false` reaches only users with an explicit enabled row and never counts towards "no rows means every host".

## [0.73.0] - 2026-10-25

### Breaking

- `BridgeHostPrefsRepository::update_model_protocol_tag` rewrites a stored host-filter tag (`config migrate --data` turns the 0.72 `anthropic` tag into the `claude` client family).
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.

## [0.71.0] - 2026-10-21

### Removed

- **Breaking:** the state-binding repository (`StateBindingParams`, `StateBindingRow`, `store_state_binding`, `consume_state_binding`), the `find_*_by_redirect_uri*` client lookups, `delete_expired_state_bindings` with `OauthCleanupCounts::state_bindings`, and `token::COOKIE_MAX_AGE_SECONDS`. The `oauth_state_bindings` table is kept unused for rolling updates from 0.70.

## [0.70.0] - 2026-10-18

### Changed

- **Breaking:** `JtiRevocationCache::new`/`with_capacity` and `JtiRevocationChecker::from_repository` take a `CacheEpochs`; a process with no listening invalidation relay never trusts a cached "not revoked" answer.

### Fixed

- A token revoked while its revocation lookup was in flight is no longer cached as valid.

## [0.69.0] - 2026-10-15

### Fixed

- Disabling one bridge host keeps the user's other hosts enabled.
- `email_verified` is read as a boolean or a `"true"` / `"false"` string; anything else is `false`.

## [0.67.0] - 2026-10-13

### Added

- Migration `020_sso_state.sql`: `sso_state_bindings` (one row per started SSO login, bound to its browser cookie and return target) and `sso_replay_guard` (consumed assertion and nonce identifiers). The repositories `oauth::sso_state` and `oauth::sso_replay` implement the state binding and `ReplayGuard` for `SsoDriver` with checked queries.

### Changed

- The expired-row cleanup also deletes consumed or expired SSO state bindings and replay markers (`delete_expired_sso_states`, `delete_expired_sso_replays`); its summary gains `sso_states` and `sso_replays`.

## [0.66.0] - 2026-10-13

### Changed

- Service accounts can never obtain an interactive credential: the OAuth callback exchange, passkey registration and authentication, and bridge exchange-code issuance refuse them.

### Breaking

- `issue_bridge_exchange_code(repo, users: &dyn UserProvider, user_id)` takes the user provider so it can refuse a service account.

## [0.63.0] - 2026-10-07

### Breaking

- `OAuthRepository::{find_user_by_email, get_authenticated_user}` and `OAuthUser` are removed; users are read through `UserProvider`, and `services::load_authenticated_user(&dyn UserProvider, &UserId)` resolves a user id to an `AuthenticatedUser` (a user without permissions is refused). `issue_bridge_access` no longer takes an `OAuthRepository` and, like `exchange_bridge_session_code`, takes a `&dyn UserProvider` after the session provider.
- `AuthCodeParams::builder` is removed; build `AuthCodeParams` as a struct literal (`resource: None` when unbound).
- `OauthError` gains `AtRestHash(AtRestHashError)` (`OauthErrorKind::ServerError`); `OauthError::Config` wraps `GlobalConfigError`; the re-exported `AuthError` is `AuthRequestError`. The OAuth error taxonomy is typed and carries sources.
- `BridgeHostPrefsRepository::list_enabled` is renamed `get_enabled_prefs` and returns `EnabledHostPrefs`.
- Delegated-token generation takes `DelegatedJwtParams`; repository lookups follow the `find_`/`list_`/`get_` return-type prefixes; identifiers (`UserId`, session ids) are typed. Manifest types come from `systemprompt-manifest`.

### Changed

- Every authorization code carries an S256 challenge: minting refuses a missing challenge or another method, and redemption always compares `redirect_uri` and verifies the verifier. A client row without `is_active` is inactive.
- A successful WebAuthn assertion refreshes the stored passkey with a compare-and-swap, and a non-advancing counter is refused; migration `018_drop_webauthn_credential_counter` drops the write-only counter column. The WebAuthn service is built once at the composition root and carried in `OAuthState`; challenge expiry joins the `oauth_cleanup` job.
- Migration `019_jti_revocation_user_text` stores the revocation user id as text (`UserId` is an opaque id, not a UUID).
- `reserve_link_challenge` serialises per-user reservations with a transaction advisory lock instead of `SELECT … FROM users FOR UPDATE`.

### Fixed

- Anonymous-session reuse only returns a session owned by an anonymous user, with session and user id from one row.
- Unparseable token permissions or audiences and an empty audience list are errors; `generate_token` rejects an audience outside the first-party set.
- WebAuthn registration fails with `server_error` when the global configuration is unavailable, and the authorize form hides registration.
- A stored host preference naming an unknown host is skipped with a warning at read time and never widens a user's hosts.

### Removed

- The alias `systemprompt_oauth::OAuthConfig` (use `systemprompt_models::oauth::OAuthServerConfig`), the non-consuming `validate_refresh_token`, client analytics models, cleanup/listing duplicates of `OauthCleanupRepository`, and orphan query/seed SQL.

## [0.59.0] - 2026-09-22

### Breaking

- **Breaking:** `OauthCleanupCounts` gains `bridge_exchange_codes`; struct literals must name it.

### Added

- `oauth_cleanup` sweeps consumed and expired `bridge_exchange_codes`, which nothing deleted.

### Removed

- The plane's prefix-duplicate indexes, each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.54.0] - 2026-09-16

### Breaking

- **Breaking:** `DynamicRegistrationRequest::get_token_endpoint_auth_method` returns `OauthResult<TokenAuthMethod>`; `DynamicRegistrationResponse::client_secret` / `client_secret_expires_at` are `Option`; `CreateClientParams::client_secret_hash` is `Option<String>` and the struct gains `registration_token_hash`; `validate_client_credentials` returns the `OAuthClient`. Migrate by wrapping the hash in `Some` and passing `registration_token_hash: None`.

### Added

- `services::validation::validate_registration_redirect_uris` and `validate_client_metadata_uri` (RFC 7591 redirect and metadata URI policy), `OAuthRepository::validate_scopes_for_registration` / `validate_scopes_for_client`, and `services::registration_token` (`generate_registration_token`, `hash_registration_token`, `verify_registration_token`) with `OAuthRepository::find_registration_token_hash` over the new `oauth_clients.registration_token_hash` column (migration `016_oauth_client_registration_token`).
- `validate_redirect_uri` matches a registered loopback `http://` redirect on any port (RFC 8252 §7.3).

### Changed

- The passkey consent template shows `client_name`, the client website and the redirect host, and separates signing in from an explicit Authorize / Cancel decision.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `JwtConfig.expires_in_hours: Option<i64>` is `expires_in: chrono::Duration` (serialised as `expires_in` seconds); `IdJagGrant` and `EnterprisePrincipal` carry `email_verified: bool`. Migrate by passing `Duration::seconds(profile.jwt_access_token_expiration)` and the issuer's claim.
- **Breaking:** `SessionCreationService::new(.., session_provider: Arc<dyn SessionProvider>)` replaces the `AnalyticsProvider` argument and `with_event_publisher` / `UserEventPublisher` are removed; `issue_bridge_access(repo, &dyn SessionProvider, BridgeAccessRequest)` (built with `BridgeAccessRequest::bridge(headers, ip, &user_id)`) replaces `issue_bridge_access_with`, and the code exchange takes a `BridgeExchangeRequest { request_headers, caller_ip, code }`.

### Added

- `OauthCleanupRepository` (expired refresh tokens, authorization codes, state bindings, JTI revocations, ID-JAG replay markers) and the nightly `oauth_cleanup` job that runs it — moved out of the database crate's `CleanupRepository` and the `database_cleanup` job.

### Fixed

- Token lifetimes are computed in seconds: a `jwt_access_token_expiration` below 3600 no longer mints an already-expired anonymous JWT, and a bridge TTL under an hour no longer rounds up to one.
- An ID-JAG `email` claim is no longer treated as verified by its presence; `email_verified` is carried verbatim from the issuer (default `false`), so a token naming an existing account's email creates a fresh federated user instead of linking to it.

## [0.50.0] - 2026-09-10

### Fixed

- `CimdFetcher` builds its client through `guarded_client`, so client-metadata fetched from a URL the client itself supplies is checked against the SSRF block list at connect time and on each of the three permitted redirect hops.

## [0.48.0] - 2026-09-08

### Changed

- No functional change; the crate's `why` comments were re-cut by the comment-standards pass to state the hidden constraint and nothing else.

## [0.45.0] - 2026-09-03

### Added

- `OAuthRepository::reserve_link_challenge` reserves the single live link challenge for an account inside one transaction, handing back the existing ceremony when one is in flight for the same setup token.

### Fixed

- `WebAuthnService::start_registration_with_token` returns the same challenge and challenge id for overlapping calls with the same setup token, so the ceremony the browser completed can always be finished. Competing challenges for one account left a browser-side passkey the server never stored.

## [0.44.0] - 2026-09-02

### Added

- Passkey (WebAuthn) challenge state is stored in Postgres rather than process memory. A registration or authentication ceremony that started on one replica can now finish on another; before this it failed with an unknown challenge whenever the second request was balanced elsewhere.
- The account-link ceremony is persisted the same way, for the same reason.

### Fixed

- Auth-code, refresh-token, API-key and setup-token lookups read the primary. Reading a replica a moment after the write meant a login issued in one region was a 401 in every other until replication caught up, and a revocation stayed ineffective for as long as the replica lagged.

## [0.43.0] - 2026-09-01

### Fixed

- The bridge OAuth service keys its persisted client on the gateway that minted it. A hook token is signed by one gateway's authority and is meaningless to any other, but the cache was keyed on plugin id alone and `oauth_client.json` recorded no gateway, so repointing a bridge kept serving the previous gateway's identity.

## [0.41.0] - 2026-08-28

### Added

- `JwtConfig::client_id`. Tokens minted through the authorization-code, token-exchange and client-credentials grants carry the requesting client's id; bridge access tokens carry `ClientId::bridge()`.

## [0.40.0] - 2026-08-26

### Fixed

- `issue_bridge_access` adopts a client-supplied session id only when the session already belongs to the requesting user; otherwise a fresh session id is minted. A user switch no longer produces tokens bound to the previous account's session.

## [0.38.0] - 2026-08-25

### Added

- `OAuthRepository::mint_authorization_code` generates the code, resolves the deployment's default roles when `scope` is `None`, and stores the result, so every sign-in route mints codes the token endpoint treats identically.

## [0.28.0] - 2026-07-31

### Breaking

- **Breaking:** `IdJagClaims` and `IdJagGrant` gain a `resource` field, and `GrantType` gains a `JwtBearer` variant. A struct built by literal needs the extra initialiser (`resource: None` preserves today's behaviour); a `match` over `GrantType` needs the extra arm.

### Added

- `resolve_bound_resource` pins an exchange to the resource an ID-JAG names. The MCP Enterprise-Managed Authorization extension requires the access token to be audience-restricted to the ID-JAG's `resource` claim; without the claim an ID-JAG obtained for one MCP server could be redeemed against any other resource in the deployment's global allowlist. An ID-JAG minted without the claim leaves the choice to the request, which is both the extension's wording and what keeps ID-JAGs issued before this change redeemable.
- `link_enterprise_principal` resolves an ID-JAG's asserted identity (`EnterprisePrincipal`) to a local account (`LinkedSubject`). The linking lived in the API route layer, where "which account does this assertion map to" is not a routing decision.
- `GrantType::JwtBearer` carries `urn:ietf:params:oauth:grant-type:jwt-bearer`, the grant the extension specifies for redeeming an ID-JAG. It is not in `default_grant_types`.

### Changed

- A bridge exchange code lives 10 minutes rather than 2, sized for a person reading it off one screen and typing it into another instead of the machine round-trip of the loopback-redirect path.

## [0.24.0] - 2026-07-26

### Fixed

- The extension declares `id_jag_replay`, registering the existing `schema/id_jag_replay.sql`. The installed schema is unchanged.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** `PluginTokenService::issue` takes a `session_id: &SessionId`. It previously generated an id that was never persisted, which the governance webhook's session attestation now rejects. Migrate by writing the `user_sessions` row first and passing its id.

### Added

- `SessionCreationService::create_authenticated_session_with_ttl` mints a session row with a caller-supplied lifetime, for callers that issue their own credential. `create_authenticated_session` is unchanged and keeps using the configured access-token lifetime.

## [0.22.0] - 2026-07-20

### Breaking

- **Breaking:** the session-creating APIs — `SessionCreationService::{create_anonymous_session, create_authenticated_session, ensure_anonymous_user}`, `CreateAnonymousSessionInput`, and the bridge `issue_bridge_access` / `exchange_bridge_session_code` / `BridgeAccessRequest` — take a resolved client IP. Migrate by threading the caller IP resolved at the HTTP boundary.
- **Breaking:** `SessionCreationService::{create_anonymous_session, create_authenticated_session, ensure_anonymous_user}` and `CreateAnonymousSessionInput` take an already-extracted `&SessionAnalytics` in place of `headers` / `uri` / `caller_ip`; the service no longer calls `extract_analytics` itself. Migrate by extracting once at the request boundary and passing the reference.

### Fixed

- Anonymous and authenticated sessions record the same bot verdict the session middleware routes on. The persisted `is_bot` / `is_ai_crawler` columns previously came from a naive user-agent substring check that could contradict the curated classification used to route the very same request.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- `OauthError` gains `CimdFetch`, `InvalidClientMetadata`, and `WebAuthnConfig` variants, replacing `Internal(..)` at the CIMD validator/fetcher and WebAuthn-config sites; exhaustive matches must add arms.

### Fixed

- Client-fault CIMD errors (malformed client_id URL, unregistered redirect_uri, metadata failing validation) are classified `InvalidClientMetadata` and map to `invalid_client` (400-class) per RFC semantics instead of a 500 `server_error`. Upstream metadata fetch/parse failures (`CimdFetch`) and server WebAuthn configuration errors (`WebAuthnConfig`) remain `server_error`.

### Changed

- The load-bearing passkey transport re-casing (stored lowercase transports vs `webauthn_rs`'s case-sensitive `AuthenticatorTransport` deserialization) is isolated into documented helpers (`normalize_transport_casing`) with the exact casing map pinned by unit tests. No behavioural change.

## [0.16.1] - 2026-06-22

### Added

- ID-JAG (Identity Assertion JWT Authorization Grant) support for the Enterprise-Managed Authorization flow: `mint_id_jag` / `IdJagGrant` for the issuer role and `IdJagClaims`, `ClaimPolicy`, `validate_claims`, `validate_typ`, and `IdJagError` for the resource-server consume path.
- `OAuthRepository::consume_id_jag_jti` records an assertion's `jti` for single-use replay rejection.

## [0.16.0] - 2026-06-22

### Breaking

- Error enum tuple variants that wrapped a bare message string are now struct variants with a named `message` field; match arms and constructors change from `Error::Foo(msg)` to `Error::Foo { message: msg }`.
- The minimum supported Rust version is 1.88.

### Changed

- Over-long functions were split into focused helpers to satisfy the workspace's 75-line function ceiling. No behavioural or API change.

### Fixed

- Authorization codes are bound to the client that requested them and are rejected when redeemed by any other client.
- Replay detection logs the stored authorization-code hash instead of the raw code.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Changed

- Dynamic registration grant and response getters return `Vec<String>` infallibly, applying `["authorization_code"]` and `["code"]` defaults to absent or empty arrays. Callers remove result propagation and persist the resolved arrays.

## [0.12.0] - 2026-05-27

### Changed

- `access_control_rules` repository SQLx query cache refreshed for the `rule_type ('role','user')` narrowing in `systemprompt-security` migration `008_drop_department_acl.sql`.

## [0.11.0] - 2026-05-20

### Breaking
- `bridge_sessions.tenant_id` removed. Migration `003_drop_bridge_session_tenant.sql` drops the column; bridge OAuth flows no longer scope to a per-row tenant identifier.

### Added
- `provision_sync_oauth_client` service mints the `sys_sync` OAuth client used by `app/sync` for the `client_credentials` Service-JWT handshake.
- Per-tenant OAuth client provisioning, supporting the deployment-plane tenancy model now that runtime tenancy is gone from the gateway and bridge paths.

### Changed
- Long rustdoc paragraphs in module headers split for readability; no API change.

## [0.9.2] - 2026-05-14

### Added

- `BridgeSessionRepository` (`upsert`, `list_active`, `list_active_for_user`, `delete_stale`) backed by the new `bridge_sessions` table; powers `/v1/bridge/heartbeat` and `systemprompt admin bridge list`.
- `BridgeHostPrefsRepository` for per-host bridge enable/disable state.
- `setup_token` repository with `SetupTokenPurpose`, `SetupTokenRecord`, and `TokenValidationResult` for bootstrap and admin flows.

### Changed

- **Breaking:** Renamed the `cowork` surface to `bridge`. Migrate by replacing `issue_cowork_access` with `issue_bridge_access`, `issue_cowork_access_with` with `issue_bridge_access_with`, `issue_cowork_exchange_code` with `issue_bridge_exchange_code`, `exchange_cowork_session_code` with `exchange_bridge_session_code`, `CoworkAuthResult` with `BridgeAuthResult`, `CoworkExchangeCode` with `BridgeExchangeCode`, and `create_cowork_exchange_code` / `consume_cowork_exchange_code` with their `bridge_*` equivalents.
- **Breaking:** Renamed the `cowork_exchange_codes` table to `bridge_exchange_codes` with matching index renames; the idempotent `MIGRATION_002_RENAME_COWORK_TO_BRIDGE` on `OauthExtension` performs the rename in place at next bootstrap.

## [0.4.3] - 2026-04-29

### Changed

- **Breaking:** `issue_cowork_access_with` now mints `audience: vec![JwtAudience::Cowork]` instead of `JwtAudience::Api`. Migrate by adding `JwtAudience::Cowork` to validators that previously accepted cowork tokens on generic API endpoints.

## [0.2.0] - 2026-04-15

### Removed

- **Breaking:** Removed `JwtAuthProvider`, `JwtAuthorizationProvider`, and `TraitBasedAuthService` along with `src/services/auth_provider.rs` and the corresponding re-exports from `lib.rs` and `services/mod.rs`. Migrate by using `JwtValidationProviderImpl` for token validation and `JwtClaims::get_permissions()` for permission checks.

## [0.1.18] - 2026-03-27

### Changed

- Upgraded the crate to the Rust 2024 edition.

### Removed

- Removed the TUI client seed SQL files.

## [0.1.7] - 2026-03-05

### Changed

- Regenerated the SQLx offline query cache.

## [0.1.6] - 2026-02-18

### Fixed

- Fixed formatting of the chained method call in `matches_relative_uri`.

## [0.1.5] - 2026-02-11

### Changed

- Switched the OAuth login page to a fullscreen mobile layout (100dvh, no border-radius) and a 480px desktop container.
- Added responsive breakpoints at 480px and 768px with touch-friendly button sizing.
- Made the "Create New Passkey" button and divider conditionally hidden via the `{register_class}` template variable.
- Wired registration visibility to `Config.allow_registration` (sourced from profile `security.allow_registration`).

## [0.1.4] - 2026-02-04

### Added

- Added RFC 8707 Resource Indicators support for MCP OAuth 2.1 compliance.
- Added a `resource` column to `oauth_auth_codes` with the accompanying migration.
- Added the `AuthCodeValidationResult` struct for richer auth-code validation responses.
- Added the `AuthCodeParamsBuilder::with_resource()` builder method.
- Added the `JwtConfig.resource` field for resource-scoped token generation.

### Changed

- **Breaking:** `validate_authorization_code()` now returns `AuthCodeValidationResult` instead of a tuple. Migrate by destructuring the struct fields in place of the previous tuple positions.
- Extended `JwtAudience` with a `Resource(String)` variant for RFC 8707 audience binding.
- Token generation now adds the resource URI to the JWT audience claim when present.

## [0.1.2] - 2026-02-03

### Changed

- Regenerated the SQLx offline query cache.

## [0.1.1] - 2026-02-03

### Added

- Added the `SessionCreationError` typed error enum for session-creation failures.

### Fixed

- Validated user existence before creating an authenticated session to prevent FK constraint violations.

## [0.1.0] - 2026-02-02

### Changed

- First stable release; aligned the crate version with the rest of the workspace at 0.1.0.

## [0.0.13] - 2026-01-27

### Changed

- Version bump for workspace consistency.

## [0.0.11] - 2026-01-26

### Added

- Added the `fingerprint_hash` field to `AnonymousSessionInfo` for session tracking.

## [0.0.3] - 2026-01-22

### Added

- Added the migration system infrastructure.

### Fixed

- Fixed schema validation for VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed

- Implemented the distributed schema registration pattern; each domain crate now owns its SQL schemas via the `Extension` trait.

### Removed

- Removed centralised module loaders from `systemprompt-loader`.

### Fixed

- Fixed `include_str!` paths that pointed outside the crate directory so the crate compiles standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added

- Initial release.
