# Changelog

## [Unreleased]

### Breaking

- `TokenPublicKey::Rsa`, `Jwk::from_rsa_public_key` and the RSA and PKCS#8 sources of `KeyError` carry the types of `rsa` 0.10. Migrate by moving to `rsa` 0.10, where the key types are `PublicKey` and `PrivateKey`. An RSA key under 1024 bits is refused.

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Breaking

- `RsaSigningKey` and `DEFAULT_RSA_BITS` are removed in favour of `TokenSigningKey` (RSA or Ed25519); `encode_rs256`/`decode_rs256_claims` are renamed `encode_first_party`/`decode_first_party_claims`; `decoding_key_for_kid*` become `key_for_kid*` returning the bound `SigningAlgorithm`; `Jwk` gains `crv`/`x` with optional `n`/`e`; `VerificationKey` gains `Okp`; `manifest_signing::key_id_for_pubkey` moves to `systemprompt_models`. Migrate as listed in the root CHANGELOG.

### Security

- A first-party token's algorithm follows the key its `kid` resolves to; HS256, `none` and an RS256/EdDSA swap cannot verify.
- An issuer `OKP` key is admitted only with a 32-byte `x` and pinned to `EdDSA`.

## [0.85.0] - 2026-11-21

### Breaking

- `user_claims` and `DeploymentTokenAuthority::mint_user_jwt` return `TokenError::SignInTimeMissing` for a request with `browser_session` or `ui_session` set and `auth_time: None`; the sign-in time was defaulted to now. Migrate by setting `UserJwtRequest::auth_time`.

## [0.84.0] - 2026-11-20

### Breaking

- `JwtUserContext` gains `ui_session` and `auth_time`, and `AuthError` gains `UiSessionShape`. Migrate a struct literal with `ui_session: false` and the token's `auth_time`, and add the match arm.

### Security

- `decode_rs256_claims` refuses a token whose `ui_session` claim or `ui` audience is not exactly the UI-session shape, and `user_claims` refuses to mint one; `user_claims` takes the request's `auth_time` (never later than now).

## [0.81.0] - 2026-11-12

### Breaking

- `decode_rs256_claims`, `decode_session_claims`, `extract_user_context`, `AuthValidationService::new` and `AgentOAuthState::new` take a `&VerificationKeyring`, and `SigningKeys::decoding_key` is removed. Migrate by passing the keyring from `TokenVerificationKeys`.
- `ProviderCredential` and `CredentialKind` gain `GoogleWorkloadIdentity`. Migrate by adding the match arms.
- `sign_claims` refuses a missing or over-long `exp` (`TokenError::ClaimsExpiry`), and `AuthError`, `JwtError`, `KeyError` and `SigningKeysError` gain variants. Migrate by setting an `exp` within `MAX_TOKEN_LIFETIME` and adding the match arms.

### Added

- Signing keys stage and promote with a verification overlap; `TokenAuthority::{mint_mcp_hop, verify_mcp_hop}`, `VerifyingTokenAuthority`, and `google::{MetadataIdentity, DEFAULT_METADATA_TOKEN_URL}`.

## [0.76.0] - 2026-10-29

### Fixed

- JWKS refreshes are single-flight per issuer: concurrent misses queue on one fetch and re-read the cache.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `Jwk` and `Jwks` are publish-only; an issuer's key set is read as `VerificationKeySet`, and `JwksClient::fetch`/`fetch_at` return `VerificationKey` (`Rsa` or P-256 `Ec`). A token verifies only when its header `alg` equals the key's algorithm.
- **Breaking:** `CustomClaims`, `UserJwtRequest`, `JwtConfig` and `JwtUserContext` gain `browser_session` and `interaction`; `AuthContext` gains `cookie_transport`. Migrate struct literals with `browser_session: false` and `interaction: None`.

## [0.73.0] - 2026-10-25

### Breaking

- `ProviderCredential::bearer` takes a `TokenCacheKey` (`TokenCacheKey::platform(&CredentialId)`, `TokenCacheKey::personal(&CredentialId, &UserId)`) instead of a string, so minted tokens are cached per catalog credential: every endpoint of one credential shares a token and two credentials never do.
- `RateWindow`, `DeploymentService`, `McpClient`, `McpDeploymentProviderImpl`, `ProcessService`, `FilterSystemFields` and `JsonEventFormat` no longer implement `Copy`, and `OutboundCtx`, `ServiceAccountTokens`, `StreamEvent`, `ImageProviderParams`, `ProviderClientParams`, `UpstreamTarget`, `McpClient`, `ProcessService`, `JwtTokenValidator`, `JwtValidationProviderImpl` and `HookTokenValidator` are no longer `UnwindSafe` or `RefUnwindSafe`, because they hold the injected config, token authority, token cache or spawner handles. Migrate by cloning where a copy was implied, and by wrapping in `AssertUnwindSafe` where one crosses `catch_unwind`.
- `ClientCredentialsError::ConfigUnavailable`, `UserTokenError::Config` and `ConnectorGrantError::Secrets` are removed, because the config and secrets arrive as arguments; `UserTokenParams` gains `config: &Arc<Config>`. `credential::cache::token_for` is the method `TokenCache::token_for(&self, key, mint)`. Migrate by adding `config` to `UserTokenParams` literals, dropping the removed match arms, and calling `token_for` on the `TokenCache` the caller owns.

## [0.71.0] - 2026-10-18

### Removed

- **Breaking:** the `authz` and `policy` modules, `CompositeAuthzHook` and the `register_{authz_hook,governance_policy,role_directory,subject_attribute_provider}!` macros are in `systemprompt-governance`. Migrate by depending on it and changing the import paths.

## [0.70.0] - 2026-10-18

