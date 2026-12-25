# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.90.0] - 2026-12-17

### Breaking

- `static_files::asset_cache_policy` takes the request query as a second argument (`Option<&str>`), so a `?v=<content hash>` URL is classed `immutable`. Migrate by passing the request URI's `query()`, or `None`.

### Fixed

- The replica-shared per-user rate-limit window counts in memory and adds its hits to `user_rate_limit_buckets` in one batched statement every second; a failed flush is logged and the replica keeps limiting on its own count.
- A static asset whose URL carries `?v=<content hash>` is served `immutable`. Responses are compressed (gzip, brotli) when the client accepts it; SSE, images, gRPC and ranged responses are left as they are.

## [0.89.0] - 2026-12-16

### Added

- `POST /api/v1/admin/api-keys` takes an optional `purpose`.

### Changed

- `GET /v1/bridge/profile` asks the authz hook about up to eight models at once.

### Fixed

- A gateway client session's context is derived with its owning user, so two users naming the same session id no longer collide (503).
- An untraced gateway access record no longer queues the `system` trace for the trace facts projection.

### Security

- A caller-named brain project takes effect only for a member of it.

## [0.88.0] - 2026-11-30

### Changed

- `GET /api/v1/core/oauth/clients` checks its `status` filter by hand; `validator` is no longer a dependency.

### Fixed

- **Security:** the content link analytics reads require an admin. They were mounted on the public content router.
- The MCP proxy forwards `Mcp-Method` and `Mcp-Name` to managed and external servers, and tells a managed server when the presented credential expires.
- `unauthorized_client` from the token endpoint is a `400` naming the grant.

## [0.87.0] - 2026-11-24

### Breaking

- `services::proxy::ProxyError` gains `ProviderReauthRequired { service }`. Migrate an exhaustive `match` by adding the arm.
- `ServicesRefreshResponse` gains `provenance` and `refused`, and `ServicesStatusResponse` gains `refused`. Migrate a struct literal by setting them.

### Added

- `/readyz` and `/health` carry held-back sources under `services_source`; `GET /admin/services/status` reports a fallback or recovery that happened after boot (`served_provenance`). An unreadable record of held-back sources is reported as `"serving": "unknown"` (`held_back_block`).

### Fixed

- An external MCP server whose token accessor answers `401` is `409` `needs_reauth` naming the server, instead of `503` `service_not_running`.

## [0.86.0] - 2026-11-23

### Breaking

- `services::proxy::ProxyError` gains `ContextNotOwned { service }` and `ContextLookupFailed { service, source }`. Migrate an exhaustive `match` by adding the two arms.
- `routes::oauth::discovery::WellKnownResponse` gains `device_link_ui_session_supported: bool`, and `routes::gateway::auth::{session_pat, SessionPatBody}` move to `routes::gateway::device_link`. Migrate a struct literal by setting the field and an import by its new path.

### Added

- Document external sharing routes: `/api/v1/documents/{id}/public-links`, `/api/v1/documents/{id}/invites`, `/api/v1/documents/invites/claim`, and the anonymous read-only page at `/s/{token}`; `endpoints.documents` advertises `publicLinks` and `externalInvites`.
- `POST /v1/auth/bridge/session-pat` answers a device link carrying a UI session with `ui_code`; the discovery documents advertise `device_link_ui_session_supported`.
- `GET /v1/bridge/whoami` carries the user's subject `attributes`.

### Fixed

- The MCP proxy honours an `x-context-id` header only for a context the verified caller owns, and refuses any other with `403` `context_not_owned`.

## [0.85.0] - 2026-11-21

### Breaking

- `routes::oauth::discovery::WellKnownResponse` gains `ui_session_supported` and `ui_session`. Migrate a struct literal by adding `ui_session_supported: true, ui_session: UiSessionDiscovery::from_config(&config.ui_session)`.
- `routes::oauth::authenticated_router()` no longer carries `/revoke`; it is `routes::oauth::revocation_router()`. Migrate a hand-assembled router with `.merge(revocation_router())`.
- `GET` and `POST /oauth/consent` and `routes::oauth::endpoints::consent` are removed. Migrate by sending the person to `/oauth/authorize`.
- `POST /oauth/authorize` requires the server's own `Origin`; `AuthorizeRequest` loses `username` and `password` and gains `consent_token`; `user_consent=allow` needs the browser session and the consent page's token instead of answering `unsupported_grant_type`. Migrate a struct literal by dropping the two fields and setting `consent_token: None`.
- `routes::oauth::endpoints::authorize::handle_authorize_post` (also `endpoints::handle_authorize_post`) takes `State<OAuthState>`, `Extension<Arc<Config>>`, `RequestBaseUrl`, `HeaderMap` and the form; it no longer takes `Extension<RequestContext>` or `OAuthRepo`. Migrate a hand-mounted route by serving it where the `Config` extension is present; `routes::oauth::router()` already does.
- `AuthorizeQuery` gains `login_hint` and `reauth_since` (both `Option<String>`). Migrate a struct literal by setting both to `None`.
- `login_page_redirect_target(login_page_url, params, return_path, reauth_marker)` takes the request's path and query and the signed re-authentication marker, lives in `authorize::login_redirect`, and no longer special-cases `prompt=passkey`. Migrate by passing `OriginalUri`'s path and query and the marker `OAuthRepository::reauth_marker` mints for `reauth_binding(params)`.
- `authorize::response_builder::is_user_consent_granted` is removed. Migrate by comparing `user_consent` with `Some("allow")`.
- `OAuthErrorCode` gains `LoginRequired`, `ConsentRequired`, `InteractionRequired` and `AccountSelectionRequired`. Migrate an exhaustive match by adding the arms.
- `WellKnownResponse` gains `prompt_values_supported`. Migrate a struct literal by setting it.
- `/oauth/authorize` refuses `prompt=none` beside any other prompt value as `invalid_request`. Migrate by sending `none` alone.

### Added

- The step-up on the document and folder routes and the `ui_session` discovery block read `Config::ui_session`: the window and the `max_age` of the `401` follow `security.ui_session.step_up_max_age_secs`, and discovery reports the configured lifetimes.
- `POST /oauth/revoke` admits a person's UI session as the caller, limited to tokens of the same user and the same `client_id`; revoking its refresh token also ends the bearer it presented.
- The OAuth well-known documents and `endpoints.oauth` of `GET /api/v1` carry `ui_session_supported` and `ui_session` (`access_token_lifetime`, `session_lifetime`, `step_up_max_age`, in seconds).
- `/oauth/authorize` recognises the web login's browser session (`authorize::session::browser_sign_in`), decides with the pure `authorize::decision::decide`, and issues a code silently, renders the consent page, sends the person to sign in, or answers `login_required`, `consent_required` or `interaction_required` with `state` and `iss`. `prompt` and `max_age` are honoured; `security.authorize.silent_native_clients` governs silent issuance to loopback and private-scheme redirects.
- `POST /oauth/authorize` takes the consent page's Allow (bound by `consent_token` to the person, session and request, PKCE method and response type included) and Deny.
- The redirect to `security.login_page_url` carries `redirect` (this request with `reauth_since` set to a server-signed marker bound to the request), `prompt`, `max_age` and `login_hint`; a return whose marker verifies but is still not freshly signed in answers `login_required`, and a marker that does not verify for the request counts as absent.
- `GET /sso/{id}/start` accepts `prompt` and `max_age`.
- `OAuthHttpError::login_required`, `consent_required`, `interaction_required`, `account_selection_required` and `with_redirect_issuer`, which adds the RFC 9207 `iss` to a redirected error.
- The OAuth well-known documents carry `prompt_values_supported`.

### Changed

- The passkey completion (`/oauth/webauthn/complete`) states the sign-in time on the authorization code it mints: the moment the ceremony completes.

### Fixed

- Revoking a `ui`-audience access token answered `200` and revoked nothing; its `jti` and session are now revoked.
- Security: the removed `/oauth/consent` page interpolated `state`, `scope` and `client_id` unescaped into an inline script (reflected XSS).
- The passkey completion appends the code with `&` to a `redirect_uri` that already has a query.

## [0.84.0] - 2026-11-20

### Breaking

- `GET /api/v1/documents` accepts `scope=context`, which requires a `context_id`. Migrate a client that matched every scope by adding it.
- A document write whose `x-context-id` is not a conversation the caller owns answers `422 unknown_context` and writes nothing; a header that is not a context id answers `400`.

### Added

- `GET /api/v1/documents?scope=context&context_id=` lists the documents one of the caller's conversations touched; a conversation the caller does not own and an unknown one both answer `422 unknown_context`, and a missing `context_id` `400`.
- `POST /api/v1/documents/{id}/comments` takes `anchor.cells`, an A1 range (`B2` or `B2:D9`) on a spreadsheet's sheet node; comment responses and listings answer it. A malformed range is refused by the JSON body, and one off a sheet or beside `find`, `nth` or `range` answers `400 invalid_params`.
- `POST /api/v1/documents/{id}/comments/{comment_id}/reopen` reopens a resolved comment with the same `comment` access as resolving and answers the comment.
- `GET /api/v1/documents/{id}/rendered` serves a document with agent content under `renderedHtml.agentAuthored`; each tier's CSP (`RenderedHtmlConfig::csp`, built once when the profile loads) lists only its configured `https` origins and always carries `base-uri 'none'`. `endpoints.documents` in discovery carries `renderedHtml`.
- The root discovery document carries `endpoints.documents`: `{"enabled": false}` while the document store is off, and otherwise its route URLs and upload `limits` (`maxUploadBytes`, `inlineMaxBytes`, `uploadPartBytes`).
- `POST /api/v1/documents` and `POST /api/v1/documents/import` take an optional `message` for the first revision; `GET /api/v1/documents/{id}/revisions` answers `context_id`, `agent_name`, `client_id` and the owner-only `context_name`.

### Fixed

- A REST comment written with an agent's bearer token records the agent.
- `GET /api/v1/documents/people?query=` and user search in `GET /api/v1/documents/subjects` match several words in any order, ignoring accents.
- The documents, folders and uploads routes admit a person's UI session (`JwtContextExtractor::admitting_ui_sessions`), refuse it as the session cookie, and gate sharing, transfer, delete and agent-cap writes behind RFC 9470 step-up (`401` `insufficient_user_authentication`, `max_age=600`).

## [0.82.0] - 2026-11-16

### Breaking

- `RouteGroup` gains `InternalLinks`. Migrate by adding the match arm.

### Added

- `GET /api/v1/documents/{id}/rendered` serves an HTML document's stored bytes inline under a `sandbox` CSP without `allow-same-origin`; scripts and `https:` assets load only as `files.documents.renderedHtml` allows.
- `/livez`, `/readyz`, `/api/v1/health`, `/api/v1/health/detail` and the root discovery document report the embedding binary's build under `build`.

### Fixed

- A `worker` node serves `POST /api/v1/internal/links`.
- A `worker` that stops gracefully withdraws its presence before releasing its processes, a surviving worker claims them as each lease is released, and an `api` node holds a request for a supervised service with no owner for at most 10 s instead of answering `503 no_live_owner`.

## [0.81.0] - 2026-11-12

### Breaking

- Slack, Teams, agent runs, OTLP, the bridge routes and PDF export are linked only under the features `slack`, `teams`, `agent-runs`, `otel`, `bridge` and `pdf`. Migrate by enabling `full` or the named features.
- `McpProxyIdentityRepository` is replaced by `McpProxySessionRepository`, and `ProxyError` gains session and hop-token variants. Migrate by constructing `ProxyService` with `McpProxySessionRepository`.
- `MessagingState` gains `payload_url_client`, `ContextExtractor::extract_from_request` takes a second argument, and several route handler functions change arity. Migrate by passing the new arguments.
- The rate limiter no longer sends `x-ratelimit-*` headers and charges a pre-authentication per-IP budget. Migrate by reading `retry-after`.

### Added

- `POST /api/v1/internal/links` signs document links for MCP servers hosting the `documents` or `issues` toolset.

### Fixed

- A panic in a request handler answers a fixed 500 in builds that unwind.

## [0.79.0] - 2026-11-05

### Added

- `GET /{id}/export/markdown`, reporting what the file leaves out in `x-export-left-out`.
- `POST /v1/bridge/drive/trash`, which requires `If-Match` and answers 409 when the head has moved, and `POST /v1/bridge/drive/move`.
- Proposal detail returns `changes` beside `lines`.
- The media route serves a picture placed in a live session before a checkpoint holds it.

### Fixed

- A live session leave runs through `BackgroundTasks`, so it settles even if the client disconnects during the request.

## [0.78.0] - 2026-11-04

### Breaking

- **Breaking:** the brain route DTOs gain fields: `SimulateBody.{conversation_id, as_of}` and `SearchParams.as_of`. Migrate struct literals by adding them as `None`.

### Added

