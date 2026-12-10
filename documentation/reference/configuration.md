# Profile Configuration Reference

Complete schema for the `profile.yaml` document that configures a systemprompt-core deployment. Every key, type, default, and constraint below is defined in `crates/shared/manifest/src/profile/*` and `crates/shared/manifest/src/services/system_admin.rs`.

A profile is the overlay `.systemprompt/profiles/<name>/profile.yaml` layered over the optional shared `.systemprompt/profiles/base.yaml` (`crates/shared/manifest/src/profile/layered.rs`). The base holds what every environment shares; the overlay holds only what differs (URLs, tenant, sources, log level, `allow_registration`). Maps merge key by key with the overlay winning; a sequence or scalar in the overlay replaces the base value whole, so lists are never concatenated. A missing base is fine; a missing overlay is an error. `admin config` setters and `cloud profile edit` write only the changed keys into the overlay, never the base. A pre-0.73 shape (a top-level `providers:`, `gateway:` or `evaluation:` key, or a `*.secrets.profile.yaml` file) is refused with a hint to run `systemprompt admin config migrate`. The profile is the single source of truth for configuration; there are no environment-variable fallbacks for profile keys (environment variables are used only for `${VAR}` interpolation and the secrets envelope, documented below).

## Strictness

The top-level `Profile` struct and every nested config struct in this document carry `#[serde(deny_unknown_fields)]` (`crates/shared/manifest/src/profile/mod.rs:109`). An unrecognized key anywhere in `profile.yaml` is a hard parse error. Do not add keys that are not listed here. The one exception that does **not** deny unknown fields is the secrets document (a JSON file, see [Secrets envelope](#secrets-envelope)).

## Top-level keys

`crates/shared/manifest/src/profile/mod.rs:108-149`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `name` | string | yes | — | Internal profile identifier. Also drives `profile_style()` (e.g. `local`/`dev`/`development` → development style; `prod`/`production` → production). |
| `display_name` | string | yes | — | Human-readable profile label. |
| `target` | enum `local` \| `cloud` | no | `local` | Deployment target. `cloud` switches path validation to expect `/app`-rooted paths. |
| `site` | object | yes | — | Site metadata. See [`site`](#site). |
| `database` | object | yes | — | Database selector. See [`database`](#database). |
| `server` | object | yes | — | HTTP server binding and headers. See [`server`](#server). |
| `paths` | object | yes | — | Filesystem layout. See [`paths`](#paths). |
| `security` | object | yes | — | JWT/auth settings. See [`security`](#security). |
| `rate_limits` | object | yes | — | Per-route rate limits. See [`rate_limits`](#rate_limits). |
| `system_admin` | object | yes | — | Platform owner identity. See [`system_admin`](#system_admin). |
| `runtime` | object | no | all-defaults | Environment, log level, output. See [`runtime`](#runtime). |
| `cloud` | object | no | absent | Cloud tenant binding. See [`cloud`](#cloud). |
| `secrets` | object | no | absent | Where secrets come from: a file, the environment, or Vault. See [`secrets`](#secrets). |
| `services` | object | no | all-defaults | Where the services tree comes from. See [`services`](#services). |
| `extensions` | object | no | `{ disabled: [], secrets: {} }` | Extension enable/disable and per-member secret grants. See [`extensions`](#extensions). |
| `governance` | object | no | absent | Authorization hook. See [`governance`](#governance). |
| `observability` | object | no | `{ otlp: null }` | Where this instance exports its own telemetry. See [`observability`](#observability). |
| `retention` | object | no | all-defaults | Retention windows the `database_cleanup` job enforces. See [`retention`](#retention). |
| `remote` | object | no | `{ enabled: false }` | The operator switch for the `Remote` execution mode. See [`remote`](#remote). |

`target` accepts the lowercase values `local` and `cloud` (`profile/mod.rs:91`).

Two keys belong to the services tree and are rejected in a profile with a message naming
their home: `providers` and `gateway`. See [Provider catalog and gateway — moved to the services
tree](#provider-catalog-and-gateway--moved-to-the-services-tree).

## `site`

`crates/shared/manifest/src/profile/site.rs`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `name` | string | yes | — | Site name. |
| `github_link` | string | no | absent | Optional GitHub repository URL. |

## `database`

`crates/shared/manifest/src/profile/database.rs`

| Key | YAML key | Type | Required | Default | Meaning |
|-----|----------|------|----------|---------|---------|
| `db_type` | `type` | string | yes | — | Database backend selector. PostgreSQL is the supported backend. |
| `external_db_access` | `external_db_access` | bool | no | `false` | When `true`, the platform uses `external_database_url` from the secrets document if present (`secrets.rs:85`). |
| `migrate_on_boot` | `migrate_on_boot` | bool | no | `true` | Install the schema when the node boots. A node that does not install verifies the schema instead. |
| `schema_install_roles` | `schema_install_roles` | list of `server.role` | no | every role | The roles that install at boot when `migrate_on_boot` is true; a node whose role is not listed verifies the schema and does not migrate. Omitted, every role installs, so a single-node deployment keeps migrating on boot. |
| `connection_budget` | `connection_budget` | u32 | no | unset | The most Postgres connections one node may hold, its hosted MCP and agent children included (1–10000). The runtime divides it between the main, write and session pools and the children's share, and refuses to boot when the pinned pool sizes exceed it. Unset, every pool keeps its own ceiling. |
| `pool` | `pool` | object | no | engine defaults | Connection-pool sizing: `max_connections` (1–500, default 50), `max_connections_by_role` (`all`, `gateway`, `api`, `worker`, `runner`; each 1–500, overrides `max_connections` for that `server.role`), `session_max_connections` (1–500, default 10; sizes the pool `database_session_url` opens), `acquire_timeout_secs`, `idle_timeout_secs`, `max_lifetime_secs`, `statement_cache_capacity`. See [guides/database-connections.md](../guides/database-connections.md). |

The connection string itself is never in `profile.yaml`; it lives in the secrets document as `database_url` (see [Secrets envelope](#secrets-envelope)).

## `server`

`crates/shared/manifest/src/profile/server.rs`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `host` | string | yes | — | Bind address (e.g. `127.0.0.1`, `0.0.0.0`). |
| `port` | u16 | yes | — | Bind port. |
| `external_url` | string | yes | — | The one public URL (`http://` or `https://`). The API server/external URLs, `use_https`, the JWT issuer and the first CORS origin are derived from it at load. |
| `extra_cors_origins` | list of string | no | `[]` | CORS origins allowed in addition to the origin of `external_url`. |

Derived, never stated (`crates/shared/manifest/src/profile/derived.rs`): `api_server_url`, `api_external_url`, `use_https`, `cors_allowed_origins` and `security.jwt_issuer` come from `external_url`; `api_internal_url` (`http://<host>:<port>`, with `0.0.0.0`/`::` read as `localhost`) and `governance.authz.hook.url` (`<api_internal_url>/api/public/govern/authz` in `webhook` mode) come from `host` and `port`. A profile that states any of them is refused at load with an error naming the field and its source.
| `content_negotiation` | object | no | see below | Markdown content negotiation. |
| `security_headers` | object | no | see below | HTTP security response headers. |
| `instance_id` | string | no (required on `cloud` unless `HOSTNAME` is set) | `HOSTNAME`, else `local-<profile name>` on local targets | Stable replica identifier. Every process booted from one local profile (the server, the services it spawns and a CLI run) resolves the same id, so the CLI sees the services the running server started. Keys the service registry, event outbox origin and node-scoped scheduler runs; stamped on logs, `ai_requests`, metrics and `x-served-by`. A cloud profile that resolves to neither refuses to boot. |
| `metrics_port` | u16 | no | unset | Serve `GET /metrics` on a second listener bound to `host:metrics_port`. Unset means no metrics endpoint. Must differ from `port`. |
| `max_in_flight` | u32 or `null` | no | `4096` | The API's admission ceiling: concurrent requests per replica. A request holds its permit from admission until its response body has been read to the end or dropped, so an open SSE, A2A or gateway stream, or a slow download, counts until it closes. A request that finds no free permit is refused at once with `503`, `Retry-After: 1` and `error_key: "overloaded"`; health, readiness and metrics routes are exempt. An explicit `null` is no ceiling; `0` is refused. |
| `max_probe_in_flight` | u32 | no | `64` | The separate admission ceiling shared by the health, readiness and metrics routes (`/livez`, `/readyz`, `/health`, `/api/v1/health`, `/metrics`). They never take a `max_in_flight` permit, so a saturated replica still answers its orchestrator; when every probe permit is taken a probe is refused with the same `503`, `Retry-After: 1` and `error_key: "overloaded"`, counted in `http_probe_shed_total`. `0` is refused. |
| `max_route_body_bytes` | usize | no | `16777216` (16 MiB) | The ceiling a route's own request-body limit (`BodyLimit::Bytes`) may declare. A route declaring a limit of `0` or above it refuses the boot with an error naming the route. A route that declares no limit keeps the 2 MiB default. `0` and values above 1 GiB are refused. |
| `max_concurrent_streams` | usize | no | `256` | Global cap on concurrent A2A SSE streams for this replica (`config/mod.rs:34`). |
| `role` | `all` \| `gateway` \| `api` \| `worker` \| `runner` | no | `all` | Which surfaces and background work the node runs; see [deploy-production.md §3.1](../guides/deploy-production.md). `admin` is not a role: a profile that names it is refused with an error naming `api` and `worker`. `api` and `worker` with `storage.backend: local` require `storage.shared: true`. |
| `advertise_url` | string | required on `worker` | unset | Absolute `http(s)` URL peers use to reach this node (e.g. `http://${POD_IP}:8080`). A worker records it with every registry heartbeat; `api` replicas forward MCP and agent traffic to the worker that owns the process through it. |
| `gateway_url` | string | no | unset | Absolute `http(s)` base URL this node reaches the API at when that is not its own listener. A `runner` container serves only probes, so set it there to the node that serves the gateway, the hook routes and MCP (e.g. `http://app:8080`). Stated, it replaces the internal URL derived from `host` and `port`. |
| `claim_agent_runs` | bool | no | `true` | Whether a node that starts runner services (`all`, `runner`) claims queued agent runs. `false` on an `all` node leaves every run to a separate runner, for an image that carries no agent CLI. |
| `trusted_proxies` | list of CIDR string | required on `cloud` | `[]` | Peer CIDRs allowed to set `X-Forwarded-For`, `X-Real-IP`, `CF-Connecting-IP`. Empty means every connection is treated as direct and those headers are ignored. A bare address without `/` is read as `/32` (IPv4) or `/128` (IPv6). |
| `shutdown` | object | no | see below | Shutdown deadlines. |

### Migrations from a newer release

`infra db migrate` succeeds with a warning against a database a newer release migrated, unless a member is held back or the newer release marked one of its migrations `@compat: breaking`. A release must therefore mark every migration that is not additive (a drop, rename, type change, or a constraint an older release would violate) `@compat: breaking`; an unmarked contract migration lets an older binary report success against a schema it cannot serve.

### Sizing `server.max_in_flight`

`max_in_flight` is a per-replica count of open requests, not a rate. A request holds its permit until its response body has been read to the end or dropped, so every open stream (an SSE subscription, an A2A task stream, a gateway completion stream, a long download) occupies one permit for as long as it stays open. Size it from the streams a replica must hold at once plus the short requests in flight beside them: the concurrent streams you expect per replica (bounded for A2A SSE by `max_concurrent_streams`), plus the short-request concurrency (request rate × mean latency), plus headroom. A request that needs the database also needs a pool connection while it queries, so a ceiling far above the replica's connection budget (`database.connection_budget`, or the pool's `max_connections`) admits requests that then wait on the pool instead of being refused at the edge; streams that hold no connection while open are the reason the ceiling may exceed the pool size. The probe routes are outside this count and draw on `max_probe_in_flight`; keep that small (the default 64 covers an orchestrator and a scraper) so a probe flood cannot consume the replica. Watch `http_in_flight_saturation`, `http_load_shed_total` and `http_probe_shed_total` and raise the ceiling only when the replica's CPU and pool have room.

### `server.shutdown`

`crates/shared/manifest/src/profile/shutdown.rs`. Unknown keys are refused. The server logs its total shutdown budget at boot: `pre_stop_delay_secs + min(max(drain_grace_secs, longest_stream_secs), 86400) + 2 + forced_exit_grace_secs` (the 2 s is the fixed flush window for streams ended by the drain). With the defaults that is 0 + 600 + 2 + 10 = 612 s. An orchestrator's termination grace must exceed it: on Kubernetes set `terminationGracePeriodSeconds` above the logged total (at least 613 with the defaults; the Kubernetes default of 30 s is too short for a node that serves streams), or lower `longest_stream_secs`. A process killed before the budget ends skips child termination, the background-work drain and the final gateway journal settlement.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `pre_stop_delay_secs` | u64 | no | `0` | After the termination signal `/readyz` answers `503 draining` while the listener keeps accepting for this long, so endpoints can update before connections are refused. At most `600`. |
| `drain_grace_secs` | u64 | no | `10` | How long in-flight requests that are not response streams may run once the listener stops accepting. `1`–`86400`. While a response stream is open the drain lasts `max(drain_grace_secs, longest_stream_secs)` instead. A gateway stream still open when the drain expires ends itself with a terminal error frame in its wire format ("server is shutting down; retry the request"), counted in `gateway_streams_aborted_on_shutdown_total`, and gets 2 s to flush. |
| `longest_stream_secs` | u64 | no | `600` | The longest response stream the node permits (an LLM stream). While a stream is open the drain lasts the larger of `drain_grace_secs` and this, capped at `86400`; it ends as soon as the last request does. |
| `child_grace_secs` | u64 | no | `5` | How long MCP and agent children get to exit after their signal. Greater than `0`. |
| `background_grace_secs` | u64 | no | `5` | How long owned background work, including the final gateway journal settlement, gets to finish. Greater than `0`. |
| `forced_exit_grace_secs` | u64 | no | `10` | Backstop armed after the drain; the process exits non-zero when it fires. Must exceed `child_grace_secs` and `background_grace_secs`. |

### `server.content_negotiation`

`crates/shared/manifest/src/profile/server.rs:54`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `enabled` | bool | no | `false` | Enable Markdown content negotiation. |
| `markdown_suffix` | string | no | `.md` | Suffix that selects the Markdown variant. |

### `server.security_headers`

`crates/shared/manifest/src/profile/server.rs:77`. Defaults apply when the `security_headers` block is omitted (the struct `Default` sets `enabled: true`).

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `enabled` | bool | no | `true` | Emit security headers. |
| `hsts` | string | no | `max-age=63072000; includeSubDomains; preload` | `Strict-Transport-Security` value. |
| `frame_options` | string | no | `DENY` | `X-Frame-Options` value. |
| `content_type_options` | string | no | `nosniff` | `X-Content-Type-Options` value. |
| `referrer_policy` | string | no | `strict-origin-when-cross-origin` | `Referrer-Policy` value. |
| `permissions_policy` | string | no | `camera=(), microphone=(), geolocation=()` | `Permissions-Policy` value. |
| `content_security_policy` | string | no | absent | `Content-Security-Policy` value; unset means no CSP header. |

## `paths`

`crates/shared/manifest/src/profile/paths.rs`. Relative paths are resolved against `root` at load time; `root` itself is relative to the overlay's directory and defaults to it. `admin config validate --profile` refuses a committed profile layer that names an absolute temp path (`/tmp/…`, `/var/tmp/…`). Required-vs-optional and `/app`-rooting rules differ by `target` (`profile/validation.rs:31-89`).

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `root` | string | no | the overlay's directory | The one root every other relative path resolves against. |
| `system` | string | yes | — | System root directory. Logs derive as `<system>/logs`. For `target: cloud`, must start with `/app`. |
| `services` | string | yes | — | Services root. Subpaths derive from it: `skills`, `plugins`, `marketplaces`, `hooks`, `agents`, and config files under `config/`, `ai/`, `content/`, `web/`. For `target: cloud`, must start with `/app`. |
| `bin` | string | yes | — | Binary directory. For `target: cloud`, must start with `/app`. |
| `web_path` | string | no | `<system>/web` | Web asset root (parent of `dist/`). For `target: cloud`, must start with `/app/web` and must not contain `/services/web`. |
| `storage` | string | no | absent | File storage root. |
| `geoip_database` | string | no | absent | Path to a MaxMind GeoIP database file. |
| `shipped_files` | string | no | absent | Read-only directory consulted for `/files/*` after `<storage>/files` and before the storage backend. |
| `data` | string | no | `<storage>/data` | Node-local root for state the server writes for itself: the gateway accounting journal and `scratch/` working trees. Required when `storage.shared: true`, so each replica keeps its own journal off the shared mount. Must not be empty. |

## `storage`

`crates/shared/manifest/src/profile/storage.rs`. Optional; the section may be omitted. Unknown keys and unknown backends are rejected.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `backend` | `local` \| `gcs` \| `s3` | no | `local` | Storage backend for uploads and generated images. `local` writes under `paths.storage`, which must then be set; `gcs` writes to a Cloud Storage bucket; `s3` writes to an S3-compatible bucket. Files in a bucket are served at their `/files/...` URL by every replica. |
| `shared` | bool | no | `false` | Declare that `paths.storage` is one mount every replica sees. Boot probes the root by writing a per-instance marker and reading it back (failure refuses to boot), and warns when `shared` disagrees with the markers other replicas left. With `false` those files are node-local, which only a single replica can serve. |
| `bucket` | string | `gcs`, `s3` | — | Bucket name. |
| `prefix` | string | no | absent | Object-name prefix inside the bucket. |
| `public_read` | bool | no | `false` | Return the bucket URL as the stored file's public URL. |
| `credentials` | `workload_identity` \| `{ secret: NAME }` | `s3` | `workload_identity` (`gcs`) | `gcs`: metadata-server identity or a service-account key secret. `s3`: a secret holding `access_key_id`, `secret_access_key` and optional `session_token`. |
| `endpoint` | URL | no | `https://s3.<region>.amazonaws.com` | `s3` only. |
| `region` | string | no | `us-east-1` | `s3` only; the SigV4 signing region. |
| `path_style` | bool | no | `false` | `s3` only; address the bucket as `<endpoint>/<bucket>/<key>`. Required when `bucket` contains `_` or `.`. |

The S3 credentials need `s3:GetObject`, `s3:PutObject` and `s3:DeleteObject` on the prefix, and `s3:ListBucket` on the bucket. Without `s3:ListBucket`, S3 answers a missing key with `403` instead of `404`, so a request for a missing `/files/...` URL returns `500` instead of `404`.

File records hold the path relative to `paths.storage` (for example `files/uploads/contexts/<ctx>/images/<id>.png`); public URLs and the on-disk layout are unchanged.

## `security`

`crates/shared/manifest/src/profile/security/mod.rs`. These keys do not select an algorithm: a first-party token's algorithm is fixed by the type of the key that signs it (EdDSA for an Ed25519 key, RS256 for an RSA key).

| Key | YAML key | Type | Required | Default | Meaning |
|-----|----------|------|----------|---------|---------|
| `issuer` | — | string | derived | — | JWT `iss` claim issued and expected by this deployment. Derived from `server.external_url`; stating `jwt_issuer` is a load error. |
| `access_token_expiration` | `jwt_access_token_expiration` | i64 (seconds) | yes | — | Access token lifetime. |
| `refresh_token_expiration` | `jwt_refresh_token_expiration` | i64 (seconds) | yes | — | Refresh token lifetime. |
| `audiences` | `jwt_audiences` | list of audience | yes | — | Accepted JWT audiences. Each entry is one of `web`, `api`, `a2a`, `mcp`, `internal`, `bridge`, `hook`, or an arbitrary resource string (`auth/enums.rs:10`). |
| `allowed_resource_audiences` | `allowed_resource_audiences` | list of string | no | `[]` | Additional resource audience identifiers permitted. |
| `allow_registration` | `allow_registration` | bool | no | `false` | Whether self-service passkey (user) registration is open. |
| `allow_dynamic_client_registration` | `allow_dynamic_client_registration` | bool | no | `false` | Whether RFC 7591 dynamic client registration is open. Remote MCP clients that register themselves depend on it; set `true` explicitly when they connect, leave it `false` when clients are pre-provisioned. |
| `api_keys.max_lifetime_days` | `api_keys.max_lifetime_days` | integer | no | unset | Maximum lifetime of a personal access token, in days (must be greater than 0). Applies to every issuance path (admin API, CLI, bridge sign-in, agent runs): a key issued without an expiry gets the maximum, and a longer expiry is rejected. Unset means no ceiling, except for a device-link key (`POST /v1/auth/bridge/session-pat`), which always expires: after this maximum when set, otherwise after 90 days. No key is issued to an account holding the `anonymous` role (`403`). |
| `api_keys.issuable_purposes` | `api_keys.issuable_purposes` | string[] | no | `[]` | The caller purposes an administrator may bind to a service account's API key, as patterns of `:`-separated segments in which `*` stands for one non-empty segment (`farm:*`, `workflow:*:write`). The first segment is a literal. Empty admits none. A purpose family the platform issues itself (`document_upload`, `document_upload_download`, `document_download`) cannot be listed. The purpose reaches the credential broker of an external MCP server, which decides what it admits; a key bound to `farm:<id>` is attributed in documents as an agent of that name, as an agent run is. |
| `login_page_url` | `login_page_url` | absolute `http(s)` URL | no | unset | The deployment's sign-in page. When set, `/authorize` sends a person who must sign in there instead of rendering the built-in passkey page. See [`security.login_page_url`](#securitylogin_page_url). |
| `ui_session` | `ui_session` | object | no | see below | Lifetimes of a person's UI session. See [`security.ui_session`](#securityui_session). |
| `authorize` | `authorize` | object | no | see below | Policy of the authorization endpoint for a signed-in person. See [`security.authorize`](#securityauthorize). |
| `signing_key_path` | `signing_key_path` | path | no | `signing_key.pem` | Path to the token signing key (PKCS#8 PEM, Ed25519 or RSA). |
| `trusted_issuers` | `trusted_issuers` | list of object | no | `[]` | Federated issuers accepted in addition to `jwt_issuer`. |

Audience validation requires a nonempty policy. The first-party session policy accepts the standard first-party audience set; use resource-specific policies where narrower audience isolation is required.

### `security.ui_session`

Lifetimes, in seconds, of the UI session a `person_ui` client holds for the person who signed in through it (see [documents.md § First-party desktop UI](../documents.md#first-party-desktop-ui)). The block and each key are optional; an unknown key is a load error. The session's end is counted from the sign-in and does not move on refresh.

| Key | Type | Default | Bounds | Meaning |
|-----|------|---------|--------|---------|
| `access_ttl_secs` | i64 (seconds) | `300` | `60`–`3600`, and no greater than `absolute_secs` | Lifetime of the UI session's access token. A token minted near the session's end lives only until that end. |
| `absolute_secs` | i64 (seconds) | `43200` (12 hours) | `300`–`2592000` (30 days) | Lifetime of the session, counted from the sign-in. A refresh token never outlives it, and after it the person signs in again. |
| `step_up_max_age_secs` | i64 (seconds) | `600` | `60`–`absolute_secs` | Greatest age of the sign-in at which sharing, transfer, delete and agent-cap writes are accepted. Past it those routes answer `401` `insufficient_user_authentication` with this value as `max_age` (RFC 9470). |

A value outside its bounds fails profile validation. The values in force are advertised as `ui_session` (`access_token_lifetime`, `session_lifetime`, `step_up_max_age`) in the OAuth discovery documents and in `endpoints.oauth` of `GET /api/v1`.

```yaml
security:
  ui_session:
    access_ttl_secs: 300
    absolute_secs: 86400
    step_up_max_age_secs: 900
```

### `security.login_page_url`

When `GET /api/v1/core/oauth/authorize` needs the person to sign in (no browser session, `prompt` containing `login` or `select_account`, or a sign-in older than `max_age`), it answers `303` to this URL. A value that is not an absolute `http` or `https` URL is ignored and logged, and the built-in passkey page is rendered; `prompt=passkey` always selects the passkey page.

The page receives these query parameters:

| Parameter | Present | Meaning |
|-----------|---------|---------|
| `response_type`, `client_id` | always | The authorization request. |
| `redirect_uri`, `scope`, `state`, `code_challenge`, `code_challenge_method`, `resource` | when the client sent them | The authorization request. |
| `prompt`, `max_age`, `login_hint` | when the client sent them | What the client asked of the sign-in. |
| `redirect` | always | Where to send the browser once the person is signed in: the path and query of the authorization request on this server, with `reauth_since=<unix seconds>` appended. It always begins with a single `/`. |

The page's contract:

1. Sign the person in and set the browser-session cookie (`access_token`, as the SSO callback `/api/v1/core/sso/{id}/callback` sets it). Starting the sign-in at `/api/v1/core/sso/{id}/start?redirect=<redirect>` does both and returns the browser to `redirect`.
2. Answer `302`/`303` to `redirect`, unchanged. `/authorize` then decides the request again against the new session.
3. When `prompt` contains `login` or `select_account`, or `max_age` is present, do not short-circuit on an existing session: make the identity provider authenticate the person again. `/api/v1/core/sso/{id}/start` accepts `prompt` and `max_age` and forwards them; the built-in OIDC provider sends `prompt=login` and `max_age` to the identity provider.

`/authorize` never sends the same request to the page twice. A request that returns with `reauth_since` is issued a code only for a browser session whose sign-in time is at or after that marker and no more than 600 seconds after it; any other outcome answers `login_required` on the client's `redirect_uri`. The sign-in time is the one the identity provider asserts (OIDC `auth_time`, SAML `AuthnInstant`); a provider that asserts none dates the sign-in at its return, so re-authentication is then only as strong as the page's own behaviour in step 3. `reauth_since` is unsigned: a caller who supplies or alters it can only cause `login_required`.

### `security.authorize`

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `silent_native_clients` | bool | `false` | Whether remembered consent lets `/authorize` issue a code with no page to a client whose `redirect_uri` is a loopback address or a private-use scheme. |

`/authorize` issues a code without rendering any page when the person holds a browser session, the client is operator-declared (`services/identity/*.yaml`), and the person has already allowed that client the requested scopes. A dynamically registered client is always shown the consent page and no consent is stored for it.

A `redirect_uri` that is not `https` to a non-loopback host (`http://127.0.0.1:<port>/…`, `http://localhost/…`, `myapp://…`) cannot prove which program receives the code: any process running as the person can open the same authorization URL and listen on the same address or scheme (RFC 8252 §8.6). With the default `false`, such a client always gets the one-click consent page (no email, no passkey) while a browser session exists, so the person sees each request for a code. With `true`, a native client that has remembered consent receives codes with no visible step; a local process impersonating it then obtains a code the person never saw, and PKCE and the token endpoint's client authentication are the only remaining controls. Set it only where every machine that can reach the authorization endpoint is trusted to that degree.

```yaml
security:
  login_page_url: https://app.example.com/admin/login
  authorize:
    silent_native_clients: false
```

### `security.restricted_roles[]`

Confines every account holding one of these roles to the routes listed for it. Empty, the default, confines no one.

| Key | Type | Required | Meaning |
|-----|------|----------|---------|
| `role` | string | yes | The role, as stored on the account. `admin` cannot be restricted. |
| `routes[].methods` | list of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS` | yes | Methods admitted on the path. `GET` does not imply `HEAD`. |
| `routes[].path` | string | yes | A path template from the server root: literal segments, `{name}` for one segment, and `{*name}` as the last segment for one or more. |

An account with a restricted role and without `admin` gets `403` (`error_key: restricted_role`) on every other route of the server, including routes an extension adds later, the gateway (`/v1`), MCP, A2A and WebSocket upgrades. A listed `GET` covers a WebSocket upgrade on that path. An account holding several restricted roles reaches the routes of all of them. `{name}` matches a segment only where the server's own route takes a parameter there: listing `/things/{id}` does not admit a separate `/things/export`. An extension that mounts a whole service under a prefix declares no templates to the server, so list literal paths there. A path with a dot segment, an empty segment, an encoded slash or a malformed escape is refused.

The account is read from every credential on the request (`Authorization`, `x-systemprompt-authorization`, `x-api-key`, device, relay, MCP hop and upload-token headers, cookies, and signed tokens in the query string), and one confined account confines the request. Its roles are the ones in the database now, cached for up to 30 seconds per node, not the ones in the token. If they cannot be read the request answers `503`. A stream or socket already open when the role is added stays open until it ends.

Pages and files of the public website still open, unless site auth asks for a session there. Pages served by an extension's own service do not.

List the routes sign-in needs as well: once the browser holds the account's session cookie, the authorization pages are confined too. When agents run on the server as the account and call the gateway or MCP over HTTP with its credential, those routes must be listed for the runs to work, and are then open to the account itself.

```yaml
security:
  restricted_roles:
    - role: demo
      routes:
        - { methods: [GET], path: /api/v1/sessions }
        - { methods: [GET], path: "/api/v1/sessions/{context_id}" }
        - { methods: [GET], path: "/api/v1/sessions/{context_id}/stream" }
```

A malformed template, an empty, duplicate or `admin` role, an unknown method or an unknown key refuses boot.

### `security.anonymous_access`

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `gateway` | bool | `false` | Whether the gateway accepts the token of an anonymous web session, the one every visitor of the site is given. With `false` it answers `401` on inference, token counting, telemetry ingest and every bridge route that takes a credential. |
| `model_catalog` | bool | `true` | Whether `GET /v1/models` and `GET /v1/` answer a caller with no credential. With `false` they want the credential `/v1/messages` wants. |

```yaml
security:
  anonymous_access:
    gateway: false
    model_catalog: false
```

### `security.trusted_issuers[]`

`crates/shared/manifest/src/profile/security/mod.rs`

| Key | Type | Required | Meaning |
|-----|------|----------|---------|
| `issuer` | string | yes | Trusted issuer `iss` value. |
| `jwks_uri` | string | yes | JWKS endpoint for that issuer. |
| `audience` | string | yes | Audience expected from that issuer. |
| `link.link_by_email` | bool | no | Default `false`. Lets an identity this issuer asserts with a verified email claim the ordinary account that already owns that email. With it off, such a clash refuses the exchange. Only an active account with a verified email that is not a service account or bot and holds no role other than `user` is linked; an admin or other privileged account is never linked. A linked account keeps its own roles. |
| `link.auto_provision` | bool | no | Default `true`. Provisions a fresh account for an identity that matches no link and no email; with it off such an identity is refused. |

## `rate_limits`

`crates/shared/manifest/src/profile/rate_limits.rs`. Values are requests per second per route group; `burst_multiplier` scales the burst allowance. All keys default, so the block may be `{}`.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `disabled` | bool | no | `false` | Disable all rate limiting. |
| `oauth_public_per_second` | u64 | no | `10` | Public OAuth endpoints. |
| `oauth_auth_per_second` | u64 | no | `10` | Authenticated OAuth endpoints. |
| `contexts_per_second` | u64 | no | `100` | `/api/v1/core/contexts`. |
| `tasks_per_second` | u64 | no | `50` | `/api/v1/core/tasks`. |
| `artifacts_per_second` | u64 | no | `50` | `/api/v1/core/artifacts`. |
| `agent_registry_per_second` | u64 | no | `50` | Agent registry. |
| `agents_per_second` | u64 | no | `20` | Per-agent routes. |
| `mcp_registry_per_second` | u64 | no | `50` | MCP registry. |
| `mcp_per_second` | u64 | no | `200` | MCP server routes. |
| `stream_per_second` | u64 | no | `100` | SSE stream routes. |
| `content_per_second` | u64 | no | `50` | Content routes. |
| `gateway_per_second` | u64 | no | `100` | Inference gateway routes (`/api/v1/gateway/*`, including OTLP ingest and bridge credential exchange). |
| `bridge_auth_per_second` | u64 | no | `20` | Bridge sign-in (`/v1/auth/bridge/*`), kept separate from `gateway_per_second` so a saturated gateway cannot lock users out of authenticating. |
| `pre_auth_ip_per_second` | u64 | no | `500` | Every request, keyed by client address only and charged before any authentication runs, so forged or expired credentials are throttled before a token decode. Sized for a whole network behind one address. |
| `burst_multiplier` | u64 | no | `3` | Burst allowance multiplier. |

The phone sign-in routes of the relay (`/api/v1/relay/mobile/discovery`, `/mobile/authorize`, `/mobile/authorize/decision` and `/mobile/token`) are public and carry their own fixed budget, `relay_sign_in`: 2 requests per second per client address, times `burst_multiplier`. It is not set in the profile. The credentialed relay routes keep their 50 per second budget.
| `memory_capacity` | u64 | no | `262144` | The callers (`(user, scope)` counters) one node tracks in its per-replica windows, divided evenly over the limiter's 64 shards. `1`–`16777216`. A per-node bound, not a budget. |

Limits are enforced per caller: a request carrying a signature-verified identity is bucketed by
that identity, and an unauthenticated request by the client address resolved through
`trusted_proxies`. Hop headers from an untrusted peer are ignored, so a caller cannot select its
own bucket. Identity-keyed budgets are counted in the database when the users member provides its
replica-shared windows (the reference composition does) and therefore hold across every
replica. Address-keyed throttles, and every window of a composition without those shared
windows, are per replica: each replica counts its own callers, so the effective limit across N
replicas is N times the published rate. The identity-keyed window fails closed: if the database counter cannot be
updated, an authenticated request answers `503` with `Retry-After` instead of running unmetered.
There is no fail-open option; `disabled: true` is the only way to run without the window.

## `retention`

`crates/shared/manifest/src/profile/retention.rs`. Retention windows in days, enforced by the scheduler's `database_cleanup` job. Every key defaults, so the block may be omitted.

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `logs_days` | u32 | `30` | `logs` rows. |
| `analytics_events_days` | u32 | `90` | `analytics_events` rows. |
| `engagement_events_days` | u32 | `90` | Engagement events (personal data). |
| `fingerprint_reputation_days` | u32 | `90` | A fingerprint not seen for the window: an unflagged one is deleted with its last IP address and user agent; a flagged one is kept with its IP address and user agent cleared. |
| `ai_request_messages_days` | u32 | follows `ai.history.retention_days` | Drops stored request messages; the request row stays. |
| `ai_request_payload_raw_days` | u32 | `7` | Clears raw request and response bodies on `ai_request_payloads`; excerpts, hashes and sizes stay. |
| `mcp_tool_executions_days` | u32 | `365` | MCP tool execution records. |
| `outbox_processed_days` | u32 | `7` | Processed outbox rows. |
| `governance_decisions_days` | u32 | `180` | Governance decision records. |
| `archived_users_days` | u32 | `90` | How long an archived user stays restorable before it is purged; an account under legal hold is never purged. |
| `agent_run_dirs_days` | u32 | `7` | A finished agent run's directory on disk; the row stays. |
| `user_sessions_days` | u32 | `90` | A `user_sessions` row whose last activity and expiry are both older than the window. |
| `secret_audit_log_days` | u32 | `365` | `secret_audit_log` rows; core ships no such table, so the window applies only when the member owning it contributes the purge. |

### Retention holds

An extension that copies these rows elsewhere (a warehouse sync, an audit export) contributes a retention hold so rows it has not copied yet are not deleted. A hold implements `RetentionHold` (`crates/shared/extension/src/retention.rs`) and is contributed from `Extension::contribute` with `c.retention(RetentionDecl::Hold(Arc::new(MyHold)))`; only the holds of admitted members are consulted. For each `RetentionTarget` (`logs`, `analytics_events`, `ai_request_messages`, `mcp_tool_executions`, `event_outbox`, `ai_request_payloads`, `governance_decisions`, `ai_quota_buckets`, `engagement_events`, `fingerprint_reputation`, `user_sessions`, `secret_audit_log`) the hold returns a watermark: every row before it is released, rows at or after it are not. `None` means no hold on that target.

Each target is pruned by one timestamp column compared against the cutoff (`created_at`; `timestamp` for `logs` and `analytics_events`; `window_start` for `ai_quota_buckets`; `last_seen_at` for `fingerprint_reputation`), and no target deletes child rows by a parent's age, so the hold is exact. The `database_cleanup` job clamps each target's cutoff to the earliest watermark any hold reports, and a hold that cannot answer skips the target for that run; a watermark later than the age cutoff changes nothing. For `ai_request_payloads` the hold keeps the raw bodies, and for `fingerprint_reputation` it also keeps a flagged fingerprint's IP address and user agent.

What operators see:

- A clamped target logs `Retention hold clamped the cutoff` with the age cutoff, the effective cutoff and the hold's name, and the job message shows `<table>=<deleted>@held:<hold>`.
- A watermark that trails the age cutoff by more than the target's window again (at least one day) logs a warning that the holder may be stalled. Rows keep accumulating until it advances.
- A hold that returns an error withholds its target for the run: nothing in that table is pruned, a warning names the hold and the error, the job message shows `<table>=withheld:<hold>`, and the run's failed count includes the target. Other targets are pruned as usual.

## `system_admin`

`crates/shared/manifest/src/services/system_admin.rs:19`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `username` | string | yes | — | Username of the platform owner. Resolved at bootstrap against the `users` table; the row must exist, be active, and hold the `admin` role, or the platform refuses to boot. |

## `runtime`

`crates/shared/manifest/src/profile/runtime.rs`. Whole block defaults; may be omitted.

| Key | Type | Required | Default | Allowed values | Meaning |
|-----|------|----------|---------|----------------|---------|
| `environment` | enum | no | `development` | `development`, `test`, `staging`, `production` | Deployment environment. |
| `log_level` | enum | no | `normal` | `quiet`, `normal`, `verbose`, `debug` | Maps to tracing filter `error`/`info`/`debug`/`trace` (`runtime.rs:104`). |
| `output_format` | enum | no | `text` | `text`, `json`, `yaml` | CLI output format. |
| `no_color` | bool | no | `false` | Disable ANSI color. |
| `non_interactive` | bool | no | `false` | Disable interactive prompts. |

## `cloud`

`crates/shared/manifest/src/profile/cloud.rs`. Optional; absent means a local (non-cloud) deployment.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `tenant_id` | TenantId (string) | no | absent | Cloud tenant identifier. A value prefixed `local_` marks a local trial. |
| `validation` | enum `strict` \| `warn` \| `skip` | no | `strict` | Cloud credential validation mode. `warn` or `skip` also marks a local trial. |

## `secrets`

`crates/shared/manifest/src/profile/secrets.rs`. Points the bootstrap at the secrets document; it does not contain secret values.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `source` | enum `file` \| `env` \| `vault` | yes | — | Where to read secrets from. `file` reads `secrets_path`; `env` reads environment variables (with a file-first fallback when not on a deployment host); `vault` reads a KV v2 document. |
| `secrets_path` | string | for `file` | — | Path to the secrets file, resolved relative to the profile directory (with `~/` home expansion). Required for `source: file`; unused for `source: vault`. |
| `validation` | enum `strict` \| `warn` \| `skip` | no | `warn` | How a loaded document is checked. It does not govern whether a source may be abandoned: a Vault fetch failure aborts the boot under every mode. |
| `vault` | object | for `vault` | absent | KV v2 access. Required when `source: vault`, and refused for the other two sources. See [`secrets.vault`](#secretsvault). |
| `refresh_secs` | u64 | no | absent | `source: file` only. Re-read the secrets file on this interval (minimum `60`), so a rotated Kubernetes Secret mounted as a volume reaches the running process without a restart. Every replica and every role reloads its own store; there is no cluster lock. Pinned keys (`encryption_master_key`, `oauth_at_rest_pepper`, `manifest_signing_secret_seed`, `database_url`, `database_write_url`, `database_session_url`, `signing_key_pem`, `signing_key_staged_pem`, `signing_key_previous_keys`, `jwt_secret`) still require a restart: a reload that changes one is refused. An `external` source sets its interval on `secrets.external.refresh_secs` instead. |

### `secrets.vault`

`crates/shared/manifest/src/profile/vault.rs`. See [`guides/vault-secrets.md`](../guides/vault-secrets.md) for the task-oriented version.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `address` | string | yes | — | Vault or OpenBao base URL. Validated by the outbound-URL guard, so a private literal needs the host in `SYSTEMPROMPT_TRUSTED_HTTP_HOSTS`. Redirects are not followed. |
| `mount` | string | no | `secret` | KV v2 mount name. |
| `path` | string | yes | — | Path of the document holding the `secrets.json` shape. |
| `namespace` | string | no | absent | Sent as `X-Vault-Namespace`. |
| `auth` | object | yes | — | Login method; tagged by `method`. See below. |
| `keys` | map of string → `{path, field}` | no | `{}` | Per-key overrides read after the base document. Each names a KV path and the field to take from it. A named field that does not exist is an error. |
| `ca_cert_path` | string | no | absent | PEM bundle for a private CA. There is no TLS-verification bypass; `deny_unknown_fields` makes `skip_verify` a parse error. |
| `timeout_secs` | integer | no | `10` | Per-request timeout; maximum `120`. |
| `retries` | integer | no | `3` | Bounded retries on connect failures, 5xx and 429 only; maximum `10`. |

`auth.method` is one of:

| `method` | Keys | Defaults |
|-----|------|----------|
| `token` | `token_env`, `token_file` | `VAULT_TOKEN`; `token_file` absent |
| `approle` | `role_id_env`, `secret_id_env`, `mount` | `VAULT_ROLE_ID`, `VAULT_SECRET_ID`, `approle` |
| `kubernetes` | `role` (required), `jwt_path`, `mount` | `/var/run/secrets/kubernetes.io/serviceaccount/token`, `kubernetes` |

The token is never a profile key. Writing `${VAULT_TOKEN}` into `profile.yaml` is forbidden; the token comes from the environment, a file, or a login. Child processes are handed the resolved secrets and never inherit Vault credentials.

**Source precedence** (`crates/infra/config/src/bootstrap/secrets/resolve.rs`), highest first: subprocess environment; `source: vault`, including on deployment hosts; deployment host environment; `source: env` locally, file first; `source: file`.

## `services`

`crates/shared/manifest/src/profile/services.rs`. Where the services tree comes from. An absent block, or one with no `sources`, serves the tree at `paths.services` — the default. See [`guides/services-bundles.md`](../guides/services-bundles.md).

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `sources` | list of object | no | `[]` | Bundles composed, in order, into the served tree. Empty means the baked tree. |
| `cache_dir` | string | no | `<paths.system>/services-cache` | Where fetched and composed bundles live. Must be absolute, and under `/app` for `target: cloud`. |
| `on_fetch_failure` | enum `fail_closed` \| `use_last_good` \| `use_bundled` | no | `use_last_good` | What to serve when a source cannot be fetched or fails verification. Every path logs the failure and is reported by the status endpoint's provenance. |
| `port_offset` | integer | no | `0` | Added to every port the services tree declares. |

Each entry in `sources`:

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `name` | string | yes | — | Unique per profile. Keys the cache and labels every status row and log line. |
| `https` | object | one of | absent | `url`, plus optional `auth_secret` and `verify`. |
| `oci` | object | one of | absent | `reference`, plus optional `auth_secret` and `verify`. |

Naming both `https` and `oci`, or neither, is a profile error. `auth_secret` names a key in the secrets document, never a value.

`verify` takes `sha256` (a 64-hex archive digest) and `ed25519_public_keys` (base64 32-byte keys). At least one is required for every source; an empty `verify` is refused. Verification is fatal at every step and runs in order: archive digest, manifest signature, per-file checksums, content hash.

Ownership is derived from the files a bundle actually ships, not from its manifest's `owns` block: verification refuses a manifest whose files reach a directory or id it does not declare, or that lists an unsafe path, and composition copies only the verified files. The marketplace directories (`marketplaces`, `plugins`, `skills`, `rules`, `hooks`, `artifacts`) are shared: several sources may contribute, each entry under its own id, and ids are claimed exclusively. Every other directory (`access-control/`, `gateway/`, `config/`, `ai/`, `agents/`, `mcp/`, …) is base-only and may be shipped by the first source alone. Two sources claiming the same id, or writing the same path outside a shared directory, is a boot error naming both.

### Managed MCP servers (`services/mcp/*.yaml`)

`crates/shared/models/src/mcp/deployment.rs`. Each file declares `mcp_servers.<name>` entries; the keys the bridge and boot validation depend on:

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `enabled` | bool | yes | — | Whether the server is served, validated and published to bridges. |
| `tool_policy` | enum `allow` \| `deny` \| `prompt` | yes, for every enabled server | — | The decision a bridge-managed client (Claude Code, Claude Desktop) applies to every tool the server exposes. `allow` skips the per-call prompt; `prompt` asks; `deny` blocks. A server without it is withheld from the signed bridge manifest and `admin config validate` / startup report `mcp_servers.<name>.tool_policy` as an error. |
| `endpoint` | string | for `external` servers | — | Absolute URL, or a path relative to the gateway. |
| `external_auth` | object | no | absent | Per-user bearer resolution for an `external` server (`token_endpoint`, `header`, `scheme`). |

### Document store (`services/config/files.yaml`)

`crates/domain/files/src/config/documents.rs` and `document_limits.rs`. The `files.documents` section of `services/config/files.yaml` configures the shared document store ([documents.md](../documents.md)). It is implementation configuration, so it lives in the services tree, not the profile. Every key is optional; the store is off by default and a value outside its bounds is a validation error at boot.

| Key | Type | Default | Bounds | Meaning |
|-----|------|---------|--------|---------|
| `enabled` | bool | `false` | | Mounts `/api/v1/documents`, `/api/v1/document-folders` and `/v1/bridge/drive/*`, runs the document jobs and lets an MCP server compose the document tools. Off, every path answers `404` and the jobs return without work. |
| `maxUploadBytes` | integer | `67108864` (64 MiB) | 1 MiB to 2 GiB | Largest accepted document body; the document router's body limit is this plus 64 KiB. |
| `blobGcGraceHours` | integer | `24` | at least 1 | Age before an unreferenced blob may be deleted by `document_blob_gc`. |
| `presenceTtlSecs` | integer | `90` | at least 1 | How long a presence beacon or awareness state stays valid. |
| `trashRetentionDays` | integer | `30` | at least 1 | How long a trashed document is kept before `document_trash_purge` deletes it. |
| `search.textConfig` | string | `simple` | lowercase identifier, optionally schema-qualified | The Postgres text-search configuration the search index is built with and queries are parsed with. Rows built with another configuration are absent from search until `document_text_reconfigure` rebuilds them from their stored text. Boot fails when the database has no configuration of that name. |
| `accessRequests` | bool | `false` | | Lets a signed-in user with no level request access from the owner, and adds `can_request: true` to that user's `not_found` refusals on an existing document (which discloses that the document exists). |
| `renderedHtml.scripts` | bool | `false` | | Lets the rendered view of an HTML document no agent has written (`GET /api/v1/documents/{id}/rendered`) run the document's scripts inside its sandbox. The page stays an opaque-origin document with no session, cookie or route of the installation in reach. |
| `renderedHtml.remoteOrigins` | list of origins | `[]` | `https` only; no path, query, fragment, userinfo or wildcard; lowercase, as its own origin | The origins the rendered view may load styles, images, fonts and media from, and scripts too when `scripts` is on. Empty, the page loads only what the file embeds. An entry that is not exactly an `https` origin is refused when the profile loads. With scripts on, a page can send its own content out by navigating its own frame whatever this list holds; a client embedding the rendered view must block that frame's navigation. |
| `renderedHtml.agentAuthored.scripts` | bool | `false` | not on unless `scripts` is | `scripts` for a document that carries agent content (any revision, accepted proposal or create by an agent, or a copy of such a document; the flag is never cleared). |
| `renderedHtml.agentAuthored.remoteOrigins` | list of origins | `[]` | a subset of `remoteOrigins` | `remoteOrigins` for a document that carries agent content. A tier wider than the top level is refused when the profile loads. |
| `limits.maxOpsPerCall` | integer | `200` | 1 to 10,000 | Edit operations in one call. |
| `limits.maxOpTextBytes` | integer | `1048576` (1 MiB) | 1 KiB to 64 MiB | Text one operation carries. |
| `limits.maxMarkdownBytes` | integer | `1048576` (1 MiB) | 1 KiB to 64 MiB | Markdown, HTML or whole-document text one operation carries. |
| `limits.maxCommentBytes` | integer | `16384` (16 KiB) | 256 B to 1 MiB | A comment body. |
| `limits.maxCollabUpdateBytes` | integer | `4194304` (4 MiB) | 1 KiB to 64 MiB | One live co-editing update. |
| `limits.maxCursorBytes` | integer | `4096` (4 KiB) | 256 B to 64 KiB | One editor cursor payload. |
| `limits.pdfPages` | integer | `500` | 1 to 5,000 | Pages a PDF export may run to; a longer rendering is refused as `too_large`. |
| `limits.agentEditsPerHour` | integer | `600` | 1 to 1,000,000 | Edit operations a user's agents may make per hour, per replica; more are refused as `agent_rate_limited`. |
| `limits.maxPackagePartBytes` | integer | `67108864` (64 MiB) | 1 MiB to 256 MiB | Bytes one part of an Office zip package (docx, xlsx, pptx, odt, ods, odp) may inflate to. |
| `limits.maxPackageInflatedBytes` | integer | `268435456` (256 MiB) | 1 MiB to 1 GiB | Bytes all parts of an Office zip package may inflate to together. |
| `limits.maxPackageParts` | integer | `4096` | 16 to 65,536 | Entries an Office zip package may list. |

A request over any `limits.*` value or `maxUploadBytes` is refused with `too_large` (HTTP 413). The MCP server declaration (`services/mcp/<name>.yaml` `enabled:`) and the bridge's `[drive] enabled` setting are the two further switches that decide whether agents and devices use the store.

## `extensions`

`crates/shared/manifest/src/profile/mod.rs:58`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `disabled` | list of string | no | `[]` | Member IDs to disable. A disabled member is not admitted: none of its routes, jobs, retention, slot contributions or provided state is built, mounted or run. An ID that names no composed member, an ID of a required core member, or a disabled member whose provided state an admitted member requires, refuses the boot. A refusal of an entry interpolated from `${VAR}` names "the value of `${VAR}`", never the resolved value, on boot, in the CLI and in target admission. |

| `secrets` | map of member ID to list of string | no | `{}` | The custom secrets the operator grants each member. Each entry is an exact secret name (`acme_api_key`) or a prefix ending in one `*` (`acme_*`); an empty name, a bare `*` and any other `*` are refused when the profile parses, and an ID that names no composed member refuses the boot. A member reads a custom secret only when it declared the name (or a prefix covering it) and a grant here covers it; with no grant it reads none, and a member declaring a name no grant covers refuses the boot. Matching is byte-exact and case-sensitive: `acme_*` covers `acme_x`, never `acmex`, `ACME_x` or `acme_`. A name the platform itself references (its pinned keys, the licence signing and MCP credential broker secrets, and every secret field of the profile and the services config, such as a Slack signing secret, an MCP connector client secret, a storage bucket credential or a bundle source `auth_secret`) is refused even when granted, and a reload that starts referencing a granted name refuses it from then on. |

```yaml
extensions:
  secrets:
    acme-portal: [acme_api_key, "acme_webhook_*"]
```

See [`concepts/extensions.md`](../concepts/extensions.md) for the extension model.

## Provider catalog and gateway — moved to the services tree

`providers:` and `gateway:` are not profile sections. A profile that still carries either
key fails to parse with `ProfileError::MovedToServices`, which names the key and the file it
belongs in (`crates/shared/manifest/src/profile/mod.rs`). The reason is what the two sections
are: a model catalog (providers, models, pricing, capabilities, limits) and the routes onto it
change only when the product changes, carry no credential, and are identical across every
environment — implementation configuration, like agents and MCP servers, not deployment
configuration; in a profile they would be copied by hand into every environment and drift.

Both live under `paths.services` and are loaded, merged, and validated by the services
loader (`crates/infra/loader/src/config_loader/`):

| Services key | Conventional file | Type | Meaning |
|--------------|-------------------|------|---------|
| `providers` | `services/ai/providers.yaml` | list of provider entries | The provider registry: each upstream's wire protocol, surface, endpoint, `api_key_secret`, extra headers, per-model pricing/capabilities/limits, and governance flags (`crates/shared/manifest/src/services/catalog/providers.rs`). Entries concatenate across includes; a provider name declared twice is a load error. |
| `gateway` | `services/ai/gateway.yaml` | object | The provider-facing inference proxy: `enabled`, `routes[]`, `default_provider`, `default_model`, `allow_unlisted_models`, `hidden_requires_route` (default `true`: a catalog model marked `hidden` is served only when a declared route pattern matches it, never through catalog membership or the route synthesised from `default_provider`), `require_scopes` (dimensions every request must resolve a scope value for; see [scope attribution](./http-api.md#scope-attribution)), `auth_scheme`, `inference_path_prefix`, `system_prompt_overrides[]`, `bridge_releases` (`crates/shared/manifest/src/services/gateway/`). First file to declare it wins across includes. |

Both files must be listed in the root aggregator's `includes:` (`services/config/config.yaml`);
`systemprompt admin setup` writes them from the embedded seed catalog when absent and appends
them. `admin config catalog …` and `admin config gateway …` edit those files, validate the
result against the merged registry, and never touch the profile.

### `gateway.routes[]`

`crates/shared/manifest/src/services/gateway/route/mod.rs`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `id` | string | no | derived | Stable route id; synthesized from pattern and provider when empty. Addressed from `access_control_rules`. |
| `model_pattern` | string | yes | — | Match pattern. `*` matches all; `prefix*` and `*suffix` are supported; otherwise exact. |
| `provider` | string | yes | — | Provider name; must be declared in `providers`. The route carries no endpoint or credential of its own. |
| `upstream_model` | string | no | requested model | Override model name sent upstream. |
| `extra_headers` | map<string,string> | no | `{}` | Additional upstream request headers. May not name `authorization`, `x-api-key`, `x-goog-api-key`, `anthropic-version`, `content-type`, `content-length` or `host`. |
| `accepted_betas` | list<string> | no | all on first-party; none on Vertex AI | The `anthropic-beta` values forwarded from a client request. Vertex AI rejects a beta it does not serve, so a Vertex provider forwards only the betas listed here. The 1M context window needs no beta on either host. |
| `pricing` | object | no | absent | Route-level pricing override; otherwise the matching `providers[].models[].pricing` applies. |
| `when` | object | no | absent | Request-type match (`RouteMatch`). |
| `requires` | object | no | absent | Governance requirements the resolved model must satisfy (`RouteRequirements`). |
| `fallbacks` | list of `{provider, upstream_model}` | no | `[]` | Deployments tried in order after `provider` when a deployment exhausts its 429/503 retry budget, answers any other 5xx, or is unreachable. Each `provider` must be declared in `providers` and appear once per chain; each deployment is validated against the route's pricing and `requires` as the route it will serve. Each deployment sits behind its provider's circuit breaker (`resilience:`): tripped deployments are skipped while a healthy one remains, and when none is healthy all are tried in order. A provider (such as the Anthropic API) is only used when listed. The audit row records `served_provider` and `route_match` carries `failover:a->b->c`; cost is the serving deployment's catalog rate; `gateway_upstream_failovers_total{from,to,reason}` counts every hop. `upstream_model` defaults to the requested model. |
| `by_scope` | object | no | absent | Per-scope chains keyed by the value a request is attributed to in one scope dimension: `dimension` (a registered scope dimension, e.g. `project`), `chains` (`{<value>: {provider, upstream_model, fallbacks}}`, at least one, no empty key) and `unmapped` (`deny`, the default, or `shared`). A request with no value for the dimension uses the route's own chain; a mapped value uses its chain; an unmapped value is refused before any upstream call unless `unmapped: shared` sends it down the route's chain. `route_match` records `scope:<dimension>=<value>`. |
| `strategy` | `ordered` \| `weighted` \| `least_busy` | no | `ordered` | Which deployment of the chain a request tries first. `ordered` is the chain order. `weighted` draws the first attempt by `weight` among the deployments whose circuit breaker is closed and tries the rest in descending weight. `least_busy` sends the first attempt to the healthy deployment with the fewest requests in flight in this process (counted from send until the upstream answers; not cluster-wide). Failover after the first attempt is unchanged. Also settable per `by_scope` chain. A non-`ordered` strategy adds `strategy:<name>` to `route_match`; `gateway_deployment_selected_total{route,provider,strategy}` counts every selection. |
| `weight` | integer ≥ 1 | no | `1` | The primary deployment's weight under `strategy: weighted`; each `fallbacks` entry (and each `by_scope` chain and its fallbacks) takes its own `weight`. `weight: 0` is refused at load. A weight under `ordered` or `least_busy` is accepted and ignored. |
| `context_fallbacks` | list of `{provider, upstream_model}` | no | `[]` | Deployments for requests too large for the selected deployment's model. Before any upstream call the gateway estimates the request's input tokens from its text (system, messages, tool results; images and tool inputs are not counted, so the estimate errs low) and compares it with the model's catalog `limits.context_window`. A request that does not fit is sent to the `context_fallbacks` whose window fits it, in order (`route_match` records `context_window:a->b`; `gateway_context_fallbacks_total{from,to}` counts it); with none, it is refused with a 400 in the caller's wire format whose `error.error_key` is `context_window_exceeded`, naming the estimate, the limit and the model. A model with no declared window is never refused, failover deployments whose declared window is too small are skipped, and `max_tokens` is clamped to the model's output ceiling rather than refused. Each entry is validated like a `fallbacks` entry. Also settable per `by_scope` chain. |

Every provider endpoint is validated through the shared outbound-URL guard
(`validate_outbound_url`, `crates/shared/models/src/net/mod.rs`), which rejects loopback,
private-network, link-local and CGNAT destinations so the proxy cannot become an SSRF primitive.
`!include <file>` in a `system_prompt_overrides[].prompt` resolves relative to the file that
carries the `gateway:` block.

### Migrating a profile

Move the `providers:` block of `profile.yaml` into `services/ai/providers.yaml` and the
`gateway:` block into `services/ai/gateway.yaml`, list both under `includes:` in
`services/config/config.yaml`, and delete them from the profile. Nothing inside either block
changes shape. A profile that still carries a `gateway.catalog:` block (removed earlier) moves
its `providers[]` entries into `providers` and expresses each `models[]` entry as a
`gateway.routes[]` entry.

## `governance`

`crates/shared/manifest/src/profile/governance.rs`. Configures the authorization hook for the gateway and MCP planes. The hook is fail-closed: an absent `governance` block, absent `authz`, or unparseable config installs a deny-all hook.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `authz` | object | no | absent | Authorization hook config. See [`governance.authz.hook`](#governanceauthzhook). |
| `quota.shared_subject_shards` | integer | no | `8` | Rows a quota window keyed by a shared subject (anything other than `user` or `api_key`) is spread over, 1–64. Admission checks the summed total; each extra shard can admit up to one more concurrent reservation past a ceiling. `1` restores exact single-row accounting. |
| `quota.principal_subject_shards` | integer | no | `1` | The same for `user` and `api_key` windows, 1–64. |

### `governance.authz.hook`

`crates/shared/manifest/src/profile/governance.rs:53`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `mode` | enum `webhook` \| `disabled` \| `unrestricted` | yes | — | `webhook`: POST each request to the server's own `/api/public/govern/authz` (derived from `server.host`/`server.port`); any transport error, non-2xx, or decode failure denies. `disabled`: deny every request (surface installed). `unrestricted`: allow every request — test/dev only. |
| `timeout_ms` | u64 | no | `500` | Per-request hook timeout. |
| `acknowledgement` | string | conditional | absent | Required for `unrestricted` mode; must equal the literal `I understand this disables all authorization` or bootstrap errors. |

```yaml
governance:
  authz:
    hook:
      mode: webhook
      timeout_ms: 500
```

## `observability`

`crates/shared/manifest/src/profile/observability.rs`. The gateway *ingests* OTLP at `POST /otel`; this block is the other direction. When `otlp` is set (and the server is built with the `otel` feature), the server exports its own `tracing` pipeline live to the collector named here: every log entry it persists as a log record, and every span under a platform trace as a span. Metrics are not exported; they stay on the Prometheus `/metrics` listener. Operating notes: [operate.md §5](../guides/operate.md#5-ingest-and-export-opentelemetry-otlp).

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `otlp` | object | no | absent | The collector. Absent means nothing is exported. |
| `log_format` | enum `text` \| `json` | no | `text` | How the process writes its own log events to **stderr**. `json` writes one object per line (`timestamp`, `level`, `target`, `fields`, `spans`, `instance`) for Fluent Bit, Vector or Loki. Both formats redact the same secret-bearing fields. `runtime.output_format` governs CLI command output only, not this stream. |

### `observability.otlp`

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `endpoint` | string | yes | — | Collector base URL, `http://` or `https://` with a host. OTLP/HTTP appends `/v1/traces` and `/v1/logs`; an endpoint that already ends in that path is used as given. `${VAR}` interpolation applies. |
| `protocol` | enum `http` \| `grpc` | no | `http` | `http` is OTLP/HTTP with protobuf bodies. `grpc` is reserved and **fails validation** as not yet supported — point the exporter at the collector's HTTP receiver (default port 4318). |
| `headers` | map string → string | no | `{}` | Sent verbatim on every export request (`Authorization`, `DD-API-KEY`, `X-Scope-OrgID`, …). Names must be valid HTTP header names; values may not contain line breaks. |
| `signals` | list of `traces` \| `logs` | no | `[traces, logs]` | Which signals to export. Must be non-empty with no repeats. |
| `batch_seconds` | u64 | no | `15` | Longest an item waits in the export queue before its batch is posted (`1`–`3600`); a batch also ships as soon as it holds 512 items. |

```yaml
observability:
  otlp:
    endpoint: https://otlp.example.com:4318
    headers:
      Authorization: "Bearer ${OTLP_TOKEN}"
    signals: [traces, logs]
    batch_seconds: 30
```

## `remote`

`crates/shared/manifest/src/profile/remote.rs`. The operator's switch for the `Remote` execution mode, which runs a session's headless role on this server in the Linux sandbox. `Remote` has not completed its security review and is off unless this block switches it on; it also sets the per-user and per-node session caps. Every other `Remote` value (isolation level, wall clock, process, checkout and write bounds) is the provisional one and does not move with it. While it is on, the server logs a warning at start-up naming the items owed before `Remote` may be on by default.

| Key | Type | Required | Default | Meaning |
|-----|------|----------|---------|---------|
| `enabled` | bool | no | `false` | Offer `Remote` and accept `Remote` starts. Off, the mode report gives `Remote` as unavailable with `NotEnabledOnThisInstance`. |
| `cgroup_parent` | path | no | absent | The cgroup v2 directory delegated to this server; each role's process tree runs in a leaf of its own under it. With none, `Remote` is reported unavailable and every start is refused `IsolationUnavailable`. |
| `per_user_sessions` | integer, 1 to 256 | no | `2` | How many `Remote` sessions one person may hold at once. A session counts while it is running or awaiting approval. Once its turn has ended it is released: its role exits, it stops counting, and the next message re-launches it (counting again from then). A start past the cap is refused `429 Too Many Requests` with `error_key` `remote_user_at_limit`; ending a session frees its place. |
| `per_node_sessions` | integer, 1 to 256 | no | `8` | How many `Remote` roles this node runs at once. A start or re-launch past it is refused `429` with `error_key` `remote_node_at_limit`. Must be at least `per_user_sessions`. |
| `released_retention_hours` | integer, 1 to 720 | no | `24` | How long a released session keeps its workspace and engine store on the node that ran it. Past it the session is ended `completed` (a checkout's changes are left as a patch) and its directories are removed. A released session re-launches only on that node; if the node no longer holds its state the session is ended `failed` with `RUN_ERROR` code `remote_state_lost`. |

`Remote` is offered only on a Linux node whose kernel provides every guarantee a role needs: Landlock (ABI 6 for signal scoping), seccomp, user and network namespaces, and the delegated cgroup above. A node that lacks one reports `Remote` unavailable and logs which guarantees are missing; it is never started weaker.

```yaml
remote:
  enabled: true
  cgroup_parent: /sys/fs/cgroup/systemprompt
  per_user_sessions: 4
  per_node_sessions: 16
  released_retention_hours: 48
```

A cap of `0`, a cap above `256`, a `per_user_sessions` above `per_node_sessions`, or a `released_retention_hours` outside 1 to 720 fails profile validation with an error naming the field.

## `${VAR}` interpolation

Each profile layer (`base.yaml` and the overlay) is parsed as YAML first; the loader then substitutes `${VAR}` and `${VAR:-default}` tokens inside string values with the environment variable `VAR` (`crates/shared/manifest/src/env/`). Mapping keys are never interpolated.

- A substituted value is always data: a `#`, `: `, newline or brace in it cannot start a comment, end the value early, or add a key.
- A value that is exactly one placeholder takes the type of the field it lands in, never the type its text looks like: a field that accepts a string receives the value as a string (a secret such as `12345`, `true`, `null`, `0x1F` or `007` stays text), and a numeric or boolean field receives it parsed (`port: ${PORT}` is an integer). An empty value (an empty variable or `${VAR:-}`) is null where the field accepts null and the empty string otherwise. A placeholder embedded in a longer string always yields a string. Mapping keys are never interpolated.
- A variable that is unset or empty and has no `:-` default fails the load with an error naming the variable and the key path (for example `server.external_url`). For a variable that is legitimately absent on some hosts, write the fallback explicitly: `${VAR:-}` (null for an optional field, the empty string for a required string) or `${VAR:-value}`. An empty variable counts as unset.
- Booting a profile (the server, and every CLI command that opens its database or services) resolves every value. Commands that only inspect, select or ship a profile (`cloud deploy`, `cloud doctor`, `cloud backup`, `cloud profile show`, `admin session list|switch|logout`) leave a variable this host does not set as an unresolved value, so a profile carrying target-only variables (for example ones injected as platform secrets) can be deployed from a workstation. Such a command fails, naming the variable, only when it needs a section that holds one; a refusal of the `extensions.disabled` list names the variable an entry came from, never its resolved value. `cloud deploy` and `cloud doctor` still run every profile validation rule and preflight check whose inputs resolve on the host, so an invalid resolved field blocks the deploy exactly as it does for a fully resolved profile; each rule or check that reads an unresolved value is listed as not evaluated with the variables it needs.
- `cloud deploy` discovers the Vault bootstrap variables to push from the profile as written, before interpolation, so `secrets.vault.address: ${VAULT_ADDR}` pushes `VAULT_ADDR` whether or not it is set in the deploying shell.

```yaml
server:
  external_url: ${PUBLIC_BASE_URL}
```

### Services YAML

Every file of the services tree (`services/config/config.yaml`, its `includes:` fragments, the `services/ai/` catalog files, and the discovered `skills/*/config.yaml`, `plugins/*/config.yaml` and `marketplaces/*/config.yaml` descriptors) goes through the same substitution before it is deserialized (`crates/shared/manifest/src/services/interpolation.rs`). This lets one services tree vary per environment, for example a provider endpoint, an MCP server URL or `env` map, or an agent URL.

- Any string value may carry a placeholder, except values under the keys `system_prompt`, `system_prompts`, `system_prompt_overrides`, `prompt`, `instructions`, `description`, `body`, `content`, `example`, `examples`, `template`, `status_message`, `hooks`, `command` and `frontmatter`. Those hold authored text, runtime-expanded commands or frontmatter carried through to the client, so a literal `${…}` in a prompt, skill instructions, a hook command or skill frontmatter reaches its consumer unchanged.
- The variables a client expands in a delivered plugin (`CLAUDE_PLUGIN_ROOT`, `CLAUDE_PLUGIN_DATA`, `CLAUDE_SKILL_DIR`, `CLAUDE_PROJECT_DIR`) are left as written in every field and are never read from the server's environment.
- The services types carry no schema, so a substituted value is always a string: a numeric or boolean field (a port, a flag) does not accept a placeholder.
- A variable that is unset or empty and has no `:-` default fails the load with an error naming the file, the variable and the key path (for example `providers.anthropic.endpoints.api.url`).
- A load for inspection resolves what this host sets and leaves an unresolved placeholder as its original text instead of failing. The resolved text still has to pass validation, so a value that must be a well-formed URL fails validation while its variable is unset.
- Writers that save services YAML back to disk read the files as written, so a placeholder is preserved, never replaced by its value.

```yaml
providers:
  anthropic:
    credential: anthropic
    endpoints:
      api: { wire: anthropic, url: "${ANTHROPIC_BASE_URL:-https://api.anthropic.com/v1}" }
```

## Secrets envelope

Secret values are never stored in `profile.yaml`. They live in a separate JSON document referenced by the [`secrets`](#secrets) section, loaded by `SecretsBootstrap`. The envelope is customer-owned; the binary never holds a master key. Schema in `crates/shared/manifest/src/secrets.rs`.

| Field | JSON key | Type | Required | Notes |
|-------|----------|------|----------|-------|
| `oauth_at_rest_pepper` | `oauth_at_rest_pepper` | string | yes | Minimum 32 characters (`secrets.rs:13`); shorter values fail validation. |
| `database_url` | `database_url` | string | yes | Primary connection string. |
| `manifest_signing_secret_seed` | `manifest_signing_secret_seed` | string | yes | Standard base64 of exactly 32 random bytes; the Ed25519 manifest signing seed. Never generated at boot: every replica must carry the same value. Mint it with `systemprompt admin identity generate --json`. |
| `signing_key_pem` | `signing_key_pem` | string | yes on `cloud` and deployment hosts | Standard base64 of the full PKCS#8 PEM text (`-----BEGIN PRIVATE KEY-----` …) of the JWT signing key (Ed25519 when minted by the CLI; an RSA key is still accepted). Local profiles may point `security.signing_key_path` at a file instead. Mint it with `systemprompt admin identity generate --json`. |
| `signing_key_staged_pem` | `signing_key_staged_pem` | string | no | A staged Ed25519 key in the same encoding, written by `admin keys stage`: accepted for verification and published in the JWKS, not yet used for signing. `admin keys promote` makes it the signer. |
| `signing_key_previous_keys` | `signing_key_previous_keys` | string | no | Retired verification keys (public halves only, each with its own expiry), written by `admin keys promote` and `rotate`. A retired key verifies and is published until its expiry; `--revoke` empties the list. Managed by the CLI. |
| `database_write_url` | `database_write_url` | string | no | Separate write endpoint. |
| `database_session_url` | `database_session_url` | string | no | Direct (unpooled) primary connection for `LISTEN`, session advisory locks and migrations; set it when `database_url` goes through a transaction-mode pooler. See [guides/database-connections.md](../guides/database-connections.md). |
| `external_database_url` | `external_database_url` | string | no | Used when `database.external_db_access` is `true`. |
| `internal_database_url` | `internal_database_url` | string | no | Internal connection string. |
| `gemini` | `gemini` | string | no | Gemini API key. |
| `anthropic` | `anthropic` | string | no | Anthropic API key. |
| `openai` | `openai` | string | no | OpenAI API key. |
| `github` | `github` | string | no | GitHub token. |
| `moonshot` | `moonshot` | string | no | Moonshot/Kimi key. |
| `qwen` | `qwen` | string | no | Qwen/DashScope key. |
| `encryption_master_key` | `encryption_master_key` | string | yes | 32 random bytes as 64 hex characters (`openssl rand -hex 32`); `admin setup` and `admin identity generate` mint it. Encrypts the gateway's per-request accounting receipts (and extensions' stored grants). Validated at secrets bootstrap: a missing or malformed key is refused before migrations run, whether or not the gateway is enabled. Preserve it across restarts and replicas. |
| (custom) | any other key | string | no | Extra keys flatten into a `custom` map and are addressable by name. |

`null` values are stripped before deserialization (`secrets.rs:62`).

### Environment-variable source

When `secrets.source` is `env` (or a Fly.io container is detected via `FLY_APP_NAME`), secrets are read from environment variables instead of the file (`secrets/loader.rs`). Mapping:

| Secret | Environment variable |
|--------|----------------------|
| `oauth_at_rest_pepper` | `OAUTH_AT_REST_PEPPER` (required) |
| `database_url` | `DATABASE_URL` (required) |
| `manifest_signing_secret_seed` | `MANIFEST_SIGNING_SECRET_SEED` (required) |
| `signing_key_pem` | `SIGNING_KEY_PEM` (required on deployment hosts) |
| `signing_key_staged_pem` | `SIGNING_KEY_STAGED_PEM` |
| `signing_key_previous_keys` | `SIGNING_KEY_PREVIOUS_KEYS` |
| `database_write_url` | `DATABASE_WRITE_URL` |
| `database_session_url` | `DATABASE_SESSION_URL` |
| `external_database_url` | `EXTERNAL_DATABASE_URL` |
| `internal_database_url` | `INTERNAL_DATABASE_URL` |
| `gemini` | `GEMINI_API_KEY` |
| `anthropic` | `ANTHROPIC_API_KEY` |
| `openai` | `OPENAI_API_KEY` |
| `github` | `GITHUB_TOKEN` |
| `moonshot` | `MOONSHOT_API_KEY` or `KIMI_API_KEY` |
| `qwen` | `QWEN_API_KEY` or `DASHSCOPE_API_KEY` |
| `encryption_master_key` | `ENCRYPTION_MASTER_KEY`, listed in `SYSTEMPROMPT_CUSTOM_SECRETS` (required) |
| (custom) | names listed in `SYSTEMPROMPT_CUSTOM_SECRETS` (comma-separated) |

## Bootstrap order

Configuration is assembled in a fixed sequence; later stages depend on earlier ones (`crates/infra/config/src/bootstrap/`). The type-state `BootstrapSequence` enforces that secrets cannot initialize before the profile (`bootstrap/mod.rs:48-93`).

1. **ProfileBootstrap** — reads `profile.yaml`, performs `${VAR}` interpolation, resolves relative paths, deserializes into `Profile`.
2. **ServicesState** — resolves the services root first: with `services.sources` configured, each bundle is fetched, verified, composed and swapped in before paths are derived; otherwise the root is `paths.services`. It then loads the tree through the services loader (`crates/infra/loader/src/services_state.rs`): merges every include, resolves the gateway spec to its runtime form, validates the provider registry and the gateway's references into it. A tree that does not load is a boot failure.
3. **SecretsBootstrap** — loads the secrets document from the resolved source (file, environment, or Vault KV v2), validates required fields (e.g. the 32-char pepper), ensures the manifest signing seed. A Vault fetch that fails aborts the boot under every validation mode.
4. **CredentialsBootstrap** — loads cloud credentials (file, or environment in a Fly.io container) and validates them against the cloud API for `cloud` targets (`crates/infra/cloud/src/credentials_bootstrap/`).
5. **Config** — composes the validated profile and resolved secrets into the runtime config.
6. **AppContext** — constructs the application context (database pool, services, resolved system admin) consumed by the API and CLI.

## Minimal local profile

A complete, parsing local profile with required keys and representative defaults:

```yaml
name: local
display_name: Local Development
target: local
site:
  name: My systemprompt instance
database:
  type: postgres
server:
  host: 127.0.0.1
  port: 8080
  external_url: http://127.0.0.1:8080
paths:
  root: ../../..
  system: .
  services: services
  bin: target/release
security:
  jwt_access_token_expiration: 3600
  jwt_refresh_token_expiration: 2592000
  jwt_audiences: [web, api, a2a, mcp]
rate_limits: {}
system_admin:
  username: admin
secrets:
  secrets_path: ../secrets/local.secrets.json
  source: file
```

The matching secrets file:

```json
{
  "oauth_at_rest_pepper": "a-string-of-at-least-thirty-two-chars",
  "database_url": "postgresql://user:pass@localhost:5432/db",
  "manifest_signing_secret_seed": "<base64-encoded 32-byte seed>",
  "encryption_master_key": "<64 hex characters>"
}
```

## Related

- [HTTP API reference](./http-api.md) — routes whose rate limits are configured above.
- [Extensions](../concepts/extensions.md) — what the `extensions.disabled` list controls.
- [Feature flags](./feature-flags.md) — facade build features that bring in the API, CLI, and gateway code paths.