### Added

- Shared rate-window counter used by the `rate_limit` policy and gateway `rate_windows`.

### Changed

- **Breaking:** `ChainIndexCache::new`, `RuleBasedHook::new` and `build_authz_hook` take a `CacheEpochs`.
- The `rate_limit` policy counts a fixed window in Postgres shared by every replica and fails closed when the counter is unavailable.

### Fixed

- Expired rate-window rows are pruned on every charging path.

## [0.69.0] - 2026-10-15

### Fixed

- A JWK without `alg` is accepted (the token header pins the algorithm); `use` and `key_ops` restrict a key per RFC 7517; `Cache-Control` on a JWKS is honoured per RFC 9111; tokens with a `crit` header are refused; `expires_in` is read as a number or a numeric string.

## [0.68.0] - 2026-10-14

### Added

- `PolicyContext::roles`: the caller's roles, read by the built-in policies.
- `scope_check` `role_gated: [{ prefix, contains?, roles }]`: a covered tool is refused unless the caller is admin or holds one of the rule's roles.
- `tool_blocklist` `role_exemptions` (same shape): a blocked tool a rule covers is allowed to a caller holding one of its roles.

### Breaking

- `PolicyContext` gains `roles: &[String]`; struct literals must name it.

## [0.66.0] - 2026-10-13

### Added

- `connector_grant`: `client_credentials` and `app_installation` machine grants for MCP connectors, cached until shortly before expiry.
- The JWT `purpose` claim, read into `JwtUserContext::purpose` and copied into the request context.
- Header-only scope dimensions (`SubjectAttributeProvider::default_attribution`).

### Breaking

- `JwtClaims`, `JwtConfig` and `JwtUserContext` gain `purpose`; struct literals must name it.

## [0.65.0] - 2026-10-09

### Changed

- An extension hook registered under `governance.authz.hook.mode: webhook` is used instead of refusing boot with `ExtensionHookButWrongMode`; the webhook `url` is ignored and one warning names the key to set to `extension`. A hook under `disabled` or `unrestricted`, and `extension` with no hook, still refuse to boot.

### Fixed

- Catalog reconciles no longer overwrite an entity's access columns. `reconcile_entities` used `ON CONFLICT DO UPDATE SET default_included, source`, resetting gateway routes to `false` so every PAT `/v1/messages` was denied after a restart. On conflict it now touches only `updated_at`, and a first insert keeps its default.

### Breaking

- `policy::record_decision_with` is new; it writes a governance decision inside the caller's admission transaction.

## [0.63.0] - 2026-10-07

### Breaking

- **Breaking:** `hmac_sha256` and `hmac_sha256_hex` return `Result<_, AtRestHashError>` and fail when the pepper is rejected as an HMAC key. Migrate by propagating the error with `?`.
- **Breaking:** `HookTokenValidator::validate_govern`/`validate_track` take `Option<&PluginId>` and `AuthError::HookPluginIdMismatch` holds `PluginId`.
- **Breaking:** `PolicyConfigurationError::Invalid` is replaced by `UnknownExemptScope`, `UnusableCondition` and `ToothlessSecretScan`; `AuthzError` adds `UnknownEntityKind`, `UnknownAccessScope` and `EmptyGatewayRouteSet`. The `rate_limit`, `tool_blocklist` and `scope_check` policy settings reject values of the wrong type at boot instead of falling back to the default.
- **Breaking:** `authz::insert_governance_decision` takes any `PgExecutor` instead of `&PgPool`.
- **Breaking:** the token authority has one write path (`authority::install`); a different key already installed fails `init()` instead of replacing it. `install_for_test` and the `ServiceAccountKey::parse` shim are removed.

### Added

- `authz::SubjectProviderSet` resolves each request's scope attribution across registered subject dimensions, and `SubjectProviderSet::verify_scope_bindings` checks an API key's scope bindings against its owner, returning `ScopeBindingError` (`UnknownDimension` → 400, `NotAMember` → 403).
- `RuleType::extension_static` mints an extension rule type from a literal slug in a `const`.

### Changed

- The main-API validator pins the deployment issuer and enforces the act-chain depth limit through `decode_session_claims`; the dead `validate_exp`/`validate_nbf` knobs are removed. JWKS discovery keeps the issuer path.
- Access-control ingestion queries live in a repository; key-material, vault, manifest-signing, credential and secret-pattern errors are typed and keep their source.

## [0.62.0] - 2026-09-25

### Changed

- At-rest sealing decodes `encryption_master_key` through `systemprompt_config::decode_master_key`.

## [0.61.0] - 2026-09-23

### Removed

- `credential::ProviderCredential::api_key` is removed; a credential is parsed from its secret with `ProviderCredential::parse`.

## [0.60.0] - 2026-09-23

### Added

- `credential::ProviderCredential::api_key` builds an API-key credential without parsing a secret.

## [0.59.0] - 2026-09-22

### Added