- `as_of` on `GET /api/v1/brain/facts` and `POST /api/v1/admin/brain/simulate`.
- `GET /health/detail` reports the capture consumer under `checks.brain`: `state`, `pending` outbox events, `oldest_seconds` and `last_round`. A backlog that cannot be read reports the entry and the overall status `degraded`.
- The gateway routes attach the session capture to `GatewayRepositories` with the `brain` feature, which also enables the scheduler's.

### Changed

- `POST /api/v1/admin/brain/simulate` applies `recall.deadline_ms` and answers `deadline_exceeded`, with no background run.

### Fixed

- `POST /api/v1/admin/brain/simulate` without `project` resolves the user's default `project` through the subject attribute providers, as the gateway does. It accepts an optional `conversation_id`, so `reuse: true` reads that conversation's stored block.
- `PATCH /api/v1/brain/facts/{id}/fields` answers `422` `invalid_fields` when the merged fields do not fit the kind.

## [0.77.0] - 2026-11-01

### Breaking

- **Breaking:** the gateway `Principal` gains `actor: RequestActor`, derived from the bearer's purpose, client and interaction or, for an API key, the key's unattended agent. Migrate struct literals by adding the actor.

### Added

- The `brain` feature: `/api/v1/brain` and `/api/v1/admin/brain/simulate` behind the `brain_per_second` rate limit, the brain capture consumer on runner nodes, and gateway recall wiring. An enabled brain without the gateway or a user provider fails the start.

### Fixed

- A signed upload link is gated before routing, so a tokened request routes once.
- Runner services receive the signing keys, config and OAuth repositories in their job context.
- The collab update handler keeps its request URI for the binary query.

## [0.76.0] - 2026-10-29

### Breaking

- **Breaking:** a document read, revision preview and commit answer the quoted revision id as `ETag` and carry the content hash in `x-document-content-sha256`; `If-Match` must be a quoted revision id and any other value is `400` with `error_key` `invalid_if_match`. Migrate clients that read the hash from `ETag` by reading `x-document-content-sha256`.
- **Breaking:** `document.collab.update` is published only on the document's live channel (`GET /api/v1/documents/{id}/live`), once per update, and no longer on each user's AG-UI stream; `DocumentEvents::collab_update` takes only the event. Migrate editor clients by subscribing to the live channel.
- **Breaking:** collab protocol 3: a join answers `peer_id`, the engine peer the client's editor must use, and an update adding operations of any other peer is refused with `peer_not_assigned`; an update whose operations depend on ones the session lacks is refused with `update_dependencies_missing` (409), and one that keeps losing the log to other replicas with `update_contended` (409). Migrate clients by calling `setPeerId(peer_id)` after each join and re-joining on these refusals.
- **Breaking:** a collab leave or checkpoint that finds another replica holding the session's checkpoint lease answers `409` with `error_key` `checkpoint_busy`, and one whose lease was lost answers `409` with `checkpoint_lease_lost`. Migrate clients by retrying the leave on either key.
- **Breaking:** `GET /v1/bridge/drive/changes` answers a cursor that is not a landing position with `410 Gone` and `error_key` `cursor_reset`; `DocumentsError` gains `CursorReset`, `RefusalCode` gains `CursorReset`, `ErrorCode` gains `Gone` (`410`) and `ApiError` gains `gone`. Migrate Drive clients by dropping the cursor and reading the manifest on `cursor_reset`, and exhaustive matches by adding the variants.
- **Breaking:** `ReleaseError::NoCompatibleRelease` gains `window: String`, and `ReleaseError` gains `PinnedOutsideWindow` (404, `pinned_release_outside_window`). Migrate by adding the field to patterns that name every field and an arm to exhaustive matches.

### Added

- `/api/v1/notifications`, `POST /api/v1/admin/notifications/simulate` and `/v1/bridge/notifications` (with the `notifications` feature).
- `/api/v1/issues` and `/api/v1/issues/admin`.
- `GET /api/v1/documents/{id}/media?ref=<blob>`.
- `GET /.well-known/systemprompt-bridge`, the bridge instance discovery document.
- `POST /v1/messages/count_tokens` answers an authenticated token estimate.

### Fixed

- `POST /v1/bridge/drive/token` mints the Drive sync token with the `user` permission alone.
- A REST document write made by an agent is recorded with actor kind `agent`, on behalf of the signed-in user.

## [0.75.0] - 2026-10-28

### Breaking

- **Breaking:** `DriveState::new` is no longer `const`.
- **Breaking:** `AuthResponse` gains `device_token: Option<String>`. Migrate struct literals by adding `device_token: None`.
- **Breaking:** `RouterExt` gains the required method `with_bearer_window`. Migrate an out-of-tree implementation by implementing it.
- **Breaking:** the `/v1/bridge/drive/*` routes refuse a plain bridge token; clients trade it at `/v1/bridge/drive/token`. `DriveState::new` takes the `TokenAuthority`.
- **Breaking:** `LifecyclePlan` gains `process_ownership: ProcessOwnership`, and `ProxyError` gains `NoLiveOwner` (503, `no_live_owner`).
- **Breaking:** document route errors use the refusal codes as `error_key` and carry the typed detail under `detail`; `template_failed` answers `422`.
- **Breaking:** `POST /api/v1/documents/{id}/restore` is `POST /api/v1/documents/{id}/untrash`.

### Added

- Each MCP server and agent is owned by one worker through its own lease in `instance_leases`, spread by rendezvous hashing over the reachable workers.
- `RouterExt::with_bearer_window` charges the per-user rate-limit window on routers that authenticate inside their handlers.
- Resumable uploads (`/api/v1/uploads`), `POST /api/v1/documents/import`, PDF content (`?format=pdf`), `view=range`/`view=cells` reads, the document-scoped `GET /api/v1/documents/{id}/live` channel, collab awareness, subject search, folder grants and access requests.
- `/v1/bridge/drive/token` and a commit answered `status: proposed`.

### Changed

- The services watch reloads when a file under the services tree changes on disk.

### Fixed

- User-supplied bytes are served with `X-Content-Type-Options: nosniff` and a sandboxing `Content-Security-Policy`; the security-headers middleware keeps a route's own `nosniff`.
- `.wasm` files are served as static assets, and a refused document write answers `422`.

## [0.74.0] - 2026-10-27

### Breaking

- **Breaking:** `ModelAdmission::retain` takes and returns `Vec<ModelId>`, and `routes::gateway::messages::session_binding::is_client_owned` is removed. Migrate by building model ids with `ModelId::new`.
- `bridge_release::ReleaseError` gains `NoCompatibleRelease`, returned when no published bridge release is supported by this server. Migrate by adding an arm (or a wildcard) to exhaustive matches.

### Added

- `/api/v1/documents` and `/api/v1/document-folders` serve the document store over REST (listing, creation, import, update, trash and restore, copy, history, read views, projections, previews, grants, access, transfer, comments, proposals, presence, locks and content with `ETag`/`If-Match`/`Range`), and the `collab` feature adds `POST /api/v1/documents/{id}/collab/{join,updates,leave,cursor}`.
- The bridge Drive routes under `/v1/bridge/drive/` (manifest, changes, blob, commit, presence, proposals) take the bridge bearer.
- The content route accepts the signed `documents.download` `access_token` that `documents_export` mints.

### Changed

- A bridge or OAuth JWT whose `x-session-id` differs from its `session_id` claim lands on the claim's session and records the header as `client_session_id`.

### Fixed

- `GET /v1/bridge/latest` serves the newest bridge release whose major.minor is no higher than the server's own version; with none it answers 404 `compatible_release_not_found`.

## [0.73.0] - 2026-10-25

### Breaking

- `/readyz` and `/health` report a last-good or bundled-fallback services source as degraded (`services_source`).
- `GatewayAuthzRequestInput::route_id` and `DispatchTarget::route_id` are optional: a request no declared route matched is authorized as its `model` entity.
- `/readyz` reports a never-applied governance plane under `config.unapplied` (mode, effect, apply command) and `/health` answers `degraded` with the same block under `governance`; the replica stays ready.
- `enforce_authz_pre_dispatch` takes a `DispatchTarget` (route, model, serving provider); `GatewayAuthzRequestInput` gains `provider`; `bridge_admission::probe_route` returns the serving provider with the route id.
- Gateway request extraction resolves the route through `systemprompt_gateway::resolve_route` (scope attribution included); `extract::authz::enforce_authz_pre_dispatch` takes the access `RouteId`; `extract::signatures::route_needs_thought_signatures(&RouteResolution)`.
- `GET /v1/bridge/profile` answers only an authenticated caller (401 otherwise) and is built by `bridge_profile::build` over the resolved catalog. `/v1/me/provider-credentials/{credential}` stores, lists and removes keys per catalog credential (`ProviderCredentialStatus.credential`); the error key `not_personal_provider` is `not_personal_credential` and `BridgeError::PersonalKeyUnverified { credential }` replaces `{ provider }`.
- `/v1/models` lists advertised models servable by a configured credential; `x-inference-protocol` takes client-family tags (`families_from_header` replaces `surfaces_from_header`), and host model filters are stored as client-family tags.
- One gateway principal for every credential kind: `messages::auth::AuthedPrincipal` is a struct holding a `Principal { user_id, roles, subject, attributes, act_chain, client_id, scopes }` plus the bound `session_id` and the client's own `client_session`. `JwtPrincipal`, `ApiKeyPrincipal` and `enforce_session_binding` are removed. An API key's principal carries its user's roles, loaded through the same user record and cache as the JWT path; its `KeyScopes` narrow that principal.
- `messages::auth::authenticate(credential, AuthInputs { header_session, headers, jwt_extractor, providers, ctx })`. `Principal::subject` holds the caller's groups, projects and every other registered subject dimension, gathered once through `SubjectProviderSet::gather` for every credential kind; `extract::scope::ScopeResolution` takes that `subject` instead of a `user_id` and no longer queries the providers again. `extract::headers::require_session_id` is replaced by `optional_session_id`.
- `routes::gateway::bridge::canonicalize_org_uuid` is removed. Migrate by `TenantId::organization_uuid`.
- the OAuth handlers take the `Extension<Arc<Config>>` the router carries: `handle_introspect`, `register_client`, `handle_userinfo`, `handle_revoke`, `handle_authorize_get`, `generate_anonymous_token`, `client_config::{get_client_configuration, update_client_configuration}` and `webauthn::{start_register, finish_register}`. `handle_well_known` takes `State<AppContext>`, `response_builder::generate_webauthn_form` takes a leading `&Config`, and `oauth::core::router` and `public_router` (`oauth_public_router`) take the `Arc<JwksCache>` the token route owns. Migrate by mounting the routers with `Extension(config)` and passing the `JwksCache`.
- the gateway and stream routes take their state: `bridge_release::{latest, download}` take the `&AppContext`, `bridge_stream::handle` takes `Arc<EventBroadcasters>`, `stream::{stream_a2a_events, stream_agui_events}` take `State<StreamState>`, and `AnalyticsState` and `StreamState` gain `broadcasters`. `gateway::models::list` takes `State<AppContext>` and `model_entries(&ResolvedCatalog, secret_present)` replaces the registry, surfaces and gateway arguments. `configure_routes_for_role` takes the `&Arc<GatewayEngines>`. `bridge_data::load_services_config` (and `bridge_services_cache`) and `ReleaseError::{ServicesNotReady, SecretsUnavailable}` are removed; the routes read the services view and secrets from the context. Migrate by passing the context's `EventBroadcasters`, `GatewayEngines` and `ResolvedCatalog`.
- the `services::proxy::engine` module is `services::proxy::service` (`external::{map_resolve_error, outbound_headers}`, `fixed_arguments::apply`, `mcp_session::{McpResponseCtx, handle_mcp_response, enrich_with_cached_identity}`), and `enrich_with_cached_identity` takes the `&AtRestCipher`; `ProxyError` gains `AtRestUnavailable`. `services::middleware::detection` (`DetectionSubject`, `collect_analysis_input`) is reached at `services::middleware::analytics::detection`. `client_addr::resolve_client_ip_from_config` is removed and `client_ip_from_request` takes the `&Config`; `served_by::inject_served_by` takes `State<InstanceId>`; `site_auth::site_auth_gate` takes the `&SigningKeys`. `RequestBaseUrlError::Config` is `ConfigMissing`, raised when the router carries no `Config` extension. Exhaustive matches need an arm. Migrate by renaming the import path and calling `resolve_client_ip(headers, connect_info, trusted)` with the profile's trusted proxies.

### Added

