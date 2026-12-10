# HTTP API Reference

The complete HTTP surface of the systemprompt-core API server, grouped by area. Each route lists its method, path, authentication requirement, and purpose.

A2A is the agent-to-agent protocol; MCP is the Model Context Protocol. The gateway is the provider-facing proxy that accepts vendor-shaped requests (Anthropic Messages, OpenAI Responses) and routes them through the platform.

## Conventions

- Path constants are defined in `crates/shared/models/src/modules/api_paths/`. Routes are served two ways. The route sets of the capability members (the `*_routes` functions under `src/http/` of the `*-entry` crates: OAuth, SSO and sessions, documents, uploads, issues, folders and public links, the agent webhook, stream and well-known agent cards, the MCP registry and executions, services-tree sync, brain, content, notifications, relay, Slack and Teams, among others) are admitted by the composition and mounted from the admitted table. The API server mounts by hand the A2A and MCP proxies, the gateway surface, the managed consumer routes, the live-page broker, internal links, the admin routes, discovery and the static content (`crates/entry/api/src/services/server/discovery.rs`, `crates/entry/api/src/services/server/routes/`, and the routers under `crates/entry/api/src/routes/`).
- All paths in this document are relative to the configured external base URL (`api_external_url` in the profile). Examples below use `http://127.0.0.1:8080`.
- `{name}` denotes a path parameter.
- Routes an installation adds are declared as route sets and admitted before the server mounts them. An install route may not reach a reserved core path (a row of the reservation table; for example the MCP proxy, the gateway `/v1` and `/api/public/gateway`, well-known, discovery, probes, `/`, `/api/v1/core`, documents, uploads, issues, the document share links `/s`, brain, notifications, content `/r`, analytics `/track`); the check runs at admission and again at mount, and a violation refuses the boot. An installation has no root fallback: `/`, `/{*path}` and `/{slug}` routes are refused.

### Authentication

The token plane is JWT, signed EdDSA by an Ed25519 key (new installs and every rotation) or RS256 by an RSA key (installs that have not rotated). `kid` is required, and the header `alg` must equal the algorithm bound to the key it resolves to, so alg-confusion, HMAC and `none` are rejected; `exp`/`nbf` are validated with 30 s leeway; the `act` delegation chain is depth-capped (`crates/infra/security/src/jwt/validate.rs`). There is no first-party ES256/ES384 verification path. Audience validation is required by the selected validation policy. First-party session decoding accepts the standard first-party audience set; it does not isolate each API surface by audience.

Authorization runs through a fail-closed authorization hook (default deny). Each route group is mounted with one of these policies:

| Policy in this doc | Meaning |
|--------------------|---------|
| Public | No bearer token required. |
| Authenticated | Any valid JWT. |
| User | User-type JWT (`AuthzPolicy::user()`). |
| Admin | Admin-type JWT. |
| Restricted | A named set of user types (stated per route). |

Tokens are supplied as `Authorization: Bearer <jwt>`.

### Request limits and middleware

- Body limit: 2 MiB by default (`crates/entry/api/src/services/server/builder.rs`). Routers that need another size set their own: the agent and A2A routes (one limit shared by the agent proxy, the agents router and the A2A context read), the document store and Drive (`maxUploadBytes`), uploads and the managed consumer. Raw body reads use one bounded reader; an oversized body is refused with `413` before it is read.
- Pre-authentication limit: a per-IP limiter (`rate_limits.pre_auth_ip_per_second`) runs ahead of every authenticating layer, keyed by the client address resolved through `trusted_proxies`.
- Rate limiting: per-route `tower_governor` limiters, configured under `rate_limits` in the profile. Limiting, including the pre-authentication limit, can be disabled in development (`rate_limits.disabled`).
- A trailing-slash normaliser, CORS, security headers, IP-ban middleware, and JTI revocation middleware are applied globally (`builder.rs`, `routes.rs`).

### Error response shape

Errors serialize as a JSON `ApiError` object (`crates/shared/models/src/api/errors/mod.rs`):

```json
{
  "code": "not_found",
  "message": "Execution not found: exec_123",
  "details": null,
  "error_key": null,
  "path": null,
  "validation_errors": [],
  "timestamp": "2026-05-22T12:00:00Z",
  "trace_id": null
}
```

`code` is one of: `not_found`, `bad_request`, `unauthorized`, `forbidden`, `internal_error`, `validation_error`, `conflict_error`, `rate_limited`, `service_unavailable`. Fields that are absent are omitted from the payload. Each `validation_errors` entry carries `field`, `message`, `code`, and optional `context`. A refusal at a counted limit (`remote_user_at_limit`, `remote_node_at_limit`) also carries `at_limit: { "held": <count already held>, "limit": <the limit> }`.