- `at_rest::seal` / `at_rest::open` (ChaCha20-Poly1305 under the deployment's `encryption_master_key`, a random nonce per call, lowercase hex) for a stored secret that has to be replayed upstream rather than merely matched, where a digest is no use. It is the same key and AEAD the gateway accounting journal already uses on disk, so a deployment holds one at-rest key rather than two. `AtRestCipherError` names the operator or key fault and carries neither the value nor the key.

### Fixed

- Migration `020` realigns `governance_decisions.context_id` on `trace_id`, the one identifier both sides always recorded: a pre-dispatch authz decision was audited against a context re-derived from the bridge session rather than the one it authorized — 8,784 rows on one customer dump. The table is append-only since migration `018` and the guard is a row trigger, so the backfill lifts it for its own statement and restores it in the same transaction. No decision, policy, reason or actor is touched.

### Removed

- The plane's prefix-duplicate indexes, each a strict column prefix of a non-partial covering index; the `CREATE INDEX` lines go from the base schema in the same change.

## [0.57.0] - 2026-09-19

### Breaking

- `authz::GovernanceWarningRow.user_id` is `UserId` and decodes directly from the database. Rust callers use `UserId::new` when constructing a row and `as_str()` or `to_string()` at text boundaries. Stored values and governance report grouping are unchanged.

## [0.55.0] - 2026-09-17

### Added

- `governance_decisions.tool_use_id` (migration `019_governance_decisions_tool_use_id`): `GovernanceDecisionRecord` and `AuditTarget` gain `tool_use_id: Option<_>` so a decision keeps the client `tool_use_id` it governed.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `ApprovalRepository`, `GovernanceAuditRepository::insert`, `insert_governance_decision`, `record_decision` and the governance warning queries return `systemprompt_database::RepositoryError` instead of `sqlx::Error`.
- **Breaking:** `GovernanceEngine::global()` is removed. The engine is built once at the composition root with `GovernanceEngine::from_services_root(&profile.paths.services)` and reached through `AppContext::governance()`; a missing `governance/config.yaml` still yields the warn-only defaults, a rejected one refuses the boot. Migrate by taking the engine from `AppContext`.
- **Breaking:** `DecisionAudit::context_id` is `Option<ContextId>` and `ApprovalRequest::session_id` is `Option<SessionId>`. Migrate by passing the typed ids.
- **Breaking:** `ApprovalRequest::call_id` is a `CallId`, `requested_by` a `UserId` and `approver_id` an `Option<UserId>`; `DecisionAudit::call_id` is a `CallId`; `ApprovalRepository::{find, resolve}` and `wait_for_decision` take `&CallId`. Migrate by passing the typed ids.
- **Breaking:** `build_authz_hook` takes `Arc<PgPool>` instead of `Option<Arc<PgPool>>`; the rule-based hook and the database audit sink are always composed. Migrate by passing the write pool.

### Added

- `RoleDirectory` / `register_role_directory!`: the users domain answers which roles nobody holds, so the ingestion service no longer queries the `users` table itself; without a registered directory role mentions are unverifiable and not reported.

### Changed

- Authz ingestion reads the roles YAML and probes its presence through `tokio::fs`; an unreadable path fails the reconcile instead of reading as absent.
- A `secret_scan` policy that is enabled in `enforce` mode but compiles no patterns is `ConfigRejected`; the warn-only defaults keep their empty catalog.
- `require_approval` rejects its configuration (and so the boot) on a malformed `patterns` entry, a condition without an operand its operator can use, or an unknown `exempt_scopes` value, instead of dropping the rule — a typo no longer silently removes an approval gate.
- `ManifestSigningError::KeyMissing` and `TokenAuthorityError::PathMissing` are no longer returned by `signing_key()` / the authority accessors after a successful load; the first loaded key wins.
- A credential token response whose body cannot be read is a retryable transport failure.

### Fixed

- A globally disabled governance engine (`governance.enabled: false`) no longer refuses to build over a toothless `secret_scan` block; the toothless-enforcement check applies only when the engine can enforce.

### Removed

- `ClaimedAgent` and `PrincipalSnapshot::claimed`; nothing produced the claim and it never entered a decision.

## [0.52.0] - 2026-09-14

### Breaking

- `secret_scan.patterns` is the complete installation-owned credential catalog. Each entry declares `id`, `name`, `regex`, optional `secret_capture`, optional structured-leaf `field`, and `redact_whole_value`; there is no runtime vendor table, `extra_patterns`, or `disabled_patterns`. The engine exposes its compiled `SecretScanner` so ingress evaluation, response scanning, and recovery share one catalog. `detect_secrets`, `detect_secrets_with`, `scan_str_for_secret` and `secret_findings` are removed; build a `SecretScanner` from the policy YAML instead.
- `GovernanceConfig::load` returns `Result`: a missing `governance/config.yaml` is the vendor-neutral warn-only fallback, while a file that exists but is rejected (unreadable, invalid YAML, unknown mode, invalid catalog) is `GovernanceEngineError::ConfigRejected` and the engine refuses to start. `GovernanceConfig::validate` is removed.
- `PolicyFactory` returns `Result<Box<dyn GovernancePolicy>, PolicyConfigurationError>`; a factory that rejects its entry fails `GovernanceEngine::from_config` with `InvalidPolicyConfiguration`. Extensions registering policies through `register_governance_policy!` wrap their constructor in `Ok`.
- A high-entropy token is an observation: it is recorded on the decision and no longer denies the call or is redacted on recovery. Configured patterns are the enforcement.

## [0.51.0] - 2026-09-11

### Added

- `credential`: one model for upstream-provider credentials. A stored secret is parsed once into `ProviderCredential::{Bearer, ApiKey, GoogleServiceAccount}` (`parse`, `kind`, `scope`, `bearer(cache_key)`, `fill_endpoint`); `CredentialScope { project, region, principal }` is what the credential knows about where it points, and `fill_endpoint` substitutes `{project}` / `{region}` from it or refuses an endpoint whose coordinate the credential cannot supply. `AuthHeader` / `AuthScheme` carry the header, `ApiKeySecret` redacts its `Debug`, `CredentialError` is the typed error, and `credential::cache` holds a process-wide bearer cache with the TTL clamped to a floor and ceiling (`clamp_ttl`, `token_for`).
- `google`: the RFC 7523 JWT-bearer exchange that turns a service-account key into a Google OAuth access token, moved here from the api crate so the loader can mint a token for catalog discovery. `ServiceAccountKey::parse` returns `Result<Option<Self>, CredentialError>` and `access_token` a cached `AuthHeader`.

## [0.50.0] - 2026-09-10

### Added

- `authz::reconcile::reconcile_services_authz` is the one projection of a services tree into the authz tables: the gateway-route catalog first, then `access-control/roles.yaml` against it, then every marketplace `access` block. Route ids are content-addressed, so a rule naming a route the tree no longer defines is rejected rather than materialised.
- `IngestScope` declares what one ingestion pass owns, by entity kind. A prune removes a row only when the row's source is the ingesting source *and* its entity falls inside that scope, so one services bundle cannot revoke another's grants and no pass touches what an operator authored in the dashboard.
- `manifest_signing::sign_with_seed`, `pubkey_b64_from_seed`, `verify_with_pubkey`, `canonical_manifest_bytes` and `key_id_for_pubkey` sign and verify a detached ed25519 signature over a canonicalised manifest, for publisher keys held outside the instance. The instance signing seed is not reused for them.
- Migration `018_governance_decisions_append_only` installs a `BEFORE UPDATE` trigger on `governance_decisions` that raises `restrict_violation` on every `UPDATE`, for every role including the table owner. A recorded decision is evidence of what was authorised for whom, so rewriting one is an audit-integrity failure; a backfill that genuinely must rewrite rows has to disable the trigger explicitly. `DELETE` is deliberately not blocked, because retention and erasure need it.

### Changed

- **Breaking:** `access_control_rules` carries a `source` column, mirroring `access_control_entities`. Ingestion writes `bundle:<name>` for a fetched tree and `yaml` for the baked one; dashboard writers write `dashboard`, and ingestion never updates or deletes a `dashboard`-sourced row. Existing rows migrate to `yaml`.
- Reconcile warns per rule when the role, group or project a rule names does not exist, so an inert rule is visible rather than silently granting nothing.

### Fixed

- The governance authz hook and the JWKS client build their outbound clients through `systemprompt_models::net::guarded_client`, so an issuer or hook URL whose hostname resolves into a blocked range is refused when the socket is opened rather than only when the URL is parsed. Redirects are re-checked on every hop.

## [0.49.0] - 2026-09-09

### Fixed

- A subject-attribute provider that fails now denies the request instead of contributing no attributes. `gather_subject_attributes` swallowed a provider error and returned an empty set, so a rule keyed on the missing dimension stopped matching and the decision was taken against an incomplete subject. `try_gather_subject_attributes` propagates the error and `RuleBasedHook` routes it to the fault path.

### Added

- `SubjectAttributeProvider::try_values_for`, the fallible form of `values_for`. It defaults to the infallible implementation, so existing providers are unaffected until they opt in.

## [0.48.0] - 2026-09-08

### Breaking

- **Breaking:** `GovernancePolicy::prompt_secret_findings` returns `Option<Vec<SecretFinding>>`, `None` by default, so a policy that cannot locate its findings is never offered a prompt repair. Migrate by returning `Some(findings)` from a policy that supports recovery.
- **Breaking:** `SecretPattern` gains `redact_whole_value`, marking the patterns whose match is only a credential prefix. Migrate by setting it on any hand-built `SecretPattern` literal.

### Changed

- JWKS fetches accept `http://` only for loopback hosts (RFC 8252 §8.3); all other issuers remain HTTPS-only.

### Removed

- The `test-jwks-insecure-scheme` Cargo feature.

### Added

- `PolicyContext::with_input` borrows a context with a substituted input.
- `SECRET_SCAN_ID` names the built-in secret-scan policy.
- Add located secret findings and an opt-in prompt-recovery evaluator that resumes the configured chain after verified sanitization without recharging earlier policies. Existing deny-only evaluation remains unchanged. Remove whole values for prefix-only credential patterns and custom rules when a safe secret boundary is unavailable.

## [0.47.0] - 2026-09-06

### Added

- `ChainSources` is many-to-many: `marketplaces`, and a set of owning marketplaces per plugin and per member, replace the single active marketplace. `ParentChainIndex` loads every enabled marketplace in one bulk pair of queries and enumerates one chain per owner, so query count is still independent of catalogue size.
- Marketplace `access.rules` are projected into `access_control_rules` alongside roles, one row per value in the extension subject-dimension band the rule names, honouring `access: deny`. Orphan deletion is scoped to the `(entity_id, rule_type)` pairs the config still declares. A band the config names is pruned to exactly what it names; a band it no longer mentions is left in place rather than swept up, so rows another writer owns survive. A malformed slug is rejected before the transaction opens.
- `member_attribute_floor` merges the `access.attributes` bags of every enabled marketplace that includes the entity, in marketplace-id order with first key wins, and warns on a conflicting key rather than resolving it silently. It now returns an owned map.
- the entropy detector exempts provider-signed reasoning fields at their defined JSON paths and, for generic field names, only within the corresponding reasoning block type. Vendor-specific credential patterns still scan those fields.

### Changed

- A marketplace access rule rejected for a malformed `rule_type` slug now carries `RuleType::extension`'s own message, so the error says what was wrong with the slug rather than only that it was wrong. `ingest_marketplace_access` is split into validation, orphan deletion and the per-marketplace upsert; behaviour is otherwise unchanged.

## [0.46.0] - 2026-09-04

### Added

- Governance policies take a `mode: enforce | warn`, with a top-level `governance.mode` supplying the default for every policy that does not name its own. An unrecognised value is a parse error rather than a silent fallback, because reading it either way changes what is enforced without saying so.
- `Decision::Warn` carries the same `DenyReason` the enforcing form would have, so a warn row and a deny row are directly comparable. `Decision::permits` is the predicate every enforcement point should use; matching on `Allow` alone turns warn mode back into enforcement silently. `DecisionTag::Warn` and a migration extending the `governance_decisions` CHECK constraint go with it.
- A policy in warn mode records a `ChainEntryResult::Warn` and does not halt the chain, so the audit row carries every finding on the call rather than only the first.
- `list_governance_warnings` and `list_trace_ids_with_decision` read the warn-mode rollup back for `infra logs governance report` and `trace list --decision`.

### Fixed

- entropy scanning evaluates filesystem paths per slash-separated segment. Path-shaped tokens are exempt from whole-token detection; tokens containing `+` or `=` remain eligible for base64 credential detection.

## [0.44.0] - 2026-09-02

### Added

- `resolve_instance_id` is re-exported for consumers that scope a decision to the node.

### Changed

- The authz parent-chain index is cached rather than rebuilt per decision.

### Fixed

- The chain-cache guard is released before a reload, removing a self-deadlock on the reload path.

## [0.42.0] - 2026-08-31

### Changed

- **Breaking:** `Decision::HookUnavailable` gains a `detail` field carrying the underlying failure, so an audit row can distinguish a transient database fault from a malformed rule. Every fault on this plane previously wrote a byte-identical row and the cause survived only in a log line. `serde(default)` keeps rows written before the field parsing.
- Authz resolution through the parent chain and the rule-based evaluator report why a hook was unreachable rather than collapsing the reason.

## [0.41.0] - 2026-08-28

### Added

- `AuthzRequest::actor`, `client_id` and `access_scope`: the surface the request came through (`Actor`), the OAuth client from the validated token, and the resolved tier. All three are optional on the wire so an older hook still parses a newer request; `AuthzRequest::for_actor` keeps `user_id` and `actor` in step, and `verified_agent_id` names the delegate only when the outermost `act` link is an agent.
- `governance_decisions.client_id` (nullable, indexed; migration `015`). `GovernanceDecisionRecord` gains the matching field.
- `policy::ClaimedAgent` and `PrincipalSnapshot::{client_id, claimed}`. A caller's self-reported agent id is kept in the audit blob as a claim; it is no longer an identity.
- `HeaderExtractor::extract_agent_name` falls back to `AgentName::system()` on an invalid header value rather than panicking.

### Changed

- `DbAuditSink` writes the request's actor (an MCP tool call is recorded as `actor_kind = mcp`), the verified delegate agent, the caller's access scope and the client id, instead of a bare `user` actor with `agent_id` and `agent_scope` always null.

### Removed

- `recent_decisions_for_user` and `GovernanceDecisionRow`. The only caller was the bridge's request stream, which is gone.

### Breaking

- **Breaking:** `authz::BulkKeepQuery::parents` is replaced by `chains: &ParentChainIndex`. Migrate by loading a `ParentChainIndex` from `ChainSources` and passing it to `allowed_ids`.
- **Breaking:** `authz::MarketplaceParent` and `authz::load_marketplace_parent` are removed. Migrate by `ParentChainIndex::load`, which loads the marketplace and every member plugin in four queries.
- **Breaking:** `RuleBasedHook::new` and `build_authz_hook` take a `ChainSources` value, resolved once at boot rather than a closure re-read per decision. Migrate by passing `ChainSources::from_services(&services)`, or `ChainSources::default()` where no services configuration is available.
- **Breaking:** `authz::reconcile_gateway_entities` is removed. Migrate by calling `reconcile_gateway_entities_exact`, which registers the given routes and deletes every other `gateway_route` catalog row (and, by cascade, its grants) in one transaction; skip the call when the profile has no routes.
- **Breaking:** `AccessControlRepository::delete_entities_outside` and `AccessControlRepository::upsert_entities` are removed. Migrate by `AccessControlRepository::reconcile_entities`, which upserts and prunes atomically, or `ensure_entity` for a single row.
- **Breaking:** `AccessControlIngestionService::ingest_config` and `ingest_config_from_yaml_path` take a `&RegisteredEntities`. The unchecked overloads are gone rather than kept alongside; pass `&RegisteredEntities::default()` to enforce nothing.
- **Breaking:** `ResolveInput`, `ResolveParent` and `resolve` are no longer re-exported from `authz`. Migrate to `authz::resolver::{ResolveInput, ResolveParent, resolve}`, or to `ParentChainIndex::resolve`, which applies the cascade.
- **Breaking:** `ParentChainIndex::empty` is removed. Migrate to `ParentChainIndex::default()`.

### Added

- `authz::recent_decisions_for_user` and `authz::GovernanceDecisionRow` read a user's recent `governance_decisions` back out. `call_id` is not a column — it lives inside the `evaluated_rules` audit blob — so the query filters on the indexed `user_id`/`created_at` pair and projects the id out, rather than scanning on a JSON expression.
- `authz::ParentChainIndex`, `ChainSources`, `MarketplaceSource`, `LoadedParent` and `ResolveBase` build the `entity → plugin → marketplace` parent chain once per request and resolve an entity against every plugin that owns it.
- `ChainSources::from_services` derives plugin membership and skill ownership from a `ServicesConfig`. `ChainSources::plugins` and `skill_owners` are keyed by `PluginId` and `SkillId`.
- `authz::RegisteredEntities` declares, per `EntityKind`, the complete set of ids a deployment vouches for; ingestion rejects a literal `entity_id` of an enforced kind outside that set instead of materialising a catalog row for it. Undeclared kinds keep the existing behaviour.
- `RegisteredEntities::require` returns the same rejection as an `AuthzError::Validation`, for write paths that mint catalog rows directly.
- `AccessControlRepository::ensure_entity` inserts a closed catalog row only when absent, leaving an existing row's `default_included` untouched.
- `AccessControlRepository::reconcile_entities` registers a complete id set for a kind and deletes the rest in one transaction.

### Changed

- `resolve` closes the cascade at the nearest parent that declares any rule: a ruleless skill in a plugin granted only to `admin` is denied to every other role even when the marketplace admits them. A ruleless parent stays transparent.
- `RuleBasedHook` cascades plugin and marketplace rules onto ruleless entities instead of resolving each entity in isolation, and no longer re-reads the services configuration from disk on every authorization decision.
- The `admin config` reconcile deletes `gateway_route` catalog rows the saved profile no longer produces. A per-user override on a route whose pattern is edited and then reverted is no longer restored; the resolver never consulted it under the new id.

## [0.40.0] - 2026-08-26

### Changed

- **Breaking:** `GovernedInput::Prompt` carries `(path, text)` parts, so secret-scan denials report the true source leaf. Constructed via `CanonicalRequest::flatten_parts`.

### Fixed

- The entropy backstop exonerates `sha256/384/512`-prefixed tokens only when the payload decodes to exactly the digest length — SRI hashes pass, smuggled credentials behind a digest prefix still deny. The structured-payload discriminator retries base64 after a short alphanumeric prefix.
- `entropy_from_yaml` reports unknown keys and mistyped values at error level instead of falling back to defaults.

## [0.38.0] - 2026-08-25

### Added

- `authz::EntityRef::from_kind_and_id` constructs the typed reference for an `EntityKind` and raw id string.
- `authz::EntityKind::ALL` lists every entity kind.
- `authz::allowed_ids` and `BulkKeepQuery` resolve every entity a subject may see in two queries instead of one per entity, and `AccessControlRepository::list_entities_bulk` backs them.
- `authz::SubjectRef` is the subject-side counterpart to `EntityRef`, tagging a rule's subject as a user, role, or department.
- `authz::MarketplaceParent` and `load_marketplace_parent` follow the marketplace parent cascade when deriving the ABAC attribute floor.

### Changed

- `MemberScope` makes `EntityKind` matching exhaustive where a `_ => false` arm previously swallowed every unhandled kind, so adding a kind is now a compile error rather than a silent deny.
- `EntityKind` implements `sqlx::Type`, letting entity queries decode the column directly.

## [0.31.0] - 2026-08-18

### Breaking

- **Breaking:** `manifest_signing::sign_value` is removed. Migrate by composing `manifest_signing::canonicalize` with the new `manifest_signing::sign_bytes`, which signs the exact bytes the verifier receives.

## [0.30.0] - 2026-08-07

### Added

- `AuthError::is_issuer_mismatch` reports an `iss` claim mismatch, which `jsonwebtoken` reports only inside `InvalidToken`.

## [0.29.0] - 2026-08-05

### Added

- `authz::member_attribute_floor` resolves the active marketplace from a `ServicesConfig` and, for member entities, exposes the declarative `access.attributes` bag as a defence-in-depth ABAC floor. Hoisted from `systemprompt-marketplace` so enforcement sites (the MCP RBAC middleware) no longer need a marketplace dependency.

## [0.28.0] - 2026-07-31

### Breaking

- **Breaking:** `GovernanceConfig` gains an `enabled` field, so a struct built by literal rather than through `Default` needs the extra initialiser.

### Added

- `governance.enabled: false` disables the chain while retaining policy declarations. `GovernanceConfig::validate` rejects invalid startup configuration. Request-path `load` retains enforcement-enabled defaults when configuration cannot be read.
- `secret_scan` takes an optional `entropy` block (`enabled`, `min_len`, `threshold`, `allowlist`) configuring the high-entropy backstop. An absent block, an absent key, or a key of the wrong shape falls back to the built-in default — a typo must not silently disable credential detection — and an `allowlist` regex that fails to compile is skipped with an error rather than failing the policy. `policy::secrets::detect_secrets_with` applies a caller-supplied `EntropyConfig`.
- `GovernanceEngine::global` returns the process-wide engine, so every enforcement point charges one rate limiter. The buckets are instance-scoped, and a second engine gives its callers their own budget and silently doubles every operator limit — the MCP governance webhook and the inference gateway must share one. `GovernanceEngine::from_config` remains for tests and for callers that genuinely want an isolated chain.
- `DecisionAudit.context_id` records the conversational context a governed call belongs to, omitted from the serialized blob when absent. The MCP webhook knows no context; the gateway does, and without it an inference decision cannot be joined back to the request it judged.
- A governance decision whose chain ran entirely disabled records `governance_disabled` rather than `default_allow`, so an unguarded installation is distinguishable from a healthy one in the flat `policy` column that operational queries filter on.

### Fixed

- The entropy backstop no longer flags serialised data as a credential. A base64 token that decodes to mostly-text or to a well-formed protobuf message is treated as structured payload rather than key material; a decode counts as protobuf only when it consumes the buffer exactly, carries at least two fields, and holds a length-delimited payload that is itself text or protobuf, which random key material clears by accident far less than one time in a hundred.

## [0.27.0] - 2026-07-29

### Breaking

- **Breaking:** `PolicyContext.tool` is replaced by `target: GovernedTarget`, and `PolicyContext.tool_input` by `input: &GovernedInput`; a governed call is an MCP tool invocation or a submitted prompt, and a prompt names no tool. Migrate by constructing `GovernedTarget::Tool { tool }` / `GovernedInput::tool_arguments(..)` at each enforcement point, and by reading `ctx.target.tool()` where a policy applies to tool calls only.
- **Breaking:** `SecretLocation` carries a third field, `redacted`, and `SecretLocation::new` takes three arguments; `path` holds the dotted path to the offending field. Migrate by passing the path and the redacted excerpt separately.
- **Breaking:** `McpToolInput` moves from `policy::types` to `policy::governed`. Migrate by importing from `systemprompt_security::policy`, which re-exports both modules' public types.
- **Breaking:** `GovernanceChain` is deleted. It returned only the first deny, discarding the per-policy trace every audit row needs, so no consumer ever called it — downstreams each reimplemented a traced loop instead. Migrate to `GovernanceEngine::evaluate`, which returns an `Evaluation { decision, chain }` with a per-entry `ChainEntryOutcome` trace.

### Added

- `GovernedInput::strings` yields every string in a governed payload with its dotted path, so a scanner reports the path the input type defines rather than one it reconstructs, and `GovernedInput::location_kind` names the surface a finding sits on (`tool_input` or `prompt`).
- `GovernedTarget::as_str` gives the audit-visible name of a governed target, recording a prompt submission as `PROMPT_TARGET_NAME`.
- `SecretLocation` implements `Display`, and `DenyReason::SecretLeak` renders it in place of a `Debug` dump.
- The governance runtime moves into core. `policy::GovernanceEngine` instantiates the configured chain from the inventory registry (`register_governance_policy!`, mirroring `register_authz_hook!`) and a `GovernanceConfig` parsed from the `governance.policies` YAML shape; `evaluate` runs it first-deny-wins with a full per-entry trace — disabled and skipped-after-deny entries record `skip` with zero duration. Registered policies absent from the config are appended disabled so the trace shows them rather than omitting them. The engine is caller-owned: policy state (the rate limiter's sliding window) is instance-scoped, never process-global.
- The four built-in policies ship with the crate under their stable ids — `secret_scan` (built-in pattern table + `extra_patterns` prefixes), `scope_check` (`admin_only_prefixes`), `tool_blocklist` (`patterns`), and `rate_limit` (per-`{session,user}` sliding window, idempotent per `call_id`) — emitting the typed `DenyReason` variants this crate already defined for them.
- `policy::secrets` exposes the shared credential scanner: `SECRET_PATTERNS`, `detect_secrets` over a `GovernedInput`, `scan_str_for_secret` for string surfaces, and the high-entropy backstop `find_high_entropy_token`.
- `policy::DecisionAudit` (with `PrincipalSnapshot`, `AuditTarget`, `ApproverStamp`, `AuditOrigin`, `ChainEntryOutcome`) is the typed blob persisted into `governance_decisions.evaluated_rules`, and `record_decision` derives the flat columns (`policy` is the first failing chain entry) before delegating to `insert_governance_decision`. `DecisionAudit.act_chain` carries the RFC 8693 delegation lineage; it and `approver` are omitted from the blob when empty, so pre-existing rows and new rows share one shape.

## [0.26.0] - 2026-07-28

### Breaking

- **Breaking:** `PolicyContext` carries a `call_id`, and `GovernancePolicy::evaluate` is documented as idempotent per that id: evaluating one call twice must yield the same `Decision` and leave the same state behind as evaluating it once. One call is legitimately evaluated more than once — an enforcement point behind another still runs the chain, because callers that never passed the first can reach it — so a policy that counts calls must count calls rather than evaluations. Migrate by populating the new field at each enforcement point; a policy that keeps no state is unaffected.

## [0.23.0] - 2026-07-24

### Added

- `AccessControlIngestionService::ingest_config_from_yaml_path` reads an `AccessControlConfig` from disk and ingests it, replacing the `AccessControlLocalSync` wrapper that lived in the deleted `systemprompt-sync` crate.

## [0.22.0] - 2026-07-21

### Breaking

- A declared access-control ruleset is authoritative and closed: `authz::resolve` consults an entity's parents only when the entity declares no rules of its own, so an entity that names roles is closed to every role it does not name, including via a parent's `default_included`. Migrate by adding an explicit `allow` rule for every role that should keep access to an entity that declares any rule, or by removing the entity's rules to restore inheritance.
- `authz::resolve` takes a `ResolveInput` bundle carrying the entity, its rules, the caller, and an ordered `parents` slice of `ResolveParent` values. Migrate by constructing `ResolveInput`; `RuleBasedHook` passes an empty parent slice and is unaffected by the closed-ruleset change.
- `ed25519-dalek` moves from 2 to 3, changing the `SigningKey` / `VerifyingKey` / `Signature` types in `manifest_signing`. The Ed25519 wire format is unchanged, so manifests signed by earlier releases still verify. Migrate by moving dependent crates to `ed25519-dalek` 3.

### Fixed

- `serde_jcs` moves to 0.2, matching the version the bridge verifies with. Core previously canonicalised RFC 8785 payloads with 0.1 while the bridge used 0.2, so any divergence between them would have surfaced as an unexplained manifest signature rejection.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.
- SQLx is upgraded to 0.9.

### Changed

- Workspace version bump; internal tracing-field and comment cleanup in the authorization engine, no public API change.

## [0.17.0] - 2026-06-24

### Added

- Messaging identity ingestion: Slack and Teams users are resolved to authorization entities so chat actors are governed like any other caller.

## [0.16.0] - 2026-06-22

### Breaking

- JWT validation requires a first-party audience claim (`web`, `api`, `a2a`, or `mcp`); tokens minted without an audience are rejected.
- The minimum supported Rust version is 1.88.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Removed

- `AuthMode` enum and the `AuthMode::Optional` A2A optional-auth anonymous context path. `AuthValidationService::validate_request` now takes only the headers — there is no longer a "optional auth that quietly returns an anonymous principal" mode. Callers requiring anonymous access wire the public/no-auth route flavour instead.

## [0.12.0] - 2026-05-27

### Breaking

- `RuleType::Department`, `DenyReason::DepartmentDeny`, and `MatchedBy::DepartmentAllow` removed from the authz resolver. `ResolveInput` drops its `department` field. Migration `008_drop_department_acl.sql` narrows `access_control_rules.rule_type` to `('role','user')` and deletes any existing department rows.
- `AccessControlRepository::list_role_department_rules_for_export` renamed to `list_role_rules_for_export`.
- `AppContextBuilder::with_authz_hook` is now generic over `H: AuthzDecisionHook + 'static`; callers pass owned hook values. Callers holding an `Arc<dyn AuthzDecisionHook>` use the new `with_shared_authz_hook(SharedAuthzHook)` method.
- `SharedAuthzHook` moved to `systemprompt_security::authz::hook`; the `authz` facade re-export is unchanged.
- `AuthzMode::Extension` selection at bootstrap requires a hook supplied via `with_authz_hook(...)` or registered through `register_authz_hook!`; bootstrap errors if neither is present.

### Added

- `RuleBasedHook` — the core RBAC resolver promoted to a first-class `AuthzDecisionHook`. Wraps the sync `authz::resolver::resolve` so extensions compose it via `CompositeAuthzHook`. Bootstrap composes `[RuleBasedHook, ...extensions]` automatically when a DB pool is available; `mode: webhook` composes `[RuleBasedHook, WebhookHook]`.
- `AuthzSource::RuleBased` audit-source variant (`policy = "authz_rule_based"`) so resolver decisions stay observable in `governance_decisions` alongside webhook and extension rows.
- `authz::registry` inventory site for static-init authz hook registration (`register_authz_hook!`), used when binaries delegate to `systemprompt::cli::run()` and have no builder call-site.

## [0.11.0] - 2026-05-20

### Breaking

- `SessionGenerator::new` now takes only `issuer`; the `jwt_secret` argument is gone. Tokens are signed via the process-wide `TokenAuthority` (RS256) and there is no shared secret to plumb through.
- `AuthValidationService::new` likewise drops the leading `secret` parameter and now takes `(issuer, audiences)`.
- `AdminTokenParams` no longer carries `jwt_secret`. Token signing reads the active RSA key from the `TokenAuthority` cache.

### Added

- `at_rest` module exposing `hmac_sha256` and `hmac_sha256_hex` for storing identifiers (refresh-token ids, authorisation codes) as peppered HMAC-SHA-256 digests rather than plaintext.
- Authorisation policy plumbing supporting the new compile-time `RouterExt::with_auth(_, AuthzPolicy::*)` middleware in `entry/api`. Every authenticated route declares its policy at registration.

### Changed

- `repository.rs` query sites use compile-time-verified `query!` / `query_scalar!` macros throughout, in line with the repository-pattern rule.

### Fixed

- Authz `bootstrap.rs` tests are no longer flaky: a process-wide `tokio::sync::Mutex` serialises the shared global hook slot, so concurrent tests no longer observe half-installed hooks.

## [0.9.2] - 2026-05-14

### Added

- `authz` module: deny-overrides resolver, `access_control_rules` repository, and `AuthzDecisionHook` extension surface shared by gateway and MCP enforcement.
- `authz::audit` submodule: `AuthzAuditSink`, `DbAuditSink`, `NullAuditSink`, and `GovernanceDecisionRepository` for governance decision persistence.
- `authz::ingestion::AccessControlIngestionService` for loading rule sets from configuration.
- `AllowAllHook`, `DenyAllHook`, and `WebhookHook` implementations of `AuthzDecisionHook`.
- `auth::HookTokenValidator` and `ValidatedHookClaims` for bridge hook-token minting and verification.
- `JwtAudience::Cowork` audience variant wired through `AuthValidationService`.

### Changed

- Crate description reframed around the four-layer governance pipeline and unified authz decision plane.

## [0.4.3] - 2026-04-29

### Breaking

- **Breaking:** Removed `DOMAIN_SEPARATOR` and the `Sha256(DOMAIN_SEPARATOR || jwt_secret)` derivation path. Migrate by configuring `manifest_signing_secret_seed` directly.

### Added

- `manifest_signing::sign_value<T: Serialize>` and `canonicalize<T>` for RFC 8785 JCS canonical JSON.
- `serde_jcs` dependency.

### Changed

- `manifest_signing::signing_key` reads its ed25519 seed from `manifest_signing_secret_seed`, isolating manifest signatures from JWT HMAC compromise.

## [0.3.0] - 2026-04-22

### Fixed

- `signing_key` removes a redundant clone and handles concurrent initialisation via `OnceLock::set` instead of `expect`.

## [0.1.18] - 2026-03-27

### Breaking

- **Breaking:** Removed hardcoded `sp_tui` client ID from JWT generation. Migrate by passing `client_id` on `AdminTokenParams`.

### Added

- `client_id` field on `AdminTokenParams` for configurable JWT client ID.

### Changed

- Upgraded to Rust 2024 edition.

## [0.1.0] - 2026-02-02

### Changed

- First stable release at workspace-aligned version.

## [0.0.13] - 2026-01-27

### Changed

- Version bump for workspace alignment.

## [0.0.11] - 2026-01-26

### Fixed

- Resolved clippy warnings in the security scanner module.

## [0.0.3] - 2026-01-22

### Added

- Migration system infrastructure.

### Fixed

- Schema validation now accepts VIEW-based schemas.

## [0.0.2] - 2026-01-22

### Changed

- Each domain crate now owns its SQL schemas via the `Extension` trait; centralised module loaders removed from `systemprompt-loader`.

### Fixed

- Corrected `include_str!` paths that pointed outside the crate directory so the crate compiles standalone from crates.io.

## [0.0.1] - 2026-01-21

### Added

- Initial release.