- `messages::auth` JWT path: an `x-session-id` that differs from the token's `session_id` claim and is not a gateway session (not `sess_…`, no active session carries it) is the client's own id (OpenCode's `ses_…`) and is recorded as the audit row's `client_session_id` instead of 401; a gateway-format or active-session header other than the claim stays 401. `session_binding::is_client_owned`.
- `messages::session_binding`: an API-key request without a gateway-issued `x-session-id` lands on the session bound to the key, minted on first use; the client's header is recorded as the audit row's `client_session_id` when the body names none, and never rejected.
- `JwtContextExtractor::load_user`. The user cache is bounded.

## [0.72.0] - 2026-10-22

### Added

- **Breaking:** the bridge release `latest` endpoint takes `refresh=true` to bypass the release cache (`ReleaseFeed::resolve_fresh`); `LatestQuery` gains `refresh`.

## [0.71.0] - 2026-10-21

### Added

- `GET`/`PUT`/`DELETE /v1/me/provider-credentials[/{provider}]` list, store (with upstream verification) and remove the caller's personal provider keys; the bridge profile reports per-user provider health.
- `/readyz` runs the extensions' readiness checks and answers `503` when one fails, errors or overruns; extension metric descriptors are registered with the recorder.
- `OpsSampler` runs one ops-metrics sampling pass.

### Changed

- **Breaking:** `install_recorder` takes the extensions' `MetricDescriptor`s.
- **Breaking:** the identity-keyed global rate window fails closed: when its counter cannot be charged, an authenticated request answers `503` with `Retry-After`.
- Governance types are imported from `systemprompt-governance`.

### Removed

- **Breaking:** `GET /api/v1/core/oauth/callback` (`CallbackQuery`, `handle_callback`); `/oauth/authorize` echoes the client's `state` verbatim.

## [0.70.0] - 2026-10-18

### Added

- `/files/*` streams from `paths.storage`, then `paths.shipped_files`, then the storage backend, with single-range `206`/`416`, `HEAD`, `If-None-Match` and `If-Range`.
- `/readyz` reports each config plane's authority, hash and drift, the schema state and a per-replica configuration fingerprint; `/metrics` exports `systemprompt_config_drift_rows`, `systemprompt_config_plane_info`, `systemprompt_config_info`, `db_pool_acquire_seconds` and `projection_backlog_depth`.
- `server.shutdown` timings drive the shutdown sequence.
- `secrets.refresh_secs` reloads a `file` secrets source on every replica.
- An inbound W3C `traceparent` sets the request trace id.
- A bridge-release token GitHub refuses answers `503` naming the secret to rotate.

### Changed

- **Breaking:** `bind_and_serve` takes a `ShutdownConfig`.
- `/readyz` re-reads the migration ledger every 60 s and answers `503` with `"schema": "breaking"` once a newer `@compat: breaking` migration is applied; a database that is only ahead keeps serving.
- The scheduler lifecycle applies `scheduler.unlisted_jobs`.

### Fixed

- `/files/*` refuses a path containing `..` or a control character, matches weak, listed and `*` `If-None-Match`, answers `HEAD` from object metadata and sizes a backend `416` from the object.

## [0.69.0] - 2026-10-15

### Added

- Bridge manifest schema negotiation (`x-bridge-manifest-schema`), an `ETag` with `If-None-Match` revalidation, and verified plugin archive downloads.

### Changed

- Per-user catalogue rebuilds are single-flight; `no-cache` rebuilds only a memo older than 30 s; the services config is reused across a sync burst.

### Fixed

- Boot retries a refused replica-identity claim with backoff, so a redeployed host whose predecessor's session is still open is not refused.
- A refused `SHA256SUMS` download is reported as `UpstreamStatus`, not `ChecksumMissing`.

## [0.68.0] - 2026-10-14

### Changed

- External-MCP governance passes the authenticated user's roles into `PolicyContext`, so `scope_check` `role_gated` and `tool_blocklist` `role_exemptions` rules apply to proxied tool calls.

## [0.67.0] - 2026-10-13

### Added

- `routes::sso`: `GET /api/v1/core/sso/{id}/start`, the `{id}/callback` route (GET and POST, by the provider's return binding) and `GET /api/v1/core/sso/{id}/metadata`, served by the registered `SsoProvider` through `SsoDriver`. `SsoRouteState`, `router`, `start_response`, `into_response`, `binder_from_headers` and `SSO_BASE` let a downstream alias its own paths onto the same handlers.

### Changed

- The OAuth callback cookie helpers moved to `routes::oauth::cookie` and are shared with the SSO routes.

## [0.66.0] - 2026-10-13

### Added

- `server.role: runner` lifecycle: probes-only routes (`RouteGroup::Probes`) and extension runner services.
- `strip_caller_purpose` layer: an inbound `x-systemprompt-caller` header is stripped on every route.

### Changed

- The agent endpoints speak the A2A 1.0.1 JSON-RPC binding (`A2A-Version: 1.0` required).

### Breaking

- `LifecyclePlan` gains `runner_services`; `RouteGroup` gains `Probes`.

## [0.65.0] - 2026-10-09

### Added

- `db_pool_size{pool}` and `db_pool_connections{pool,state="idle"|"used"}` gauges, sampled every 5 s for the write pool and, when a replica is configured, the read pool.

### Changed

- The HTTP extract step marks the conversation bound (`GatewayRequestContext::context_bound`), so `user_contexts` is upserted once per `/v1/messages`.

## [0.64.0] - 2026-10-08

### Added

- Gateway messages refuse a request that exceeds the selected deployment's context window with a 400 in the caller's wire format, carrying `error.error_key: context_window_exceeded` and the estimate, limit and model.

### Breaking

- `RejectionError` gains `error_key: Option<&'static str>` (set with `with_error_key`); a struct literal must name it.

## [0.63.0] - 2026-10-07

### Breaking

- The AI gateway moves to `systemprompt-gateway`: `services::gateway::*` is `systemprompt_gateway::*`, `services::gateway::policy::*` is `systemprompt_gateway::policies::*`, `repository::GatewayRepositories` is `systemprompt_gateway::GatewayRepositories`, and `routes::gateway::access_log::persists_access_record` is `systemprompt_gateway::audit::access_log::persists_access_record`. The HTTP handlers stay under `routes::gateway`.
- Token issuance moves to `systemprompt-oauth-issuance`: `routes::oauth::endpoints::token::{generation, validation, handler}` are gone and `TokenError`/`TokenResult` are `systemprompt_oauth_issuance::{IssuanceError, IssuanceResult}`; `token::handle_token` remains as the thin handler. `token::validation::validate_client_credentials` and `token::generation::load_authenticated_user` are removed.
- `ApiKeyPrincipal` gains `api_key_id`, `limits` and `scopes`; `RejectionPartial` gains `attribution`; `GatewayConfig`/`GatewayConfigSpec` gain `require_scopes`. A struct literal must name them.
- `services::server::routes` is public with `configure_routes_for_role(ctx, role, events)` and the `role` module (`RouteGroup`, `route_groups`, `LifecyclePlan`, `lifecycle_plan`).
- `McpAudit::new` takes `AuditSinks { intent_claims, ingest, background }`; every API background task is owned by the injected `BackgroundTasks`.
- The bridge gateway bodies (`WhoamiResponse`, `SelfEnrollRequest`, `SelfEnrollResponse`, `DevicePatResponse`, `ReleaseManifest`) move to `systemprompt_models::bridge::gateway`.
- Static 404s and the fallback 404 return the `ApiError` envelope (suggestions in `details`), the SSE connection cap answers a 429 envelope, a malformed task-status notification is 400, and a database failure during the webhook ownership check is 500, not 403.
- The re-exports `routes::wellknown::agent_card_router` and `routes::gateway::messages::dispatch::error_type_for` are removed.

### Added

- `server.role: all | gateway | admin`: a `gateway` node mounts only the gateway, bridge consumer, OAuth, well-known and health routes and skips reconciliation and the scheduler; an `admin` node mounts everything but the gateway.
- `server.max_in_flight` load shedding (`services::middleware::{LoadShed, load_shed::shed}`): excess requests get `503` with `Retry-After: 1` and `error_key: "overloaded"`, `/readyz` answers `503 saturated`; new series `http_load_shed_total`, `http_in_flight_limit`, `http_in_flight_saturation`.
- Gateway scope attribution (`x-systemprompt-scope-<dimension>`, `gateway.require_scopes`), per-key model allowlist, budget, request ceiling and scope bindings on `POST`/`GET /api/v1/admin/api-keys`, quota reservation with a machine-readable quota `429`, and gateway latency histograms.
- The OTLP ingest endpoint accepts JSON log exports and binds the authenticated user and session onto every resource.

### Changed

- `http_request_duration_seconds` is a Prometheus histogram with explicit buckets (5 ms–10 s) instead of a summary.
- Boot claims the replica instance id and probes every writable root for the node's role.
- A forced exit after the shutdown drain deadline exits with status 1.
- Identities are parsed once at the HTTP edge and passed inward as typed ids; one `ApiError` model across routes, with 5xx causes logged and not serialised.

### Fixed

- A dropped `anthropic-beta` takes its gated body field with it, and a body field an upstream refuses is learned per provider and the request re-sent once.
- A native session id keeps a request in that session's context; streamed Anthropic responses report cache usage.
- The detailed health endpoint runs its filesystem and memory probes on the blocking pool.
- WebAuthn registration is refused when the global configuration is unavailable.
- Agent port cleanup at boot never looks up port 0 and reclaims a port only from a marker-verified agent child.

## [0.62.0] - 2026-09-25

### Changed

- The gateway journal decodes `encryption_master_key` through `systemprompt_config::decode_master_key`.

## [0.61.0] - 2026-09-24

### Fixed

- The gateway drops `anthropic-beta` values an Anthropic upstream refuses with a 400, re-sends the request once, and remembers the refused values for the rest of the process.
- A model the deployment cannot serve (missing or unusable provider secret, no configured pricing) answers 404 `not_found_error` on every inbound wire instead of 502 `api_error`; the rejection is still audited.
- `/v1/models` and the bridge profile's `models` and `model_limits` omit a model whose serving provider has no credential; `providers` still lists that provider with `configured: false`.
- Runtime-state directories are created and write-probed before routes and extensions initialise; failures are reported together with the OS error, directory owner and process uid, and the gateway journal error names its OS error. The probe file is unique per call, so concurrent boots on one directory no longer fail with `ENOENT`.

## [0.60.0] - 2026-09-23

### Breaking

- `routes::managed` serves only the device-credential consumer surface: `POST /api/v1/consumer-devices/enrollment`, `GET /api/v1/consumer/resources/{resource}/publications/{publication}/bundle`, `POST /api/v1/consumer/receipts` and `POST /api/v1/consumer/session-bindings`. The managed admin router (`routes::managed::router`, `ManagedState`), its `OpenAPI` document (`GET /api/v1/openapi.json`, `contract::openapi`) and every admin route under it (sources, source verifications, verification bindings, captures, revision bundles, inventory, installation status and coverage, operations, publications, analytics snapshots, jobs and live stream, consumer-device credential and revocation, consumer grants) are removed, as are `POST /api/v1/consumer/invocations` and the receipt, session-binding and invocation status `GET`s. A receipt response no longer carries a `Location` header.
- `OutboundCtx` replaces `endpoint`, `api_key` and `api_key_is_bearer` with `upstream: &UpstreamCall`; adapters take URL, auth and body envelope from it.

### Changed

- The registry heartbeat reaps `services` rows whose heartbeat is older than 90 s on every fourth beat (once a minute), replacing the `service_registry_gc` job.
- The server no longer spawns the 1 s analytics projection worker, and shutdown no longer drains a snapshot wakeup listener.
- Session tracking writes one `UPDATE user_sessions` per request instead of two: `increment_request_count` already stamps `last_activity_at` and `duration_seconds`.
- Gateway credential resolution goes through `systemprompt_ai::UpstreamTarget`; the error texts are `UpstreamTargetError`'s.
- A failover prices the served model by `find_served_model`, so a Vertex-hosted Claude can fail over to Anthropic's API where the catalog id differs.
- Provider `extra_headers` are sent on every upstream request.

### Added

- The Anthropic outbound adapter serves Claude on Vertex AI (`:rawPredict` / `:streamRawPredict`, OAuth bearer, `anthropic_version` in the body) for both the canonical and the raw passthrough lane.

### Fixed

- A failover clamps `max_tokens` to the served model's limits; the lookup went by catalog id alone and found nothing for a model reached by its upstream name.

## [0.59.0] - 2026-09-22

### Breaking

- **Gateway:** `GatewayJournal::open` takes the writable state directory (`&Path`) rather than the profile file path, and the journal is created at `<state_dir>/gateway-journal`. `GatewayAudit::fail_with_usage` is the new entry point for a failure that observed usage; `fail` keeps its signature.
- **Rate limiting:** `Config.rate_limits` is `profile::RateLimitsConfig`; `config::RateLimitConfig` is deleted and `production()`, `testing()` and `disabled()` move onto the profile type. `gateway_router` keeps its signature and returns the whole surface unlimited; `gateway_mount_router` is what the server mounts.

### Added

- **Rate limiting:** `rate_limits.bridge_auth_per_second` (default 20, env `RATE_LIMIT_BRIDGE_AUTH_PER_SECOND`) gives `/v1/auth/bridge/*` a budget separate from `gateway_per_second`. Inference is high-volume and elastic; sign-in is a handful of requests that must succeed, and one saturated bucket locked every user out of authenticating.
- `/v1/models` entries carry `max_input_tokens` and `max_tokens` from the catalog's declared limits, omitted when a model declares none, so a client sizes a 1M model as 1M rather than assuming 200k.

### Fixed

- **Rate limiting:** every `*_per_second` limit was wrong by a factor of its own magnitude. `GovernorConfigBuilder::per_second(n)` sets a period of *n seconds per token*, the inverse of a rate, so `gateway_per_second: 100` refilled one token every 100 seconds. Limits are built with `period(1s / per_second)`.
- **Rate limiting:** the access log sat inside the limiter, so a refused request produced no record at all; it now wraps both limiters. `forwarded_headers_ignored` is no longer gated on the peer being in a private range — a reverse proxy on a host network has a public address — and the key extractor warns (throttled) when it buckets by an untrusted proxy address, naming the peer to add to `server.trusted_proxies`.
- **Gateway:** settlement increments the session counters that paid for the request, after the settlement transaction commits and fire-and-forget; system traffic is skipped.
- **Gateway:** the accounting journal lives under `{paths.storage}/data`, so a read-only profile mount no longer fails boot and receipts survive container recreation.
- **Gateway:** a successful response on a timer-driven bridge route (`/v1/bridge/profile`, `/profile/usage`, `/heartbeat`, `/latest`, `/manifest`) is emitted at debug rather than written to `logs`; failures still persist. A 5xx from `/v1/bridge/latest` is logged at `error`.
- **Authz:** `extract/authz.rs` passes the resolved `context_id` into `enforce_authz_pre_dispatch` instead of `None`, so a pre-dispatch decision is recorded against the context it authorized rather than one re-derived from the bridge session.
- **MCP proxy:** a proxied external-server execution claims the tool-call intent that asked for it and stamps the verified user and routed service on the cached session identity.

## [0.58.0] - 2026-09-21

### Fixed

- **Gateway:** Anthropic routes whose catalog model declares `prompt_caching` receive a five-minute top-level automatic-cache directive by default, including OpenAI-compatible OpenCode requests translated to the Messages API. Client cache directives take precedence, fallback eligibility is recalculated, and `gateway.automatic_prompt_caching: false` disables injection.
- **Gateway:** `/v1/models` and `/v1/bridge/profile` advertise canonical visible model IDs only; aliases and hidden legacy models remain routable without appearing in managed agent pickers.

## [0.57.0] - 2026-09-19

### Added

- **MCP proxy:** external server configuration accepts `tools.<name>.arguments`. Configured values replace matching client arguments before governance, audit and upstream dispatch; other arguments are preserved. Missing or non-object argument containers are replaced with an object containing the configured values.

### Fixed

- **Gateway:** `GET /v1/bridge/manifest` honours `Cache-Control: no-cache` by rebuilding the resolved catalogue instead of using the 60-second per-user memo.

## [0.56.0] - 2026-09-18

### Added

- `routes::gateway::bridge_resolved::resolve_for_user(ctx, services, profile, user_id)`: one catalogue resolution per user — disk catalogue with the managed overlay, filtered candidate, plugin bundles — memoised in `MarketplaceCache` under `ResolvedKey` (disk fingerprint + user + managed stamp). `bridge_manifest` and `bridge_plugin_file` both call it; the file route is authenticate → resolve → `candidate.plugins.any(id)` → `bundles.get(id).get(path)`, and `plugin_is_granted` is removed.

### Fixed

- `services::proxy::ServiceResolver::resolve` reconciles a running internal MCP server's stored port against `McpServerConfig::spawn_port()` (`stale_port(db_port, config_port)`), rewrites the row via `ServiceRepository::update_service_port` on a mismatch and proxies to the real port; a row left by an earlier run under a different `services.port_offset` no longer 502/503s forever.
- `services::proxy::backend::ResponseHandler` drops the upstream `content-length`, `transfer-encoding` and `content-encoding` from an external MCP response: the audit tap rewrites the buffered body and reqwest has already decoded it, so carrying the upstream length made hyper panic on the mismatch and drop every stamped `tools/call` result from an external server.

## [0.55.0] - 2026-09-17

### Breaking

- **Breaking:** `services::gateway::audit::payload::slice_payload(bytes, cap_bytes)` takes the retention cap; `GatewayRepositories` gains `payload_cap_bytes` and `with_payload_cap`, set from `governance.audit.payload_cap_bytes` in `gateway_repositories`.

### Added

- Gateway provider failover (`services::gateway::service::failover`): a route's `fallback_provider` serves the request when the primary exhausts its 429/503 retries, answers any other 5xx, or is unreachable — the governed request is re-bound (`ScannedDispatch::rebind`) and sent once more under the same retry policy. `ProviderBreakers` keeps a per-provider circuit breaker from the provider's `resilience:` settings so a failing primary is skipped without spending its budget. The audit row records `served_provider`, `route_match` appends `failover:<from>-><to>`, and `GatewayAudit::reprice` bills at the serving provider's catalog rate. Metric `gateway_upstream_failovers_total{from,to,reason}`.
- Gateway audit stores the prepared body's `tools` array in `ai_request_payloads.prepared_tools` whenever it records `prepared_body_sha256` (`audit::payload::prepared_tools`), including after a secret-sanitising re-prepare; a re-prepared body without tools clears the earlier slice. The stored-body cap is the profile's `governance.audit.payload_cap_bytes` instead of a 1 MiB constant.
- `routes::admin::services::ServicesRefresh::run(actor)`: the in-process handle to the fetch-verify-compose-reconcile pipeline behind `POST /admin/services/refresh`, handed to every extension router as `Extension<ServicesRefresh>`; one process-wide `RefreshLock` guards the route and every handle.
- `services::gateway::artifact_scanner::ArtifactScanner` runs the gateway safety scanners over an ingested tool result; `audit::tool_results` replays gateway `tool_result` blocks through `ArtifactIngest`. The proxy tap (`services::proxy::audit::tap`) ingests every proxied tool result and stamps the execution id into the response `_meta`; **Breaking:** `McpAudit::new` takes `Option<Arc<ArtifactIngest>>` as its second argument.
- The `/api/v1/mcp/registry` `port` field is `Option<u16>` (`null` for an `external` server).
- Every failed `/v1/bridge/latest` and `/v1/bridge/download/{platform}` resolution logs its status and reason.

### Changed

- The server builder takes the gateway-policy repository from `AppContext::ai_repositories().gateway_policies` instead of constructing one.

## [0.54.0] - 2026-09-16

### Removed

- The evaluation engine's HTTP surface is gone: `/api/v1/campaigns*`, `/campaign-runs`, `/campaign-diagnostics`, `/source-changes`, `/experiments*`, `/budgets*`, `/evaluation-revisions*`, `/evaluation-suggestions*`, `/evaluation-approvals*`, `/revisions/{id}/workspace`, `/evaluator-capabilities` and the `/api/v1/evaluation/worker/*` transport. The managed routes that shared the tree (`/sources*`, `/revisions/{id}/bundle`, `/source-verifications*`, `/operations/{id}`, `/inventory*`, `/publications`, `/resources/{id}/publications`, `/analytics/*`, `/consumer*`, `/consumer-devices*`) are unchanged on the wire and now live in `routes::managed` behind `ManagedState`; `OperationResult::ApprovalDecision` is no longer a variant.
- The gateway no longer consults the evaluation engine: `dispatch_policy` returns the policy alone, pricing always resolves from the catalog, retries always follow `current_policy()`, and `Settlement`, `GatewayRepositories` and the audit opener carry no evaluation repositories. `AuthedPrincipal::Execution`, the `spexec_` credential path in `authenticate` and `McpContextMiddleware::with_execution_capabilities` are gone; `authenticate` takes four arguments and `otel::handle` three.

### Breaking

- **Breaking:** `GatewayRequestContext` gains `evidence: ClientEvidence` and `GatewayRepositories` gains `client_evidence`; `RejectionPartial` and `PreparedRequest` carry the evidence. `POST /v1/bridge/heartbeat` answers 401 when the body's `session_id` differs from the token's session.

### Added

- `POST /admin/services/refresh` imports a recomposed services bundle in place: a changed composition is loaded through the loader's `current` link, its entitlements reconciled into the authz tables and the skill inventory refreshed in the running process; the reply carries `reconciled` and `restart_recommended`, and a repeat import measures `changed` against the served composition. Two refreshes never fetch at once. `reconciled` is true only when a projection ran; the projected config is read from the recomposed tree's own path, not the boot-time root; an unreadable cached bundle manifest recommends a restart instead of being treated as owning nothing. The managed OpenAPI document is titled `Managed resources API` and no longer describes evaluation.
- Gateway requests are classified through `wire::origin::classify` once the principal and body are known (`routes::gateway::messages::extract::attribution`); the evidence row is written beside every admitted and rejected request. `x-systemprompt-client` outside the vocabulary, or `x-systemprompt-client-attestation` from a non-bridge principal, is a 400. `AuthedPrincipal::is_bridge`.

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `EvaluationWorkerState::builder(EvaluationRepositories)` takes the application's repository bundle instead of a `PgPool`. Migrate by passing `ctx.evaluation_repositories()`.

### Added

- The feedback contract surface under `/api/v1` (`routes::evaluation`): campaigns (`/campaigns`, `/campaigns/{id}/{transitions,experiments,holdout-proposals}`, `/campaign-runs`, `/campaign-diagnostics`, `/source-changes`), budgets, sources (`/sources`, `/sources/{id}/verification-bindings`), evaluation revisions and workspaces, publications and publication history, source verifications, evaluation approvals and decisions, suggestions, experiment pages and cancellation, consumer devices (`/consumer-devices/{id}/credential`, `/revocation`, `/consumer-devices/enrollment`), consumer evidence (`/consumer/receipts`, `/consumer/session-bindings`, `/consumer/invocations`, `/consumer/resources/{resource}/publications/{publication}/bundle?host=`), consumer grants, inventory (`/inventory*`), snapshot analytics (`/analytics/snapshots[/portfolio|/{resource}]`, `/analytics/jobs`, `/analytics/live`, `/analytics/status`) and fenced operations (`/operations/{id}`). Worker routes stay at `/api/v1/evaluation/worker/*`.
- `GET /api/v1/openapi.json` serves the generated OpenAPI 3.1 contract; every feedback route answers `application/problem+json` (`contract::Problem`), bounds path identifiers (512 bytes), query parameters (8 KiB, 128/512-byte keys and values), JSON bodies (1 MiB, 32 levels) and requires a 1–200-byte `Idempotency-Key` on idempotent operations; a cookie-authenticated mutation whose `Origin` does not match `api_external_url` is refused (`optimization_origin::protect`).
- The reporting worker is spawned with the server (`systemprompt_runtime::reporting::spawn`) and joined on shutdown.

### Changed

- `/health` reports the relay as `not_started`, `reconnecting` or `stopped` from the bridge handle; shutdown cancels the relay instead of aborting it. Context and webhook routes read the local fan-out counts through `RouteOutcome::into_local_logged`, which warns when the cross-replica relay failed.
- The gateway and the external-MCP proxy evaluate governance through the `AppContext` engine (`DispatchInputs.governance`) instead of a process global.
- The cross-replica event bridge always starts (the write pool is no longer optional); request guards deny with `503` when the pool is closed.
- Manifest and plugin-file routes read the catalogue and bundles through the context-owned `MarketplaceCache`; the manifest's `issued_at` / `not_before` / `min_bridge_version` are typed.
- The gateway's evaluation repositories read request usage and session liveness through the shared-layer seams.
- `POST /api/v1/campaigns/{id}/transitions` forwards a typed `CampaignTransition`; campaign, approval and comparison responses serialise the typed statuses (wire form unchanged).
- The gateway route group (`/v1/*`) is rate-limited by `rate_limits.gateway_per_second`, keyed by identity or client IP like every other group.
- `POST /v1/otel` and `/v1/otel/{rest}` require a gateway credential (bridge JWT, API key or execution capability) and an attested `x-session-id`; an anonymous OTLP write answers 401 instead of being stored. `otel::handle` takes the JWT extractor, `AppContext` and `GatewayRepositories`; the credential-free decode path is `otel::ingest_envelope`.
- An MCP request carrying an invalid, revoked or orphaned bearer is refused with 401; only a request with no `Authorization` header falls through to the session context for the RFC 9728 challenge.
- An execution capability (`spexec_`) is scoped against the original request path, so the nested `/api/v1/mcp/evaluation_fixture/mcp` route admits it; the scope check runs before the capability is verified.
- A gateway accounting failure is retained on the `ai_requests` row (`mark_accounting_failed`) and never replaces a settled provider receipt; the receipt journal records the failure alongside the completion.
- Consumer problems are aligned across authentication, extraction and domain failures; retry status is isolated per operation; the problem-JSON normalisation guard is one match.
- `GET /analytics/jobs/{operation}` and the holdout proposal routes parse typed `AnalyticsSnapshotJobId` / `EvalHoldoutProposalId` path segments.
- `routes::evaluation::campaigns::OptimizationState` is the evaluation admin router state: the `SkillOptimizationOrchestrator` is built once at mount time instead of per request; `AppContext` is reachable through `FromRef`.

### Fixed

- `GET /bridge/manifest` answers 500 and signs nothing when the revocation list or the enabled-host preferences cannot be read, instead of serving a manifest with no revocations and every instance host enabled.
- The device-credential consumer routes answer 401 only for an unknown or revoked credential; a storage failure while checking it keeps its 5xx classification, and profile, services-config and catalogue failures are logged.
- A campaign setup diagnostic records the code derived from the failure (`StorageUnavailable`, budget, template) instead of `InvalidInput` for every error.
- The feedback snapshot stream owns its forwarder task, logs a generation read failure once per transition, and the `feedback_snapshots` listener relay is held by the `AppContext` and joined on shutdown instead of living in process statics.
- An MCP request carrying an invalid, revoked or orphaned bearer is answered with the RFC 6750 §3.1 challenge (`WWW-Authenticate: Bearer … error="invalid_token"` plus the RFC 9728 `resource_metadata`) and an `invalid_token` body, instead of the generic 401 that dropped the error code.
- The authorization endpoint attaches `redirect_uri` to an error response only after confirming it is registered for `client_id`; an unknown client or unregistered URI renders a 400 error page with no `Location` (RFC 6749 §4.1.2.1). A registered redirect that already carries a query is appended with `&`.
- The MCP proxy stores and forwards the caller's roles on session-only follow-ups, so role-granted servers admit proxied calls.
- The bridge release feed answers 503 when its configured GitHub token secret cannot be resolved instead of calling GitHub anonymously; the Teams inbound route answers 503 when the app password or services config is unavailable instead of acknowledging and dropping the activity.

### Removed

- `POST /v1/auth/bridge/mtls`, `auth::mtls`, `auth::MtlsRequestBody` and the `mtls` entry in `GET /v1/auth/bridge/capabilities`; the bridge no longer has a device-certificate provider.
- `GET /bridge/profile` answers 503 and `POST /admin/services/refresh` answers 500 when the secrets store is not initialised, instead of treating every secret as absent.
- An upstream error body that cannot be read is recorded as `<unreadable body: …>` in the gateway error.
- A gateway deployment that registers request guards but has no database pool denies the request with `503` (`GatewayDenyKind::Unavailable`) instead of skipping the guards.
- Extension routers that declare a reserved `/api/` prefix are refused at mount time.

## [0.52.0] - 2026-09-14

### Breaking

- The gateway requires the `encryption_master_key` secret (32 bytes as 64 hex characters) whenever it is enabled: `GatewayJournal::open` validates it at router construction and the server refuses to start without it, instead of failing every `/v1/messages` at admission. With `secrets.source: env` the key must also be listed in `SYSTEMPROMPT_CUSTOM_SECRETS`.
- `GatewayRepositories::new` takes the `GatewayJournal`; `gateway_router` returns `Result<Option<Router>>`. The repository bundle no longer carries a raw `PgPool`.
- A `metadata.user_id` that is not a string, or a `_session_` suffix that is not a UUID, is rejected with 400 instead of silently falling back to the conversation-derived context.

### Added

- Evaluator worker routes under `/api/v1/evaluation/worker`: `claim`, `assignment`, `events`, `access`, `heartbeat`, `evidence`, `complete`, `approval`, `measurement`, `cleanup` and `reconcile`, authenticated by worker credential.
- MCP requests may carry an execution capability (`spexec_` token); the middleware binds it to the execution's session and confines it to the `evaluation_fixture` service — any other service answers 403.

### Changed

- Gateway admission now propagates request and governance persistence failures before provider dispatch. Session and trace identity are required, and pricing is pinned for every request.
- Terminal gateway accounting uses encrypted, bounded, profile-scoped receipts with replayable database settlement through `AiRequestRepository::settle`. Failed storage preserves terminal evidence for recovery; abandoned admissions retain an explicit unknown-usage failure.
- Receipt recovery runs once at server start and every 30 s on a task owned by the run loop and aborted at shutdown; admission only reserves a receipt. An unreadable receipt is quarantined as `<name>.bad` and a receipt whose settlement fails is retained for the next pass, neither blocks other receipts or the request path. The journal bound is 4096 receipts per replica.
- Captured tool calls in a receipt carry a typed `AiToolCallId`.
- The bridge release feed authenticates to GitHub with the secret named by `gateway.bridge_releases.token_secret`, resolved through `SecretsBootstrap`, instead of reading the process variable named by the former `token_env`.
- The recovery task also fails `pending` `ai_requests` rows older than one hour with `settlement never arrived; usage unknown`: a receipt lives on its replica's disk, so a replaced machine can no longer settle its in-flight requests and they must not stay open.

## [0.51.0] - 2026-09-11

### Breaking

- **Breaking:** `gateway::service::credentials::google::{ServiceAccountKey, access_token}` are re-exports of `systemprompt_security::google`; `ServiceAccountKey::parse` returns `Result<Option<Self>, CredentialError>` and `access_token` returns `Result<AuthHeader, CredentialError>` rather than `anyhow::Result<String>`. The token exchange itself is unchanged.
- **Breaking:** `routes::admin::services::refresh` is public and takes `RefreshQuery { restart }`.

### Changed

- `GET /v1/models` returns the whole advertised catalog. `x-inference-protocol` is still parsed and an unknown tag (or `backend`) rejected, but it no longer narrows the response: the gateway transcodes every inbound wire to every provider wire, so a client that speaks one family is served every advertised model.
- Credential resolution fills a `{project}` segment in the provider endpoint from the service-account key's `project_id` (`credentials::fill_project`). An endpoint that asks for a project but is paired with a plain API key is refused at dispatch rather than guessed, because an API key names no project.
- The A2A route no longer dispatches the push-notification config methods.

## [0.50.0] - 2026-09-10

### Breaking

- **Breaking:** `quota::precheck_and_reserve` takes a trailing `QuotaFaultMode`, and `PolicyResolver::resolve` takes one and returns `Result<GatewayPolicySpec, PolicyUnavailable>`. Migrate by passing `config.quota_fault_mode` and handling the error.
- **Breaking:** `quota::post_update_tokens` returns `AccountingOutcome` instead of `()`. Migrate by passing the result to `record_accounting_outcome`.

### Added

- `GET /api/v1/admin/services/status` reports the active services root, its provenance and the failure text behind any fallback, plus each source's digest, version, content hash and fetch time.
- `POST /api/v1/admin/services/refresh` re-runs the boot-time resolution and reports whether the composition changed. The running process keeps its old root either way; `?restart=true` asks the supervisor to bring it back on the new composition, and only when something changed. A single-flight lock refuses a concurrent refresh with a conflict rather than queueing it behind a multi-megabyte download.
- `GatewayAudit::mark_upstream_start` and `mark_upstream_end` bracket the provider call, and the terminal `ai_requests` row carries the result as `upstream_latency_ms`. The completion log line adds `gateway_overhead_ms`. The bracket closes when the adapter returns for a buffered outcome and when the tapped stream terminates for a streamed one, and never reopens.
- The `sync` file routes and the `rules` marketplace component: `rules` joins the allowed service directories served by `/sync/files` and the archive, and `/bridge/manifest` carries the manifest's `rules` entries.

### Changed

- The sync archive route packs through the loader's bundle packer and shares `FileEntry` with the bundle manifest instead of declaring its own copy of the type.
- A quota window the gateway cannot evaluate — the subject attribute provider errored, answered with no value, or is not registered — is logged with the subject and window, and under `gateway.quota_fault_mode: closed` denies the request instead of being skipped.
- A failed gateway policy read is logged with `quota_fault_mode`; under `closed` the request is denied rather than served under a permissive policy. The permissive fallback drops safety scanning as well as quota windows, so `open` deployments serve those requests unscanned.
- A failed post-response quota accounting write is reported through `AccountingOutcome`; under `closed` the request is additionally recorded as failed, since the response has already been served and cannot be denied.

### Fixed

- `QuotaWindow.max_input_tokens` and `max_output_tokens` are enforced in the gateway pre-check alongside `max_requests` and `max_cost_microdollars`. They were accumulated into the bucket but never compared, so a configured token ceiling had no effect.
- Slack replies and Slack profile reads use a guarded outbound client. A reply targets the caller-supplied `response_url`, so it needs the connect-time SSRF guard rather than the plain client the operator-configured endpoints use; the reply is abandoned with an error log when no guarded client can be built.
- Gateway image fetching relies on the guarded client's resolver instead of resolving the hostname itself, so every redirect hop is checked as well as the first connection.

## [0.49.0] - 2026-09-09

### Breaking

- **Breaking:** Gateway authentication takes an injected execution-capability repository and exposes an execution principal variant.
- **Breaking:** `gateway::pricing::resolve` returns `Result<ModelPricing, MissingPricing>`. Migrate by handling missing prices explicitly.

### Added

- The bridge release feed caches its GitHub resolution per platform for five minutes behind one shared HTTP client, and serves the last resolved release when GitHub fails. A fleet checking for updates on a timer used to cost two GitHub calls per bridge per check, and an upstream blip was a 502 for every bridge at once.
- `/bridge/manifest` carries the instance's `bridge_policy.auto_update`.
- Authenticated evaluation workers can retrieve frozen assignments and submit ordered execution events through `/assignment` and `/events`; assignment responses disable caching.
- Added the authenticated evaluation worker access endpoint and execution-only gateway authentication. Evaluation audit records carry job attribution.
- Environment-scoped evaluation worker endpoints authenticate credentials and reject foreign or stale lease mutations.

### Changed

- Evaluation gateway dispatch requires a persisted audit row, reserves budget before sending and settles only completed, recorded usage.
- Evaluation requests use selected-provider pricing consistently for admission and completion and reject unbudgeted routing selectors or safety scanners.

### Fixed

- A completion whose model has no configured pricing still writes its terminal `ai_requests` row. Resolving pricing at completion had become fallible and returned before the update, so a request already spent upstream was left in `processing` with no cost, no tokens and no response recorded. Dispatch refuses an unpriced model before the audit is opened, so a miss at completion means the rates moved mid-request; it is now warned about and billed at zero rather than erasing the record.
- Reject missing gateway pricing before dispatch instead of reporting an unknown charge as zero.

## [0.48.0] - 2026-09-08

### Changed

- Teams inbound resolves Bot Framework endpoints from `TeamsAppConfig.endpoints`; `MessagingError::user_message` is always the opaque sentence (detail remains on `Display`).

### Removed

- The `test-api` Cargo feature; route helpers (gateway messages auth/dispatch/extract, OTel convert/ingest, OAuth token-exchange and client-credentials internals, webhook payload helpers) are public in their own modules.
- The `test-api` service seams; gateway protocol codecs, gateway service stages, stream tap accumulator, proxy engine/auth/resolver, server lifecycle/shutdown/health, and middleware helpers are public in their own modules, and the delegating `*_test_api` wrappers are gone.
- `ThoughtSignatureCache::poison_lock`.

### Fixed

- Recover gateway conversations by sanitizing detected secrets in the exact provider-bound payload, including resent system prompts and history. Preserve tool-call pairing and signed payloads, recheck repaired content before forwarding, audit sanitization, and report `x-systemprompt-recovery-count` on buffered and streaming responses. Unsafe repairs and incomplete inspection return `prompt_repair_required` guidance. Enforced MCP actions remain blocked; warn-only and disabled policies retain their behavior.
- Enforce and audit the governance policy chain before forwarding external MCP tool calls.
- Validate external MCP session ownership across replicas and preserve bindings when upstream deletion fails.

## [0.47.0] - 2026-09-06

### Added

- upstream `429` and `503` responses receive up to four total attempts before any response bytes are relayed. Backoff starts at 1s, caps at 30s, adds 25% jitter and honors longer `retry-after` values. Other and exhausted responses relay verbatim. `gateway_upstream_retries_total` records retries.
- Gemini URL-image fetches enforce timeout, a streaming 5 MiB limit, content-type validation, resolved-address checks and per-hop redirect validation. Loopback is not implicitly trusted. Fetch failures distinguish caller errors (400) from upstream failures (502); other provider wires retain native URLs.
- Google secrets with `type: service_account` use RFC 7523 token exchange, per-secret caching and early expiry. Exchanged tokens use bearer authorization; API keys use `x-goog-api-key` on buffered and streaming requests.
- `GET /v1/bridge/manifest` carries `marketplaces` for each enabled marketplace with the plugin ids that survive the per-user filter, and manifest assembly unions every enabled marketplace instead of resolving one active one. Two enabled marketplaces without a default selector now assemble rather than failing closed.
- `reasoning_tokens` is persisted on `ai_requests` by the gateway audit and read back through the log surfaces, so thinking spend is visible where cost is read.

### Fixed

- **Security:** admin provisioning validates the address it is handed. `get_or_create_admin` looked up, provisioned and assigned the `admin` role on whatever string reached it, so `resolve_admin_with_fallback` with `"not-an-address"` created that literal as a user and made it an admin. This is the path that mints admin-tier session tokens. It validates through `Email::try_new` before any lookup or write, the validator the rest of the CLI already applies to `--admin-email`.
- `buffered_body_defect` rejects malformed or empty upstream success bodies with 502 and a failed audit record containing an excerpt. Objects with valid usage but no text remain supported; warnings include at most 512 body bytes.
- A reply the wire cannot parse is an upstream error rather than a free empty turn. All four buffered parsers turned a top-level deserialisation failure into an empty canonical response, charging nothing and logging nothing; `parse_response` returns `Result` and the gateway maps it to a `502` with the wire named and a body excerpt logged. Per-field `serde(default)` leniency is unchanged.
- Streams lacking a terminal event emit dialect-specific failure: Anthropic `event: error`, Chat Completions error plus `[DONE]`, or Responses `response.failed`. Translation and passthrough preserve upstream errors and blocked-prompt feedback.
- **Breaking (wire semantics):** normalized `input_tokens` excludes cache reads for every provider. Buffered and streaming adapters separate cached tokens from total prompt usage; Anthropic response rendering includes cache counts.
- Chat Completions holds the finish reason until stream completion and emits the usage-only chunk before `[DONE]` when requested. Anthropic terminal deltas report accumulated output usage.
- **Breaking (request validation):** unsupported `tool_choice` values return `invalid_request_error`. Callers must use the grammar of their selected inbound API surface.
- Every terminal signal that silently discarded a tool call is closed. `CanonicalStopReason::with_tool_use` is the single rule — a generic end-of-turn beside a tool call becomes `ToolUse`, and truncation always wins, because a call cut mid-arguments carries unparseable JSON. It is applied at openai_chat buffered and streaming, anthropic buffered, gemini and openai_responses (both of which resolved tool use before truncation), the stream tap's accumulator, and the tap's repeat-stop guard, which covered only the terminal render and let an Anthropic upstream end the turn twice with the second frame saying `end_turn`. Streamed `reasoning_content` on openai_chat is also parsed on the delta path, where a thinking model's entire trace was being dropped.
- The Anthropic streaming codec carries block state, so a `tool_use` block opened several frames earlier is known at the terminal. The bytes rendered to the client never pass through the audit accumulator, so the audit read `tool_use` while the client read `finish_reason: "stop"` beside a fully-formed `tool_calls` delta and dropped the call. `AnthropicStreamState` also absorbs the message-id tracking all three callers were doing by hand.
- Same-wire Anthropic passthrough declares tool use. The lane relays the upstream body unparsed, so the canonical correction never ran there and an upstream declaring `end_turn` beside a `tool_use` block reached the client as a finished turn. The lane stays byte-faithful and rewrites exactly the `stop_reason` token when the body contradicts itself, buffered and streaming alike.
- The reasoning-token invariant is enforced rather than assumed. `reasoning_tokens` is a breakdown of `output_tokens`, never an addition, but the OpenAI-compatible third parties (Cerebras, Moonshot, Qwen) were only assumed to follow it because they copy the field name, and one reporting additively under-bills silently. `CanonicalUsage::normalise_reasoning` folds the count into `output_tokens` and warns with the provider named when a breakdown exceeds its parent or a wire total overshoots by exactly the reasoning count.
- Model limits resolve by the requested catalog id, not the upstream name. `find_model` matches ids and aliases, so passing the upstream name returned `None` for every provider whose ids differ from what it sends upstream — both Vertex entries lost their output cap and thinking budget, which is why the MaaS thinking models still returned empty text at `max_tokens: 128`.
- The upstream model name comes from the catalog entry the route resolved to. `ProviderModel::upstream_model` was parsed, validated and read by nobody: all three dispatch sites resolved from the route alone, which is invisible only while the two names agree. One `qwen.*` route cannot carry a different upstream name for each of the nine models under it. `effective_upstream_model_for` falls back through a route-level override, then the catalog's per-model name, then the requested id; the governance check was comparing requirements against a name that could differ from the one actually sent.
- A truncated buffered Responses turn is marked incomplete. The renderer hardcoded `"status": "completed"` and emitted no `incomplete_details`, so a turn cut at `max_output_tokens` reached the client as a finished one; it now mirrors the streaming terminal exactly.
- The Responses body no longer emits a `stop_reason` key the contract does not define. Both lanes express the verdict as `status` plus `incomplete_details`, and an item cut mid-arguments is `status: "incomplete"`.
- A provider whose `api_key_secret` does not resolve is demoted to `surface: backend`, so its models leave `/v1/models` and every client picker instead of 502-ing when someone picks one. An uninitialised secret store means "unknown", never "absent" — several entry points load services with no secrets at all, and demoting there would empty the catalog.
- The MCP proxy resolver's restart retry is bounded. It recursed on `attempt_restart` returning `Ok`, but starting nothing — an unregistered name filters to an empty target list — also reports `Ok`, so a crashed row that never recovered recursed until the stack was exhausted, killing the API process on a single proxied request. It re-reads the row and returns it only when the status is actually running.
- `validate_self_issued` takes the JWT header its only caller already decoded, instead of re-decoding it into an error arm that could not execute. `resolve_context_id`'s empty-context branch and the session-lookup fallback behind it are deleted: `ContextId` is UUID-validated on every construction path. `monitor_all_agents`' `process_exists` re-check on a `Running` row is deleted: `list_all_agents` already downgrades a dead pid to `Failed`.

### Changed

- **Breaking:** `CanonicalUsage` is the only usage type. `CapturedUsage` and `CostTokens` are deleted along with the gateway's `CapturedUsage → CanonicalUsage → CapturedUsage` round trip, `ModelPricing::cost_microdollars(&CanonicalUsage)` prices all four billable classes on both paths, and `CanonicalUsage::billable_total` is the single definition of `tokens_used`.
- `upstream_model_for` moves from `GatewayRoute` to `ProviderEntry`: the mapping is provider knowledge, not routing knowledge.
- The stream tap's abort and tail rendering move to `stream_tap/abort.rs`; both answer what the caller is told when a tapped stream ends. No behaviour change.

## [0.46.0] - 2026-09-04

### Changed

- The gateway treats a `Decision::Warn` verdict as an allow and records it, so a governance policy in warn mode no longer refuses an inference request.
- The safety stage honours `safety.mode: warn`: findings are scanned and persisted in both directions and the request and response block lists stop refusing. A gateway policy row declaring only `safety.mode` now merges, where before it was dropped for carrying no scanners or categories.
- The quota stage honours `quota_mode: warn`: an exhausted window no longer answers 429. The breach is logged and written to `governance_decisions` as a `warn` under policy `quota`, carrying the same message the refusal would have, so `infra logs governance report` prices it beside the chain's warnings. A policy row declaring only `quota_mode` merges by the same rule as `safety.mode`.

## [0.45.0] - 2026-09-03

### Fixed

- The `request` tracing span is opened once per request. `PublicContextMiddleware` was applied as a global router layer and again per route through `with_auth`, and both opened the span, so every log line carried `user_id`, `session_id`, `trace_id` and `context_id` twice. The global layer now only seeds the fallback context; the route-resolved context opens the span.

## [0.44.0] - 2026-09-02

### Fixed

- **Security:** the admin CLI gateway no longer logs raw argv. `admin config secret set <name> <value>` takes the secret as a positional argument, so every secret set through this route landed in the log store in plaintext. The argv is passed through `sanitize::redact_argv`, which replaces inline flag values, the element following a sensitive flag, the `secret set` positional and any URL with embedded credentials, while keeping the flag and secret names.
- Gateway access logs include header and terminal phases. Terminal records capture total duration and streaming outcomes, using 502 for upstream stream failures and 499 for client disconnection.
- `GatewayAudit::complete` logged `cost_microdollars` computed from four token buckets while omitting `cache_creation_tokens`, so a cost driven by cache writes could not be reconciled against its own log line. It now logs `cache_creation_tokens` and `tokens_used`.
- `GatewayAudit::fail` logged at `info` with neither latency nor a status. It logs at `warn` with `latency_ms`, the `RequestStatus`, `wire_protocol`, the served model alongside the requested one, and `tokens_recorded: false` — `update_error` writes no usage columns, so the zeros on a failed row mean "not recorded", not "nothing consumed".
- `FinalizeDecision::Fail` carries a `FailCause` instead of a bare string, separating an upstream mid-stream failure from a stream truncated without a stop event.

## [0.43.0] - 2026-09-01

### Fixed

- **Security:** `GET /v1/bridge/plugins/{id}/{*path}` authorizes plugin access through the caller's manifest candidate and marketplace filter. Plugins absent from that candidate return 404.

### Added

- The bridge host route accepts `opencode`, and validates enabled hosts against `systemprompt_models::bridge::profile::KNOWN_HOSTS` rather than its own private list.

## [0.42.0] - 2026-08-31

### Changed

- Session establishment has a two-second timeout. Database failure or timeout produces an untracked context without a user or token and a throttled warning. Public routes can continue; protected routes still require authentication and untracked visits are excluded from analytics.
- The health probe is bounded and reports which version answered.
- Gateway model resolution honours the server-side default model.

## [0.41.0] - 2026-08-28

### Changed

- The MCP reverse proxy no longer overwrites the request context's `agent_name` with the target server's name; the caller's own agent identity reaches the MCP server, and the callee is recorded as `server_name` as before. A2A services still take their own name as the handling agent.
- Gateway governance audits record the OAuth `client_id` from the validated bearer token.

### Fixed

- A client-supplied `x-agent-name` that fails `AgentName` validation (empty, or the reserved `unknown`) is ignored with a warning instead of panicking the request handler. A proxied service whose name fails the same validation answers `400` (`invalid_service_name`).

## [0.40.0] - 2026-08-26

### Added

- OpenAI Chat Completions inbound surface: `POST /v1/chat/completions` (canonical parse + `chat.completion` / SSE render + OpenAI error envelopes), `/v1/models?format=openai`, and a byte-preserving raw outbound lane for chat-to-chat relays. `stream_tap` renders terminal frames exactly once when a provider emits `MessageStop` more than once.

### Changed

- Secret-scan denials carry per-part provenance from `GovernedInput::Prompt { parts }` — a denial names the leaf that matched (`system`, `messages[i].<role>`, `forwarded.<leaf.path>`) instead of `prompt.text`.

## [0.39.0] - 2026-08-25

### Added

- Gateway dispatch enforces route `requires:` governance (`european`/`no_retain`): an unsatisfied requirement is denied pre-dispatch with a policy audit record, and the route-match descriptor carries `requires:<flags>`. The dispatch-time check is what covers selector-refined routes and models absent from the registry, which the boot-time validation in `systemprompt-models` cannot see.

## [0.38.0] - 2026-08-25

### Added

- `PreparedDispatch`/`GovernedDispatch`/`ScannedDispatch` in `services/gateway/service/stages.rs` make the dispatch order — build wire payload, govern, scan, send — reachable only in sequence.

### Changed

- **Breaking:** `SafetyScannerRegistry::get(name)` is `create(name, &SafetyConfig)` and returns an owned scanner. `heuristic` is a registered built-in rather than a special case in `finalize`, `names()` is sorted, and an extension registering under a built-in's name is rejected and logged instead of shadowing it.

## [0.33.0] - 2026-08-20

### Added

- The OAuth authorize endpoint redirects to `security.login_page_url` (when configured) with the original query string instead of rendering the built-in WebAuthn form; `prompt=passkey` bypasses the redirect and renders the built-in form.

## [0.32.2] - 2026-08-19

### Fixed

- Gateway request logs record the client-visible path including the router prefix instead of the stripped nested path.

## [0.32.0] - 2026-08-19

### Changed

- `GET /v1/bridge/manifest` and `POST /v1/bridge/enabled-hosts` respect instance-level host gating: a host whose `external_agents` catalog entry sets `enabled: false` is omitted from the manifest's enabled hosts and cannot be enabled per-user (the endpoint returns `422`).

## [0.31.0] - 2026-08-18

### Changed

- `GET /v1/bridge/manifest` returns a `SignedManifestEnvelope`: the JCS-canonical manifest string as `payload` plus the signature over those exact bytes, making manifest fields forward-compatible for older bridges.
- The builtin `heuristic` safety scanner is constructed per policy from `safety.heuristic`, so each policy's phrase list applies; extension scanners registered under the same name still shadow it.

## [0.30.0] - 2026-08-07

### Added

- The signed bridge manifest carries `allow_claude_ai_connectors`, read from the services config's `bridge_policy:` block at manifest assembly, so an instance can re-allow claude.ai first-party connectors under the bridge's managed-MCP enforcement.
- `/v1/bridge/latest` and `/v1/bridge/download/{platform}` serve the bridge self-updater from the `gateway.bridge_releases` feed. Release assets live in a private repo the bridge holds no credential for, so the gateway resolves and proxies them; the advertised digest is read from the release's signed SHA256SUMS, never recomputed. An unconfigured gateway answers 404.

## [0.29.0] - 2026-08-04

### Fixed

- The WebAuthn registration endpoints (`register/start`, `register/finish`) honour `security.allow_registration` and return 403 `registration_disabled` when it is off. The flag previously hid the authorize page's register link but left the user-creating endpoints open.

### Added

- Gateway audit extracts the offered tool definitions from the request body into `ai_request_payloads.offered_tools`, matching the in-process inference path.
- `/health` reports `degraded` with `events: { "relay": "not_listening" }` when the cross-replica event relay has lost its listener. A replica in that state serves HTTP correctly while silently dropping every event originating on another replica, which previously showed as `healthy`.

### Fixed

- The event bridge takes the write pool rather than the read pool. `LISTEN`/`NOTIFY`, the outbox insert, and the retention prune all require the primary, so a deployment with a separate read URL pointed at a standby started a relay that could never listen. `write_pool()` falls back to the read pool when no write URL is configured, so a single-pool deployment is unaffected.

## [0.28.0] - 2026-07-31

### Breaking

- **Breaking:** `gateway::pricing::cost_microdollars` takes a `CostTokens` struct rather than two `u32` arguments, so the four same-typed counts cannot be silently transposed at a call site.

### Added

- The `urn:ietf:params:oauth:grant-type:jwt-bearer` grant (RFC 7523) redeems an ID-JAG for an access token, the redemption leg of MCP Enterprise-Managed Authorization. It shares its validator with the equivalent token-exchange call, which stays available, and both `/.well-known/oauth-authorization-server` and the per-server MCP metadata advertise the `urn:ietf:params:oauth:grant-profile:id-jag` profile so an EMA-capable client knows to present an ID-JAG rather than redirect the user.
- A token exchange is pinned to the resource its ID-JAG names. Without the binding an ID-JAG obtained for one MCP server could be redeemed against any other resource in the deployment's allowlist; the request may now omit `resource` or name the same one, and anything else is rejected. An ID-JAG minted without the claim still leaves the choice to the request, which keeps grants issued before this change redeemable.
- An ID-JAG exchange issues its token for the employee the assertion names — linked to a local account by `(iss, sub)` — rather than for the client's owner.

### Fixed

- Cache reads and cache writes are billed at their own rates instead of being ignored. For an agent loop resending a large cached prompt they are the bulk of the tokens, so costing on `input + output` alone understated the bill by an order of magnitude; `tokens_used` now counts all four buckets too.
- A streamed request is recorded as having reported usage only when a real usage event arrived. The `message_start` snapshot carries small non-zero placeholders, so token counts alone could not distinguish "billed usage reported" from "never reported", and the stream tap accepted the placeholder as the final answer.
- The stream tap takes the last usage snapshot outright rather than keeping the largest value per field. Every producer emits a complete cumulative snapshot, so the field-wise `> 0` guards were wrong twice over: they let a stale `message_start` estimate survive a real later zero, and they left `total_tokens` — which no producer sets on a delta — permanently stale.
- The stream tap merges a usage update rather than replacing its whole snapshot, so a frame stating only `output_tokens` no longer zeroes the input and cache counts `message_start` established. A count the frame does state wins even at zero, so a stale estimate still cannot survive a real later report. The Anthropic inbound render omits a count the upstream frame never stated instead of emitting it as zero.
## [0.27.0] - 2026-07-29

### Changed

- Gateway request guards receive the resolved request (requested model, route id, provider, streaming flag) and a `Forbidden` denial now renders a 403 without `retry-after`; quota-kind denials keep the 429 + `retry-after` path. Guard denials were previously all funnelled through the quota response, so an entitlement denial invited clients to retry forever.
- Gateway quota windows resolve their bucket subject per `QuotaWindow.subject`: `user` (default) keys on the requesting user; an extension dimension (e.g. `organization`) resolves through the registered `SubjectAttributeProvider`, first value wins, and a window whose subject cannot be resolved is skipped. `precheck_and_reserve` additionally denies once a window's `max_cost_microdollars` ceiling is spent, and `post_update_tokens` records the request cost computed by the audit (`GatewayAudit::complete` returns it).
- WebAuthn registration promotes a prior anonymous session's full history onto the new account via `UserService::promote_anonymous` (transactional, all user-data tables) instead of moving `user_sessions` rows alone. Promotion stays best-effort: registration never fails on a merge error, which remains repairable via `admin users merge`.

### Fixed

- Streaming completions debit quota buckets (tokens and the cost `GatewayAudit::complete` computes) and run the response-phase safety scanners; both were buffered-only, so streamed traffic bypassed token counters, `max_cost_microdollars` ceilings, and response-phase findings. A failed stream debits only its precheck reservation.
- Static assets whose filename carries no content hash are served `Cache-Control: public, max-age=0, must-revalidate`, the new `CACHE_STATIC_ASSET_REVALIDATE`. `asset_cache_policy` reserves `CACHE_STATIC_ASSET` for hashed names such as `app.4f3a9c1e.js` or `main-8ba7f21c.css`; `immutable` suppresses revalidation, so the `ETag` on these responses was unreachable and a redeployed asset could stay cached for up to a year. Files under the configured files prefix honour `files.cacheControl` when set.

## [0.26.0] - 2026-07-28

### Fixed

- The Anthropic-protocol inbound parser drops content blocks it does not model (`redacted_thinking`, `document`, `server_tool_use`, `web_search_tool_result`) instead of rejecting the whole request with a 400 — mirroring the response-side parse, which strips the same types before a client ever sees them. A client replaying history from a direct Anthropic session (web search especially) now degrades instead of failing. Unknown roles still reject.
- The OpenAI Responses inbound adapter round-trips reasoning items: the provider `id` and `encrypted_content` a client sends are parsed into the canonical model (an encrypted-only item with an empty summary is kept rather than vanishing), and rendered reasoning items carry the real upstream id on all three render paths — buffered, block-start, and terminal — falling back to the synthetic `rs_…` only when no provider id exists. The stream accumulator captures `encrypted_content` arriving at `output_item.done`, so terminal renders and the audit trail carry it.
- `ThoughtSignatureCache` stores Gemini signatures by conversation and tool-use ID and restores omitted signatures. Supplied signatures take precedence; entries expire after one hour of inactivity. This release’s process-local cache requires sticky routing for multi-replica recovery.

## [0.25.0] - 2026-07-27

### Changed

- Static assets, marketplace plugin files, and bridge plugin files all resolve their type through `systemprompt_models::mime` rather than three local tables. JavaScript is served as `text/javascript` rather than `application/javascript`, YAML as `application/yaml` rather than `text/yaml`, and served `text/*` responses — HTML and CSS included — now carry `charset=utf-8`.

### Fixed

- One safety finding no longer denies the rest of a conversation. `enforce_request_safety` matched `block_categories` against a bare category string with no notion of which turn raised the finding, so anything the built-in scanner found in the conversation history denied the current request. Blocking is now phase-aware: only a finding against the newest turn denies, unless `safety.history` is set to `block`.
- Duplicate `ai_safety_findings` rows are collapsed. A scanner emits one finding per match, so a message tripping two jailbreak phrases wrote two rows; findings are deduplicated by phase, category and scanner before persistence, on both the request and response paths.
- Gateway responses carry the authenticated principal to access-log middleware. Requests rejected before authentication use the platform fallback actor. Access records include `kind: access_log` for filtering.
- A request rejected before it authenticated no longer warns about a skipped audit row. It has no principal by construction, and forcing an `ai_requests` row would let anything probing `/v1/messages` write unbounded rows; the access-log entry records the rejection and its status, and the message drops to `DEBUG`.
- The rejection record writes `NULL` for provider and model rather than the literal `"unknown"`, and is stamped `rejected`.
- The `null` scanner resolves from the gateway scanner registry. It was exported and documented as the scanner to name when scanning is disabled but never registered, so naming it silently ran nothing.
- Static assets with a `webp`, `gif`, or `avif` extension are served with their image type instead of `application/octet-stream`. Core already classified `.webp` as a static asset, accepted `image/webp` on upload, and recorded it as such, but the serving table could not name the type it had just ingested. Because the same response sets `x-content-type-options: nosniff`, the browser is forbidden from recovering by sniffing, so such an image returned a clean 200 and silently never decoded.
- `.woff` is served as `font/woff`. It was served as `font/woff2`, a different format.
- Shutdown bounds connection draining separately from child teardown. The forced-exit deadline starts after drain completion or expiry, preserving the child-termination grace period. A second signal exits immediately.
- The scheduler startup event reports the configured job count alongside the discovered one.

## [0.24.0] - 2026-07-26

### Changed

- Scheduler initialisation failure is fatal: the server aborts startup instead of logging a warning and continuing. `run_bootstrap_jobs` runs only in that phase, so a rejected scheduler config previously left every boot-time job unexecuted while the process reported a successful start and passed its health check. Disable the scheduler with `scheduler.enabled: false`, which still starts cleanly.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** `POST /api/v1/sync/files` (the services-tree upload) is removed together with the cloud-sync feature; the tarball extraction helpers behind it are gone. `GET /api/v1/sync/files` and `GET /api/v1/sync/files/manifest` remain and back the new `systemprompt cloud backup` command.

### Added

- The client-IP resolver honours `Fly-Client-IP` under the same trusted-peer gate as `X-Real-IP` and `CF-Connecting-IP`.
- The session middleware logs an hourly-throttled warning when an untrusted private-range peer presents `X-Forwarded-For`, the signature of a proxy missing from `server.trusted_proxies`.

## [0.22.0] - 2026-07-20

### Added

- `ClientIp` request extractor and `resolve_client_ip*` helpers centralise originating-IP resolution against the trusted-proxy allowlist.

### Changed

- Session, OAuth token, and bridge handlers resolve the client IP once at the HTTP boundary and pass it into session analytics.
- The session middleware extracts request analytics exactly once per request and passes it down by reference. Establishing a session previously re-derived it — repeating the user-agent parse, referrer parse, and GeoIP lookup — two or three times.
- `X-Frame-Options` is emitted from the typed `FrameOptions` config and can be disabled.

### Fixed

- `user_sessions.ip_address` records the trusted-proxy-attested client IP instead of a spoofable hop-header value.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.21.0] - 2026-07-16

### Breaking

- `ApiServer` and `ServerConfig` are removed; `setup_api_server` returns the composed `axum::Router` and `run_server` takes the pre-bound listener. Migrate by calling `services::server::bind_and_serve(addr, events)` before context construction and passing the returned `EarlyServer` to `run_server`.

### Changed

- The server binds its TCP listener before bootstrap: `/api/v1/health` and `/health` return `200 {"status":"starting"}` (all other routes `503`) while migrations, content publish, and agent reconciliation run, then the full router is swapped onto the same listener. Platform health checks no longer fail during slow first boots; a bootstrap failure still exits non-zero with the listener closed. `is_ready`/`wait_for_ready` signal when the full router activates.

## [0.20.0] - 2026-07-15

### Changed

- `POST /v1/agent/contexts` creates contexts with `ContextKind::User`; CLI bookkeeping rows no longer appear in context listings backed by conversation analytics.

## [0.19.0] - 2026-07-02

### Added

- `GET /v1/bridge/manifest` includes the signed `artifacts` section of Cowork Artifacts-library documents.

## [0.18.0] - 2026-07-01

### Added

- External MCP servers are reachable over the MCP HTTP protocol: `POST /api/v1/mcp/{name}/mcp` mints a per-user provider bearer server-side and forwards the request to the provider, without exposing the provider URL or token to the client. Client-mediated `tools/call` requests are recorded per-user in the tool-execution audit.

## [0.17.0] - 2026-06-24

### Added

- Slack, Teams, and messaging gateway routes that verify inbound chat requests and dispatch them to A2A agents under the standard authorization pipeline.
- `/v1/auth/bridge/session-pat` route minting a durable personal access token from the one-time bridge exchange code, plus device-PAT issuance.
- `GET /health` reports `"status": "degraded"` (HTTP 200) with a `scheduler.degraded_jobs` list when the scheduler skipped jobs at startup because their configured owner did not resolve.

### Changed

- The gateway captures cache-token usage (`cache_read_tokens`, `cache_creation_tokens`) from buffered and streaming provider responses and records it on the request's audit row, so cache hits and their token counts are now persisted alongside input/output totals.
- Gateway route resolution evaluates a route's `when` request-shape predicates and any registered `RouteSelector`, and records how the route was chosen — the matched predicates and/or the selector that fired — in the new `ai_requests.route_match` audit column.

## [0.16.1] - 2026-06-22

### Added

- The token endpoint issues and consumes ID-JAG assertions via RFC 8693 token exchange (Enterprise-Managed Authorization), with single-use replay rejection.
- OAuth and MCP discovery metadata advertise `subject_token_types_supported` and `issued_token_types_supported`, and MCP protected-resource metadata advertises the EMA extension for resource-bound servers.

### Fixed

- A managed service's configured `audience` is now enforced against the caller's token.
- API startup no longer aborts when an external MCP server is enabled: reconciliation counts only the servers core spawns toward the running-process total, so an external (remote) server no longer registers as a missing required service.

## [0.16.0] - 2026-06-22

### Breaking

- Error enum tuple variants that wrapped a bare message string are now struct variants with a named `message` field; match arms and constructors change from `Error::Foo(msg)` to `Error::Foo { message: msg }`.
- The minimum supported Rust version is 1.88.

### Changed

- Context-webhook event loading and notification handling return typed errors; failure modes map to specific HTTP statuses (400/404) instead of a blanket 500.
- Over-long functions were split into focused helpers to satisfy the workspace's 75-line function ceiling. No behavioural or API change.

### Fixed

- Cloud-sync tar and gzip transfers run on blocking threads instead of stalling the async runtime.

## [0.14.0] - 2026-06-01

### Changed

- Gateway outbound dispatch resolves providers from the `systemprompt-models` provider registry and uses the relocated `wire::*` codecs. A Gemini outbound adapter is added, and the duplicated per-protocol request/response/streaming modules under the gateway are removed in favour of the shared codecs. The gateway threads the expanded canonical fields — grounding and citation evidence, code-execution output, cache and total token usage, image `detail`, and sampling penalties — through dispatch in both directions.

## [0.13.1] - 2026-06-01

### Changed

- The plugin manifest and plugin-file routes build from the shared `systemprompt-marketplace` bundle source, so served bytes and manifest hashes share one definition. Gateway dispatch resolves routes through `GatewayConfig::resolve_route`, forwarding a model unmatched by any explicit route to the configured `default_provider` instead of denying it.

### Removed

- The unused `openai_chat_completions::render` module.

## [0.13.0] - 2026-05-28

### Changed

- OAuth dynamic client registration defaults missing or empty `grant_types` to `["authorization_code"]` and `response_types` to `["code"]`. Storage and responses use the resolved values. Clients must request `refresh_token` explicitly.
- `routes::gateway::bridge_data::load_managed_mcp_servers` synthesises the public MCP URL from `api_external_url + /api/v1/mcp/<name>/mcp` whenever the deployment's `endpoint` is absent or relative. Absolute URLs are only honoured for `external` servers; absolute endpoints on `internal` servers are rejected at config-load time.
- `services::proxy::auth::OAuthChallengeBuilder` distinguishes the no-credentials case from the bad-credentials case on `/api/v1/mcp/*` 401 responses. When no `Authorization` header is present, the `WWW-Authenticate: Bearer` challenge omits `error=` per RFC 6750 §3 — the spec-compliant signal that clients should begin the OAuth flow rather than treat the response as a token rejection. When a malformed or invalid token is present, the previous `error="invalid_token"` form is retained.
- `OAuthChallengeBuilder` and protected-resource discovery use `RequestBaseUrl` to resolve the incoming host against configured and permitted loopback hosts. Unrecognized hosts fall back to `api_external_url`.
- Route-mount context middleware is now four typed sibling layers — `PublicContextMiddleware`, `UserOnlyContextMiddleware`, `A2AContextMiddleware`, `McpContextMiddleware` — each implementing the new sealed `ContextLayer` trait that `RouterExt::with_auth` accepts. Each flavour's contract (Anon admission, optional-header merge, body-rebuild, MCP session-context fallback) is expressed at the type level rather than via a runtime `ContextRequirement` enum branch.
- `extraction_error_to_api_error` is now a module-level free function in `services::middleware::context::middleware`. It does not depend on the middleware instance.
- `client_credentials` no longer intersects service-tier scopes (`hook:govern`, `hook:track`, `service`, `a2a`, `mcp`) with the OAuth client owner's roles. RFC 6749 §4.4 has no resource owner in the loop; service-tier scopes are statically granted to the client at registration and the `owner_user_id` is retained for audit attribution only. User-tier scopes (`admin`, `user`, `anonymous`) continue to require both the client grant and the owner's roles, matching the on-behalf-of delegation contract. `ClientCredentialsError::InvalidScope` now names the actual deficit — `requested scopes not in client grant: …` or `delegated scopes not held by owner: …` — instead of the generic `scopes not allowed for both client and owner`.

### Removed

- `ContextMiddleware`, its `public` / `user_only` / `full` / `mcp` constructors, and the `ContextRequirement` enum are deleted.
- `ContextExtractor::extract_user_only` is folded into `extract_from_headers`. The single implementor had identical bodies for both.

### Fixed

- Unauthenticated `/api/v1/mcp/*` requests reach the proxy’s HTTP 401 challenge with `WWW-Authenticate: Bearer resource_metadata="…"`, enabling RFC 9728 discovery.
- Unauthenticated or malformed-bearer requests to `/api/v1/mcp/<unknown>/…` now receive the RFC 9728 401 challenge instead of `404 Service not found`. `services::proxy::engine::proxy_request` intercepts `ServiceNotFound` on the MCP branch and promotes it to the existing `OAuthChallengeBuilder` challenge whenever the request was not properly authenticated; authenticated callers continue to receive 404 for a genuinely unknown service. Required so spec-compliant MCP clients can begin OAuth discovery against any `/api/v1/mcp/*` path.

## [0.12.1] - 2026-05-27

### Fixed

- `services::server::metrics::install_recorder` caches the `PrometheusHandle` in a process-wide `OnceLock`. Repeated calls in the same process (multiple `setup_api_server` calls in one test binary, or any future re-bootstrap path) return a clone of the existing handle instead of erroring with "attempted to set a recorder after the metrics system was already initialized".

## [0.12.0] - 2026-05-27

### Breaking

- Gateway authz path forwards `JwtUserContext.attributes` onto every `AuthzRequest` and mints `AuthzContext::gateway_invocation(&ModelId)` at the enforcement site. Routes consuming the old `AuthzRequest.department` field no longer compile.
- Gateway derives `ContextId` from `GatewayConversationId` via UUID v5; upstream `x-context-id` headers on gateway routes are ignored. MCP and A2A surfaces continue to honour `x-context-id`.

### Added

- Bootstrap composes `[RuleBasedHook, ...extensions]` automatically when a DB pool is available so the core RBAC resolver runs as a first-class hook; `mode: webhook` composes `[RuleBasedHook, WebhookHook]`. The implicit "resolver runs before the hook" flow is gone — every decision is a hook now.

## [0.11.0] - 2026-05-20

### Breaking
- Sync routes drop the `SYNC_TOKEN` middleware and gate on `with_auth(_, AuthzPolicy::restricted_to(&[Service]))`. Sync clients must mint a `client_credentials` Service-JWT.

### Added
- `RouterExt::with_auth(_, AuthzPolicy::*)` registration: every authenticated route declares its authz tier at compile time; routes that forget to install a guard fail to compile.
- `services/middleware/served_by.rs` middleware tagging each response with the serving replica identity (for load-balancer fairness measurement and Prometheus labelling).
- Prometheus metrics endpoint.

### Changed
- Every per-item `///` rustdoc in `entry/api` is removed in line with the standing rustdoc rule; file-level `//!` blocks describe purpose where the value is real.
- Gateway route extraction reflects the tenancy strip in `domain/ai` and `domain/oauth`: handlers no longer extract or thread a runtime `tenant_id`.

## [0.9.2] - 2026-05-14

### Changed
- Normalized changelog formatting for consistency with downstream crate conventions.

## [0.3.0] - 2026-04-22

### Changed
- Gateway quota update API now takes a `PostUpdateParams` struct.
- Gateway request finalization moves owned values into spawn tasks instead of cloning.
- `manifest_signing::signing_key` handles concurrent initialization without panicking.

## [0.2.2] - 2026-04-17

### Fixed
- Disk usage probe in the health endpoint builds on macOS where `statvfs` field widths differ from Linux.

## [0.2.0] - 2026-04-15

### Fixed
- Removed redundant borrow in the anonymous OAuth admin JWT issuer.
- Removed redundant borrow when recording OAuth client last-used timestamps.

## [0.1.21] - 2026-04-02

### Changed
- Sync, analytics, and admin routes now resolve their paths through `ApiPaths` constants instead of hard-coded strings.
- MCP registry endpoint URLs now resolve through `ApiPaths::mcp_server_endpoint()`.

## [0.1.17] - 2026-03-20

### Fixed
- Removed redundant `..Default::default()` spread in JWT config construction.

## [0.1.16] - 2026-03-05

### Changed
- Dropped `form_post` from the supported response modes advertised by OAuth discovery metadata.
- Simplified scope resolution in the OAuth authorize endpoint.
- Removed redundant resource-scope validation from the token endpoint.
- Removed unused `McpServerRegistry` and `McpRegistryProvider` imports from authorize validation.

## [0.1.15] - 2026-02-19

### Changed
- `site_auth_gate` now requires an exact permission match instead of hierarchy-based `implies()`.

## [0.1.14] - 2026-02-18

### Changed
- `site_auth_gate` is now expressed as an iterator chain.
- Token extraction and JWT validation failures in site auth now emit structured `tracing` events.

## [0.1.13] - 2026-02-11

### Changed
- OAuth authorize template now receives `register_class` derived from `Config.allow_registration`.

## [0.1.12] - 2026-02-11

### Added
- Security headers middleware (`inject_security_headers`) covering HSTS, X-Frame-Options, X-Content-Type-Options, Referrer-Policy, Permissions-Policy, and CSP.
- Health endpoint exposes database size, top tables, disk usage, and audit log metrics.
- Path-based `/.well-known/oauth-protected-resource/{*path}` endpoint for per-MCP-server resource metadata.
- `refresh_token` grant type in MCP authorization server metadata.
- ETag and `If-None-Match` support on static file responses, returning `304 Not Modified` on match.
- `Cache-Control: no-cache` on HTML responses and `Cache-Control: public, max-age=3600` on metadata files (sitemap, robots, feed).

### Changed
- MCP OAuth metadata is emitted using typed enums (`ResponseType`, `GrantType`, `PkceMethod`, `TokenAuthMethod`).
- `resource_documentation` in protected-resource responses now uses the base URL.
- Static file handlers now use `tokio::fs::read()` instead of blocking I/O.
- Renamed the static file module from `vite.rs` to `static_files.rs`.

### Fixed
- Restored the Claude Code OAuth flow by removing the `Accept` header check that blocked programmatic clients.

### Removed
- Dead `serve_html_with_analytics` helper (analytics are handled by middleware and client JS).

## [0.1.11] - 2026-02-08

### Added
- Content routing in analytics and engagement routes, resolving content IDs from URL slugs.
- `AnalyticsState` and `EngagementState` now carry content routing.

### Fixed
- `record_events_batch` now forwards content routing to `resolve_content_id`.

## [0.1.10] - 2026-02-06

### Added
- Site-wide authentication gate middleware (`site_auth_gate`).
- Extensions can declare site auth requirements via a new `site_auth()` trait method.
- Unauthenticated static content requests now redirect to the configured login path.
- Static assets and extension-declared public prefixes bypass the auth gate.

## [0.1.9] - 2026-02-05

### Added
- Content negotiation middleware with an `AcceptedFormat` extractor and `AcceptedMediaType` enum supporting JSON and Markdown.
- `.md` URL suffix is recognized as a Markdown format request.
- Content responses now include an HTTP `Link` header pointing to alternate formats.

### Changed
- Content handlers now receive `AppContext` instead of `DbPool`.
- Blog content endpoint returns Markdown when requested via `Accept: text/markdown` or a `.md` suffix.

## [0.1.4] - 2026-02-04

### Added
- RFC 8707 `resource` parameter support on the authorize and token endpoints, with HTTP(S) URI validation.
- `TokenGenerationParams.resource` field for resource-scoped tokens.

### Changed
- `AuthorizeQuery`, `AuthorizeRequest`, `TokenRequest`, and `WebAuthnCompleteQuery` now carry a `resource` field.
- WebAuthn form template context now includes `resource`.

## [0.1.3] - 2026-02-03

### Removed
- Webhook publisher configuration from `create_oauth_state()`; cloud activity API is used instead.

## [0.1.2] - 2026-02-03

### Changed
- Regenerated the SQLx offline query cache.

## [0.1.1] - 2026-02-03

### Fixed
- Session middleware now creates a fresh anonymous session when a JWT references a missing user instead of returning an error.

## [0.1.0] - 2026-02-02

### Changed
- First stable release; all workspace crates aligned at 0.1.0.

## [0.0.13] - 2026-01-27

### Changed
- Artifact response builder now uses `expect()` with a message instead of `unwrap()`.

## [0.0.11] - 2026-01-26

### Added
- Engagement metrics fan out from `PageExit` events in analytics routes.
- Batched analytics event processing with engagement fan-out.
- `JwtContextExtractor` validates and auto-creates sessions for OAuth tokens issued before the session persistence fix.

### Changed
- Renamed `AnalyticsState` fields to drop the redundant `_repo` postfix.
- Improved session middleware handling.

## [0.0.3] - 2026-01-22

### Added
- Migration system infrastructure.

### Fixed
- Schema validation now accepts view-based schemas.

## [0.0.2] - 2026-01-22

### Changed
- Each domain crate now owns its SQL schemas through the `Extension` trait; centralized loaders in `systemprompt-loader` are gone.

### Fixed
- `include_str!` paths now resolve inside the crate so it compiles standalone from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