## Discovery

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/api/v1` | Public | Root service discovery (links to health, oauth, core, agents, mcp, stream, well-known). |
| GET | `/api/v1/core` | Public | Core-services discovery document. |
| GET | `/api/v1/agents` | Public | Agent-services discovery document. |
| GET | `/api/v1/mcp` | Public | MCP-services discovery document. |

```bash
curl http://127.0.0.1:8080/api/v1
```

## Health and metrics

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/livez` | Public | Liveness: `200` once the port is bound, even while booting. |
| GET | `/readyz` | Public | Readiness: `503` while starting, draining after `SIGTERM`, or when the database probe fails; `200` otherwise. Point load balancers here. |
| GET | `/health` | Public | Health: `200` while starting, then healthy/degraded, `503` when the database is unreachable. |
| GET | `/api/v1/health` | Public | Same as `/health`. |
| GET | `/api/v1/core/oauth/health` | Public | OAuth subsystem liveness. |
| GET | `/api/v1/health/detail` | Authenticated | Detailed health (subsystem status). |
| GET | `/metrics` | Public, separate listener | Prometheus exposition, served only on `server.metrics_port`; not mounted on the public router. Every series carries an `instance` label. |

```bash
curl http://127.0.0.1:8080/readyz
curl http://127.0.0.1:9100/metrics
```

## OAuth / OIDC

Base path `/api/v1/core/oauth` (`crates/entry/identity/src/http/oauth/`). OAuth 2.x with OIDC and WebAuthn; PKCE method S256.

### Public OAuth endpoints

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/api/v1/core/oauth/health` | Public | Subsystem health. |
| POST | `/api/v1/core/oauth/session` | Public | Issue an anonymous session token. |
| GET | `/api/v1/core/oauth/authorize` | Public | Authorization endpoint (browser flow). See [Authorization endpoint](#authorization-endpoint). |
| POST | `/api/v1/core/oauth/authorize` | Public | Allow or Deny, posted from a page the endpoint rendered. Same-origin only. |
| POST | `/api/v1/core/oauth/token` | Public | Token endpoint (authorization_code, refresh_token, client_credentials). |
| GET | `/api/v1/core/oauth/webauthn/complete` | Public | Complete a WebAuthn-bound authorization. |
| POST | `/api/v1/core/oauth/webauthn/register/start` | Public | Begin WebAuthn credential registration. |
| POST | `/api/v1/core/oauth/webauthn/register/finish` | Public | Finish WebAuthn credential registration. |
| POST | `/api/v1/core/oauth/webauthn/auth/start` | Public | Begin WebAuthn authentication. |
| POST | `/api/v1/core/oauth/webauthn/auth/finish` | Public | Finish WebAuthn authentication. |
| GET | `/api/v1/core/oauth/webauthn/link/start` | Public | Begin linking a passkey to an account. |
| POST | `/api/v1/core/oauth/webauthn/link/finish` | Public | Finish linking a passkey. |

### Authenticated OAuth endpoints

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| POST | `/api/v1/core/oauth/introspect` | User | RFC 7662 token introspection. |
| POST | `/api/v1/core/oauth/revoke` | User | RFC 7009 token revocation. |
| POST | `/api/v1/core/oauth/logout` | User | End the current session. |
| GET | `/api/v1/core/oauth/userinfo` | User | OIDC userinfo. |
| POST | `/api/v1/core/oauth/register` | Public | Dynamic client registration (RFC 7591). Open only with `security.allow_dynamic_client_registration: true`; otherwise 403 and discovery omits `registration_endpoint`. |
| GET | `/api/v1/core/oauth/register/{client_id}` | Registration token | Read a registered client (RFC 7592; `Authorization: Bearer <registration_access_token>`). |
| PUT | `/api/v1/core/oauth/register/{client_id}` | Registration token | Update a registered client. |
| DELETE | `/api/v1/core/oauth/register/{client_id}` | Registration token | Delete a registered client. |
| * | `/api/v1/core/oauth/clients/*` | User | Client management subtree. |

### Authorization endpoint

`GET /api/v1/core/oauth/authorize` takes `response_type=code`, `client_id`, `redirect_uri`, `scope`, `state` (required), `code_challenge` with `code_challenge_method=S256` (required), and optionally `resource`, `prompt`, `max_age`, `login_hint`, `display`, `ui_locales` and `response_mode=query`.

**Browser session.** The endpoint recognises a person already signed in to this browser by the `access_token` cookie the first-party web login sets (an SSO sign-in). Only that token counts: a token issued by `/token` to any client, a UI session, a bridge or plugin token and an anonymous session are not a browser session, nor is a token whose session or `jti` is revoked or whose user is inactive or a service account. A bearer header is not read. The session is used only when `redirect_uri` is present and registered for the client.

**Outcome.** With a usable browser session:

| Condition | Response |
|-----------|----------|
| The client is operator-declared, the person has allowed it the requested scopes, `prompt` does not contain `consent`, and the `redirect_uri` is `https` to a non-loopback host or `security.authorize.silent_native_clients` is `true` | `303` to `redirect_uri` with `code`, `client_id`, `state` and `iss`. No page is rendered. |
| Otherwise | A consent page naming the client, the scopes, the signed-in account and the redirect host, with Allow and Deny. It is served with `X-Frame-Options: DENY`, `frame-ancestors 'none'` and `Cache-Control: no-store`, and declares the `same-origin` referrer policy, so its form is posted with this server's `Origin`. |

The code's sign-in time, and so the `auth_time` of the tokens it is exchanged for, is the browser session's sign-in, not the time of this request. Allow stores the consent for an operator-declared client (a later Allow adds its scopes) and nothing for any other client. Consent is cleared when the client's `person_ui` setting changes or its declaration is removed; `/revoke` and `/logout` leave it.

Without a usable browser session the endpoint answers `303` to `security.login_page_url` (see [configuration.md](configuration.md#securitylogin_page_url)), or renders the passkey page when that is unset. `prompt=passkey` always renders the passkey page.

**`prompt` and `max_age`.**

| Request | Effect |
|---------|--------|
| `prompt=login`, `prompt=select_account` | The existing sign-in is not used; the person signs in again. |
| `max_age=N` | A sign-in older than `N` seconds is not used. `max_age=0` is `prompt=login`. |
| `prompt=consent` | The consent page is shown even when consent is remembered. |
| `prompt=none` | No page is ever rendered: the answer is a code or one of the errors below. |
| `prompt=none` with any other value | `invalid_request` (OIDC Core §3.1.2.1). |

**Errors.** Once `redirect_uri` is confirmed registered, errors are returned to it as `error`, `error_description` and `state`; the errors in the table below also carry `iss` (RFC 9207). Before that they are a `400` JSON body.

| `error` | When |
|---------|------|
| `login_required` | `prompt=none` and no usable sign-in; or the browser returned from the login page still without a sign-in made for this request. |
| `consent_required` | `prompt=none` and the person has not allowed this client the requested scopes (always, for a client that is not operator-declared). |
| `interaction_required` | `prompt=none`, consent is remembered, and the client's `redirect_uri` is native with `silent_native_clients` off. |
| `access_denied` | The person chose Deny. |

`account_selection_required` is defined and not emitted: one browser holds one session.

**`POST /api/v1/core/oauth/authorize`** accepts the form of a page this endpoint rendered: the request's parameters, `user_consent` (`allow` or `deny`) and, for Allow, `consent_token`. The `Origin` header must be this server's own origin; any other, or none, answers `403`. Allow also requires the same browser session that the consent page was rendered for and a `consent_token` that matches the person, session, client, `redirect_uri`, scope, `state`, `code_challenge` and `resource` and has not expired (600 seconds at most, and never past the request's `max_age`); a missing session answers `403` and a token that does not match `400`, in both cases with no redirect, no code and no stored consent. Deny answers `access_denied` on the registered `redirect_uri`. No password is accepted.

### Well-known documents

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/.well-known/openid-configuration` | Public | OIDC discovery. |
| GET | `/.well-known/oauth-authorization-server` | Public | OAuth AS metadata. |
| GET | `/.well-known/oauth-protected-resource` | Public | Protected-resource metadata. |
| GET | `/.well-known/oauth-protected-resource/{path}` | Public | Per-resource protected-resource metadata. |
| GET | `/.well-known/jwks.json` | Public | JSON Web Key Set for the JWT plane. |
| GET | `/.well-known/agent-card.json` | Public | Default A2A agent card. |
| GET | `/.well-known/agent-cards` | Public | List A2A agent cards. |
| GET | `/.well-known/agent-cards/{agent_name}` | Public | A2A agent card for a named agent. |

```bash
curl http://127.0.0.1:8080/.well-known/openid-configuration
```

The OIDC and OAuth authorization-server documents list `prompt_values_supported` (`none`, `login`, `consent`, `select_account`), `authorization_response_iss_parameter_supported: true`, and the UI-session capability (`ui_session_supported`, `ui_session`).

## Core: contexts, tasks, artifacts, users

### Contexts — base `/api/v1/core/contexts` (User)

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/api/v1/core/contexts` | List contexts with stats. |
| POST | `/api/v1/core/contexts` | Create a context. |
| GET | `/api/v1/core/contexts/{id}` | Get a context. |
| PUT | `/api/v1/core/contexts/{id}` | Update a context. |
| DELETE | `/api/v1/core/contexts/{id}` | Delete a context. |
| GET | `/api/v1/core/contexts/{context_id}/tasks` | List tasks in a context. |
| GET | `/api/v1/core/contexts/{context_id}/artifacts` | List artifacts in a context. |
| POST | `/api/v1/core/contexts/{context_id}/notifications` | Post a context notification. |
| POST | `/api/v1/core/contexts/{context_id}/events` | Forward an event into a context. |

### Tasks — base `/api/v1/core/tasks` (User)

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/api/v1/core/tasks` | List the caller's tasks. |
| GET | `/api/v1/core/tasks/{task_id}` | Get a task. |
| DELETE | `/api/v1/core/tasks/{task_id}` | Delete a task. |
| GET | `/api/v1/core/tasks/{task_id}/messages` | List messages for a task. |
| GET | `/api/v1/core/tasks/{task_id}/artifacts` | List artifacts produced by a task. |

### Artifacts — base `/api/v1/core/artifacts` (User)

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/api/v1/core/artifacts` | List the caller's artifacts. |
| GET | `/api/v1/core/artifacts/{artifact_id}` | Get an artifact. |
| GET | `/api/v1/core/artifacts/{artifact_id}/ui` | Get an artifact's rendered UI resource. |

### Users — base `/api/v1/core/users` (User)

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/api/v1/core/users/me/approval-default` | Read the caller's approval default: `{"approval_default": "follow_rules"}` (also when none is stored) or `"ask_every_time"`. |
| PUT | `/api/v1/core/users/me/approval-default` | Set the caller's approval default; the body is the same shape and the answer is the stored value. Any other key or value answers 400. Under `ask_every_time` a tool call the rules allow is held for the caller; calls the rules ask about or deny are unchanged. |
| GET | `/api/v1/core/users/me/devices` | List the caller's active enrolled devices (id, label, enrolment time). |
| DELETE | `/api/v1/core/users/me/devices/{id}` | Revoke one of the caller's devices; another person's or an unknown id answers 404. |
| GET | `/api/v1/core/users/me/sessions` | List the caller's live sessions (id, start, last activity, expiry, user agent, `current`). |
| POST | `/api/v1/core/users/me/sessions/revoke_all` | Revoke all of the caller's sessions. |
| DELETE | `/api/v1/core/users/me/sessions/{id}` | End one of the caller's sessions, the current one included; another person's or an unknown id answers 404. |

### Context webhooks — base `/api/v1/webhook` (Authenticated)

| Method | Path | Purpose |
|--------|------|---------|
| POST | `/api/v1/webhook/broadcast` | Broadcast a context event. |
| POST | `/api/v1/webhook/agui` | Broadcast an AG-UI event. |
| POST | `/api/v1/webhook/a2a` | Broadcast an A2A event. |

```bash
curl -H "Authorization: Bearer $TOKEN" \
  http://127.0.0.1:8080/api/v1/core/contexts
```

## Agents (A2A)

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/api/v1/agents/registry` | Public | List registered agents and their cards. |
| * | `/api/v1/agents/{service_name}` | Authenticated | Proxy a request to a named agent (A2A JSON-RPC). |
| * | `/api/v1/agents/{service_name}/{path}` | Authenticated | Proxy to a sub-path of a named agent. |

The proxy routes accept any HTTP method (`crates/entry/api/src/routes/proxy/agents.rs`).

Agents speak the A2A 1.0.1 JSON-RPC binding. Every JSON-RPC request must carry `A2A-Version: 1.0`, as a header or as the `?A2A-Version=1.0` query parameter. A missing or unsupported version returns HTTP 400 with `-32009 VersionNotSupportedError`. Agent-card GETs need no version.

| Method | Params | Result |
|--------|--------|--------|
| `SendMessage` | `message`, optional `configuration` (`returnImmediately`), optional `tenant` | `{"task": …}` or `{"message": …}` |
| `SendStreamingMessage` | as `SendMessage` | SSE stream of `StreamResponse` frames |
| `GetTask` | `id`, optional `historyLength` | `Task` |
| `CancelTask` | `id` | `Task` |
| `SubscribeToTask` | `id` | SSE stream of `StreamResponse` frames |
| `ListTasks` | optional `contextId`, `status`, `pageSize` (1 to 100, default 50), `pageToken`, `historyLength`, `includeArtifacts` | `tasks`, `nextPageToken` (empty on the last page), `pageSize` |

`ListTasks` returns only the caller's own tasks. Push-notification methods return `-32601`. Each stream frame carries the request `id` and exactly one of `task`, `message`, `statusUpdate` or `artifactUpdate`; the stream closing is the terminal signal. Error `data` is an array of `google.rpc.ErrorInfo` objects with `@type`, `reason` (for example `TASK_NOT_FOUND`), `domain: a2a-protocol.org` and `metadata`.

```bash
curl http://127.0.0.1:8080/api/v1/agents/registry
```

## MCP

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/api/v1/mcp/registry` | Public | List registered MCP servers. |
| GET | `/api/v1/mcp/executions/{id}` | Restricted | Fetch a recorded tool execution. |
| GET | `/api/v1/mcp/{service_name}/mcp/.well-known/oauth-protected-resource` | Restricted | Per-server protected-resource metadata. |
| GET | `/api/v1/mcp/{service_name}/mcp/.well-known/oauth-authorization-server` | Restricted | Per-server AS metadata. |
| * | `/api/v1/mcp/{service_name}/{path}` | Restricted | Proxy to a named MCP server. The streamable-http transport endpoint is `/api/v1/mcp/{server}/mcp`. |

Execution lookups require an authenticated caller. The proxy routes verify the caller in the handler, which answers an unauthenticated call with `401` and a `WWW-Authenticate` challenge naming the protected-resource metadata (RFC 9728). MCP protocol version 1.6.

The registry route is declared by the `mcp-http` extension (`systemprompt-mcp-entry`), which holds `/api/v1/mcp/registry` and no other path under `/api/v1/mcp`; the executions and proxy routes are the server's own. A profile that disables `mcp-http` does not mount the registry, and the path answers 404. Disabling `mcp` while `mcp-http` stays enabled is refused at boot.

```bash
curl http://127.0.0.1:8080/api/v1/mcp/registry
```

## Streaming (Server-Sent Events)

Base `/api/v1/stream` (User). Each route opens an SSE stream with keep-alive; per-user connection caps apply and a saturated cap returns `429 Too Many Requests`.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/api/v1/stream/contexts` | Stream context-state updates. |
| GET | `/api/v1/stream/agui` | Stream AG-UI events. |
| GET | `/api/v1/stream/a2a` | Stream A2A events. |

```bash
curl -N -H "Authorization: Bearer $TOKEN" \
  http://127.0.0.1:8080/api/v1/stream/contexts
```

## Gateway (provider-facing)

Base `/v1` (`crates/entry/api/src/routes/gateway/mod.rs`). The gateway mounts only when analytics and user providers are available. Authentication is resolved per request by the gateway handlers (bearer JWT, API key, bridge PAT or session exchange). The token of an anonymous web session is refused with `401` unless `security.anonymous_access.gateway` is `true`. The whole group is rate-limited by `rate_limits.gateway_per_second`.

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/v1/` | Gateway root descriptor. |
| GET | `/v1/models` | List available models. Open to a caller with no credential unless `security.anonymous_access.model_catalog` is `false`. |
| POST | `/v1/messages` | Anthropic Messages-shaped inbound request. |
| POST | `/v1/responses` | OpenAI Responses-shaped inbound request. |
| POST | `/v1/otel` | OTLP telemetry ingest (requires a gateway credential and `x-session-id`). |
| POST | `/v1/otel/{rest}` | OTLP telemetry ingest (sub-path; same credential rule). |
| POST | `/v1/auth/bridge/pat` | Exchange a personal access token. |
| POST | `/v1/auth/bridge/session` | Exchange a session credential. |
| POST | `/v1/auth/bridge/session-pat` | Redeem a device-link exchange code for the device's key. The key expires at `security.api_keys.max_lifetime_days`, or after 90 days when that is unset. |
| POST | `/v1/auth/bridge/oauth-client` | Provision a bridge OAuth client. |
| GET | `/v1/auth/bridge/capabilities` | List supported bridge auth methods. |
| GET | `/v1/bridge/pubkey` | Server signing public key. |
| GET | `/v1/bridge/profile` | Bridge profile descriptor. |
| GET | `/v1/bridge/whoami` | Identify the authenticated bridge principal. |
| GET | `/v1/bridge/manifest` | Signed bridge manifest (agents, hooks, skills, enabled hosts, per-host model protocols and extensions). |
| POST | `/v1/bridge/profile/enabled_hosts` | Set per-host enable state. |
| GET | `/v1/bridge/profile/usage` | Profile usage report. |
| POST | `/v1/bridge/heartbeat` | Bridge heartbeat. |
| GET | `/v1/bridge/sessions/{context_id}/engine` | The engine changes of one of the calling device's own sessions, from the latest baseline on (device credential). |

A token from `/v1/auth/bridge/pat` is bound to the presented key's own gateway session (one per key), never to the caller's `x-session-id`. Revoking the key revokes that session in the same transaction, and every authenticated request checks the session, so the token stops working at once. A purpose-bound key keeps its session once it has ended; a person's key whose session has ended is bound to a fresh one on its next exchange. A key is never issued to an account holding the `anonymous` role (`403`).

The relay's phone sign-in routes under `/api/v1/relay/mobile/` (discovery, the consent page and its decision, and the token exchange) are public and limited by their own `relay_sign_in` budget, 2 requests per second per client address times `rate_limits.burst_multiplier`; the credentialed relay routes are limited at 50 per second.

```bash
curl http://127.0.0.1:8080/v1/models
```

### Gateway credential headers

A gateway request names its systemprompt credential (a personal access token or a JWT) in one of three headers:

| Header | Read when |
|--------|-----------|
| `x-systemprompt-authorization` | Always, when present. It is the request's identity and `Authorization` is not read as one. |
| `Authorization: Bearer <credential>` | `x-systemprompt-authorization` is absent. |
| `x-api-key` | Neither of the above is present. |

There is no fallback from a present `x-systemprompt-authorization`: an empty or invalid value answers `401` even when `Authorization` holds a valid credential. A leading `Bearer ` is accepted and optional in all three.

When a request carries `x-systemprompt-authorization`, its `Authorization: Bearer` value is the client's own upstream credential. It is used only on a hop whose catalog credential is `kind: caller` (see [configure-providers.md](../guides/configure-providers.md)), is sent to that upstream and nowhere else, and is never stored or logged. A `kind: caller` hop reached without it answers `401` with `authentication_error`. Such a model is served only to a request in the format of its endpoint's wire; another format answers `400` with `invalid_request_error` before the upstream is called. The request is sent once and unmodified, and the upstream's status, headers and body are returned as received, so a `429` carries the vendor's own `retry-after` and rate-limit headers. Content that a policy would sanitise or redact is denied with `400`.

### Scope attribution

Every `/v1/messages` and `/v1/responses` request is attributed to one value in each subject dimension the deployment registers (a `SubjectAttributeProvider`, for example `project` or `cost_centre`; core registers none). For each registered dimension the gateway takes, in order:

1. the `x-systemprompt-scope-<dimension>` header (for example `x-systemprompt-scope-project: apollo`). The value must be one the caller holds in that dimension;
2. the value the API key is bound to in that dimension, checked the same way;
3. the dimension's default for the caller (the provider's first value).

| Condition | Status |
|-----------|--------|
| A header names a dimension no provider registers, or is malformed (`[a-z][a-z0-9_]{0,63}`), empty or repeated | `400` |
| A header or key-bound value is one the caller does not hold (an unknown value is answered the same way) | `403` `not a member of <dimension> '<value>'` |
| A dimension listed in `gateway.require_scopes` resolves to nothing | `400` `scope_required: …` |

The resolved values are written to `ai_request_attributions` (`dimension`, `value`, `source` = `header` \| `api_key` \| `default`) beside the request row, which also records the authenticating `api_key_id`; rejected requests carry the attribution known when they were refused. `x-systemprompt-scope-*` headers are never forwarded to the provider.

### Quota exhaustion

Gateway policies (`services/gateway/policies.yaml`) declare `quota_windows`, each keyed by a `subject`: `user`, `api_key`, or any scope dimension (the window then counts the request's attributed value for that dimension). Admission reserves one request plus the request's estimated input tokens (body length / 4), output tokens (`max_tokens`, clamped to the model's ceiling) and cost (priced with the request's rate card); completion settles the window to the audited usage and a failed or abandoned request returns the reserved tokens and cost. Under `quota_mode: enforce` a breached window answers `429` before the provider is called:

```json
{
  "type": "error",
  "error": {
    "type": "rate_limit_error",
    "message": "cost ceiling exceeded for user window 60s (spent 1500/1000 microdollars)",
    "quota": {
      "window_seconds": 60,
      "subject": "user",
      "dimension": "cost_microdollars",
      "limit": 1000,
      "used": 1500,
      "resets_at": "2026-10-07T10:01:00Z",
      "retry_after_seconds": 37
    }
  }
}
```

`dimension` is one of `requests`, `input_tokens`, `output_tokens`, `cost_microdollars`; it, `limit` and `used` are `null` when the window could not be evaluated under `quota_fault_mode: closed`. The `Retry-After` header equals `retry_after_seconds`, the time until `resets_at`. Under `quota_mode: warn` the request proceeds and the breach is recorded as a `quota` governance decision. Every breach increments `systemprompt_quota_denials_total{subject_kind, dimension, mode}`.

A window is either `window_seconds` long, aligned to the Unix epoch, or a UTC calendar period declared with `calendar: day`, `calendar: week` (starting Monday) or `calendar: month`, in which case `window_seconds` is not read. A calendar window counts one bucket per period and resets at the next period boundary; its `quota.window_seconds` is the length of the current period (for example `2678400` in a 31-day month) and the message names it `calendar-month`:

```yaml
quota_windows:
  - subject: user
    calendar: month
    max_cost_microdollars: 50000000
```

Policies may also declare `rate_windows`, request-rate throttles counted across every replica: `{window_seconds, subject, max_requests}` with `subject` set to `user` or `api_key`. A request past `max_requests` in the current fixed window answers `429` (`rate_limit_error`) with `Retry-After` set to the end of the window, under `quota_mode: warn` as well as `enforce`. An `api_key` window applies only to requests authenticated with a key. If the counter cannot be updated, `quota_fault_mode: closed` answers `503` and `open` admits the request. A request the quota windows then refuse under `enforce` (or whose quota check fails) has its rate-window charge refunded, so only requests that reach the upstream spend request-rate budget; a request refused by the rate window itself still counts.

### API key limits and scope bindings

`POST /api/v1/admin/api-keys` accepts, beside `name`, `target_user_id` and `expires_at`:

| Field | Type | Effect |
|-------|------|--------|
| `model_allowlist` | string[] | Requests for any other model answer `403` before routing. Omit for no restriction; an empty list is refused. |
| `budget_microdollars` | integer | Spend ceiling for the key over `request_window_seconds`. |
| `max_requests` | integer | Request ceiling for the key over `request_window_seconds`. |
| `request_window_seconds` | integer | Required (positive) when either ceiling is set. |
| `scopes` | `[{dimension, value}]` | One bound value per scope dimension; each must be a value the key's owner holds (`403` otherwise, `400` for an unregistered dimension). |
| `purpose` | string | The caller purpose a credential broker checks (`farm:<id>`, `workflow:<id>:write`). See below. |

The ceilings run as a quota window with `subject: api_key`, so they reserve, settle and answer `429` exactly as policy windows do. `GET /api/v1/admin/api-keys` returns the same fields.

The calling user is recorded as the key's issuer (`issued_by`, returned on issue and in the listing). A `purpose` is bound only when every condition holds; otherwise the request is refused and no key is created:

| Refusal | Status |
|---------|--------|
| The caller is not an administrator | `403` |
| The purpose matches no pattern in the profile's `security.api_keys.issuable_purposes` (empty by default, which admits none; `*` stands for one segment) | `400` |
| The calling administrator is not a known user, so no issuer can be recorded | `400` |
| `target_user_id` is not a service account | `400` |
| `target_user_id` does not exist | `404` |

The bridge exchange copies a key's purpose into the JWT it mints. `systemprompt admin users api-key issue --purpose` applies the same rule, with the system admin as issuer.

## Webhooks

See [Context webhooks](#context-webhooks--base-apiv1webhook-authenticated) above. Base `/api/v1/webhook`, authenticated, with `/broadcast`, `/agui`, and `/a2a`.

## Documents

The shared document store ([documents.md](../documents.md)). Mounted only while `files.documents.enabled` is on; otherwise every path answers `404`. All routes are user-authenticated. Bodies are bounded by `files.documents.maxUploadBytes` plus 64 KiB on this router, not the global 2 MiB limit.

| Method | Path | Purpose |
|--------|------|---------|
| GET, POST | `/api/v1/documents` | List by `scope` (`folder`, `shared`, `mine`, `recent`), `folder`, `query`, `sort` (`name`, `updated`, `recent`) and cursor; create from a template (JSON) or import (multipart). |
| GET, HEAD, PATCH, DELETE | `/api/v1/documents/{id}` | Metadata (`ETag` is the quoted head revision id, its content hash in `x-document-content-sha256`); rename or move (`folder_id: null` moves to the root); trash (owner only). |
| POST | `/api/v1/documents/{id}/untrash`, `/copy` | Bring back from the trash (owner); copy into a new document owned by the caller. |
| GET, HEAD, PUT | `/api/v1/documents/{id}/content` | Download with `Range` and conditional headers, at `?revision=` (`ETag` is the quoted revision id, the content hash is in `x-document-content-sha256`); `?format=pdf` serves the revision rendered as `application/pdf` (whole body, the rendering's hash as `ETag`, `.pdf` file name); `?access_token=` from `documents_export` opens it without a session. `PUT` replaces the bytes with `If-Match: "<revision_id>"` (any other form is `400` `invalid_if_match`) and optional `?op_id=`; a stale base merges or answers `409`. |
| POST | `/api/v1/documents/{id}/edits` | Structured edit operations with optional `base_revision`, `op_id`, `answering`, `allow_detach` and `mode` (`land`, `propose`); a proposal answers `201`. |
| GET | `/api/v1/documents/{id}/read` | The `documents_read` views: `view=outline`, `text`, `range`, `cells`, `changes`, `node`, `search`, `meta`; `revision_id`, `verbose`. |
| GET | `/api/v1/documents/{id}/revisions`, `/projection`, `/preview` | History; node projection; sanitised sandboxed HTML preview. |
| GET, HEAD | `/api/v1/documents/{id}/rendered` | An HTML document's stored bytes at `?revision=`, inline as `text/html` under a `sandbox` CSP without `allow-same-origin`, never cached and frameable only by the app; scripts and loads from listed `https` origins happen only as `files.documents.renderedHtml` allows, under its `agentAuthored` tier for a document with agent content. Any other format is refused as `unsupported_op`. |
| GET, POST | `/api/v1/documents/{id}/comments` | Comment threads; `POST .../comments/{comment_id}/resolve` resolves one. |
| GET | `/api/v1/documents/{id}/proposals`, `/proposals/{pid}` | Proposals (`?status=`); one proposal with its changed lines. |
| POST | `/api/v1/documents/{id}/proposals/{pid}/accept`, `/reject` | Review with an optional `note`; `self_review` for one's own. |
| GET, POST, DELETE | `/api/v1/documents/{id}/grants` | Grants; `POST` takes `subject_kind`, `subject_value`, `level`, `valid_until?`, `message?`. |
| GET | `/api/v1/documents/{id}/access` | Owner, grants, inherited grants, the caller's level, open access requests (holders of `share`); `?history=true` adds the grant audit log. |
| POST | `/api/v1/documents/{id}/transfer` | Transfer ownership to an active user (owner only). |
| DELETE | `/api/v1/documents/{id}/grants/all` | Revoke every grant (owner only). |
| POST | `/api/v1/documents/{id}/access-requests` | `{level, message?}`; needs `files.documents.accessRequests`. |
| POST | `/api/v1/documents/{id}/access-requests/{rid}/grant`, `/decline` | Answer a request (holders of `share`). |
| GET | `/api/v1/documents/subject-kinds`, `/subjects` | Accepted grant subject kinds; subject search by `kind`, `q`, `limit` (max 20). |
| PUT, GET | `/api/v1/documents/{id}/presence` | Presence beacon; who is present. |
| POST, DELETE | `/api/v1/documents/{id}/lock` | Lease lock. |
| GET | `/api/v1/documents/{id}/live` | Document-scoped SSE channel (`Last-Event-ID` or `?last_event_id=` resumes). |
| POST | `/api/v1/documents/{id}/collab/awareness` | Publish an awareness state. |
| POST | `/api/v1/documents/{id}/collab/join`, `/updates`, `/leave`, `/cursor` | Live co-editing session routes (`files-collab` feature; `503 collab_engine_unavailable` without an engine). |
| GET, POST | `/api/v1/document-folders` | List; create. |
| PATCH, DELETE | `/api/v1/document-folders/{id}` | Rename, move, set `agent_edit_policy`; delete (`?recursive=true`). |
| GET, POST, DELETE | `/api/v1/document-folders/{id}/grants` | Folder grants. |
| GET | `/api/v1/document-folders/{id}/access` | Folder access read-back (`?history=true`). |
| GET | `/v1/bridge/drive/manifest`, `/changes?since=`, `/blob/{sha256}`, `/proposals` | Bridge Drive feed (device bearer). |
| POST, PUT | `/v1/bridge/drive/commit`, `/presence` | Bridge Drive commit (multipart, `If-Match`) and presence. |

A refused document request answers the common error envelope with `error_key` set to one of the 23 refusal codes shared with the MCP tools and the refusal's typed detail (head and base revisions, node, hash, current text, accepted kinds, owner, existing level, comments, `trashed`, `can_request`) under a `detail` object. Statuses: `409` for `stale_base`, `guard_mismatch`, `anchors_affected`, `proposal_conflict`, `proposal_closed`, `folder_not_empty`, `op_id_mismatch`, `access_request_open`, `access_request_closed`, `name_taken` and `not_found` for a node id; `403` for `forbidden` and `self_review`; `404` for `not_found` and `trashed`; `413` for `too_large`; `422` for `integrity_mismatch` and `template_failed`; `423` for `locked`; `400` for `invalid_params`, `unsupported_op`, `unsupported_format`, `unknown_subject` and `access_request_not_needed`. A server-side failure answers `500` with a fixed message and its cause logged. The code table is in [documents.md § Refusals](../documents.md#mcp-tools).

## Other mounted areas

These areas are mounted by `mount_content_and_misc` (`crates/entry/api/src/services/server/routes/protocol/content.rs`), except the content routes, which the `content-http` extension (`systemprompt-content-entry`) declares in the same role group, and the marketplace routes, which the `marketplace-http` extension (`systemprompt-marketplace-entry`) declares there. A profile that disables `content-http` mounts none of the content routes, and one that disables `marketplace-http` mounts none of the marketplace routes; those paths answer 404.

| Base path | Auth | Purpose |
|-----------|------|---------|
| `/api/v1/content` | Public | Published content by source and slug (JSON, or Markdown through content negotiation) and search (`POST /query`). |
| `/api/v1/content/links/generate` | User | Trackable-link generation. |
| `/api/v1/content/links`, `/links/journey`, `/links/{link_id}/clicks`, `/links/{link_id}/performance`, `/links/campaigns/{campaign_id}/performance` | Admin | Link listings and link analytics; a signed-in non-admin is refused with `403`. |
| `/r/{short_code}` | Public | Short-link redirect; a click is recorded for every session that is not a detected bot. |
| `/api/v1/documents`, `/api/v1/document-folders`, `/v1/bridge/drive` | User; device | The document store, listed under [Documents](#documents) above. |
| `/api/v1/sync` | Restricted (Service) | Cloud sync of files. |
| `/api/v1/marketplace` | Public | Marketplace catalog (`/marketplace.json`, `/marketplaces`, `/marketplaces/{id}`, `/marketplaces/{id}/manifest.yaml`) and plugin files (`/plugins/{plugin_id}/{*path}`), rate-limited under the `content` budget. |
| `/api/v1/admin` | Admin | Admin operations (logs, users, CLI relay, keys). |
| `/auth/link-passkey` | Public | Passkey-linking page. |

The analytics routes are declared by the `analytics-http` extension (`systemprompt-analytics-entry`, feature `http`) and mounted in the same content-and-misc role group, under the `content` rate-limit budget. A profile that disables `analytics-http` serves neither (404); request recording and the analytics jobs keep running, because they belong to the `analytics` extension, which cannot be disabled.

| Base path | Auth | Purpose |
|-----------|------|---------|
| `/api/v1/analytics` | Admin | Analytics events (`POST /events`, `POST /events/batch`) and the live event stream (`GET /stream`). |
| `/track/engagement` | Public | Engagement tracking ingest (`POST /track/engagement`, `POST /track/engagement/batch`). |
