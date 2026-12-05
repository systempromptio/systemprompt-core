# Authentication and authorization

How systemprompt-core establishes who a caller is (authentication), how it decides what they may do (authorization), and the design choices that make both fail closed.

The platform separates two concerns. Authentication proves identity and is carried by a JWT minted through an OAuth2/OIDC or WebAuthn flow. Authorization is a separate, fail-closed decision made by an authorization hook on every governed request. A valid token is necessary but not sufficient: the hook can still deny.

## Token issuance: OAuth2/OIDC and WebAuthn

Identity is established through standard OAuth 2.x / OIDC flows served under `/api/v1/core/oauth` (with `authorize`, `token`, `callback`, `consent`, `register`, and `clients` sub-routes), advertised through the usual discovery documents (`/.well-known/openid-configuration`, `oauth-authorization-server`, `oauth-protected-resource`, `jwks.json`). WebAuthn completes through `/api/v1/core/oauth/webauthn/complete`.

The authorization-code flow is hardened against code interception and replay:

- **PKCE with S256.** The stored code challenge is verified at token exchange using a constant-time comparison (`subtle::ConstantTimeEq`).
- **Single-use codes.** A code is consumed on first use; replay of an already-used code actively revokes the entire refresh-token family it belongs to.
- **At-rest hardening.** Authorization codes and refresh-token identifiers are HMAC-SHA-256 peppered before storage, so a database snapshot yields opaque digests rather than usable secrets.
- **Exact-match redirect URIs.** Redirect URIs are checked against an exact-match allowlist.

PKCE is required for the authorization-code flow. Authorization rejects a missing challenge and accepts only S256.

## Dynamic client registration

Remote MCP clients register themselves on first connect through RFC 7591 (`POST /api/v1/core/oauth/register`). Registration is closed by default: `security.allow_dynamic_client_registration: true` opens the endpoint for deployments whose MCP clients register themselves. While it is closed the endpoint answers 403 and discovery omits `registration_endpoint`, so clients must be pre-provisioned.

A self-registered client is bounded at registration time:

- **Redirect URIs** must be `https://`, or `http://` to a loopback address (`127.0.0.1`, `[::1]`, `localhost`, any port); a `native` client may also register a private-use scheme. Fragments and script-capable schemes are refused.
- **Scopes** are limited to the self-registrable set; `admin` is granted only through the administrative client API.
- **Client secrets** are issued only to confidential clients; a `none` (PKCE-only) client receives no secret.
- **Registration access token** (RFC 7592) is the only credential for reading, updating or deleting the registration; it is stored hashed.

Consent is explicit: after the passkey ceremony the user sees the registered client name, its website and the redirect destination, and must click **Authorize**. The code is minted only after the client, redirect URI, scope and PKCE challenge are re-checked against the registration.

## JWT validation

Every request JWT is validated by `JwtRequestAuthenticator` (`crates/infra/security/src/request_auth/authenticator.rs`), the one implementation of `RequestAuthenticator`, over the decoders in `crates/infra/security/src/jwt/`. After the token checks it confirms the user row and the session row exist and that the token's `jti` is not revoked. The token validation is deliberately narrow:

| Check | Behaviour | Source |
|-------|-----------|--------|
| Algorithm | **Bound to the key.** Each key in the verification keyring is bound to one algorithm when the keyring is built, from its own type (RS256 for an RSA key, EdDSA for an Ed25519 key). The header `alg` must equal the algorithm of the key its `kid` resolves to; any other value — `none`, HMAC, or the other asymmetric algorithm — is rejected before verification. The header never selects the key or the algorithm. | `crates/infra/security/src/jwt/validate.rs` |
| Key identifier | `kid` is required; the matching decoding key is resolved by `kid`. A missing or unknown `kid` is rejected. | `crates/infra/security/src/jwt/validate.rs` |
| Time claims | `exp` and `nbf` are validated with a pinned 30-second leeway (set explicitly in code rather than inherited from the library default). | `crates/infra/security/src/jwt/validate.rs` |
| Delegation chain | The `act` (actor) delegation chain depth is capped at `MAX_ACT_CHAIN_DEPTH`; a token whose chain exceeds the maximum is rejected. | `crates/infra/security/src/jwt/validate.rs` |
| User type | The principal's `user_type` is re-derived from the permission set and a disagreeing claim is rejected, catching forged or mis-minted tokens that signature checks alone would pass. | `crates/infra/security/src/jwt/decode.rs` |
| Revocation | A JTI revocation check runs on each request, as the last step of the authenticator, over a cache and then the database. It fails closed: a token without a `jti`, or a lookup error, is refused rather than admitted. | `crates/domain/oauth/src/repository/revocations.rs` |

First-party token verification uses one shared decoder, `decode_first_party_claims`. New installs and every key rotation generate an Ed25519 key, so their tokens are EdDSA; an install holding an RSA key keeps signing RS256 until it rotates. Dependency advisory exceptions and their recorded rationale are maintained in `deny.toml`.

### Audience policies

The `aud` claim is validated on every first-party token, and validation is not optional: `decode_first_party_claims` applies the policy's audience list unconditionally (`crates/infra/security/src/jwt/validate.rs:119`) and rejects any policy that declares no audiences at all with `EmptyAudiencePolicy` (`crates/infra/security/src/jwt/validate.rs:105`). An "accept any audience" configuration therefore cannot be expressed. Surfaces are isolated by typed `JwtAudience` values — the hook-token path pins `aud=hook` (`crates/infra/security/src/auth/hook_token.rs:79`), and the MCP path additionally performs a per-server audience check (`crates/app/mcp-host/src/serving/middleware/rbac.rs`). Acceptance depends on the audience set selected by the receiving surface.

The session-context decoder accepts the `JwtAudience::FIRST_PARTY` set (`web`, `api`, `a2a`, `mcp`). Narrower surfaces apply their own policies and resource checks; membership in the first-party set does not by itself isolate those surfaces from one another.

## Scopes and RBAC

Permissions travel in the token's `scope`/permission set and map to a user type. The principal types are `Admin`, `User`, `A2a`, `Mcp`, `Service`, and `Anon` (with an `Unknown` fallback). The user type is derived from permissions at validation time rather than trusted from the claim, so a permission set that includes the admin permission yields an `Admin` principal regardless of what the token asserts.

Audit attribution separates the accountable user from `ActorKind`, including system, job, MCP and agent operations. These actor categories do not add authorization tiers. See `crates/shared/identifiers/src/actor.rs`.

An administrator is proved, not asserted. `JwtRequestAuthenticator` attaches an `AdminPrincipal` to the request context only after the token, the user row, the session row and the revocation check have passed and the reconciled user type is Admin; a context built by hand carries none. An admin handler reads it with `AdminPrincipal::of`. Every estate-wide read of users or files (the user list, search and counts, the file listing and statistics) takes an `AdminAuthority` as its first argument, built from an administrator's `AdminPrincipal`, from an operator CLI command, or from a scheduled job that acts as the system (`crates/infra/security/src/authz/`).

## The authorization hook

Authentication answers "who"; the authorization hook answers "may they". It is constructed once at startup by `build_authz_hook` (`crates/infra/governance/src/authz/runtime.rs:36`) from the profile's `governance.authz` block, and the resulting `Arc<dyn AuthzDecisionHook>` is stored on the `AppContext` and threaded to every consumer. It is fail-closed by construction.

```
governance.authz.hook.mode
   │
   ├─ webhook       → WebhookHook   (url must pass the SSRF guard at boot;
   │                                 a non-2xx, transport error, or decode
   │                                 failure at decision time → DENY)
   │
   ├─ disabled      → DenyAllHook   (every request denied)
   │
   ├─ (block absent)→ DenyAllHook   (every request denied)
   │
   └─ unrestricted  → AllowAllHook  (every request allowed) — ONLY if
                                     `acknowledgement` exactly equals the
                                     required string, else bootstrap fails
```

Three properties make this trustworthy:

1. **Absent or `disabled` config denies everything.** A missing `governance.authz` block does not open the gate; it closes it.
2. **Webhook faults deny.** In `webhook` mode the decision is delegated to an external endpoint. Any fault — non-2xx, transport error, malformed response — results in a denial, not an allow.
3. **The escape hatch is gated.** `unrestricted` (allow-all) mode requires an exact acknowledgement string in the profile; without it, bootstrap fails. An error-level warning is always logged. Refusing this mode in production is the operator's responsibility.

The webhook URL is validated by the shared outbound-URL guard (`validate_outbound_url`) at bootstrap, so a hook pointing at loopback over `http`, at `169.254.169.254`, or into an RFC1918 range fails to start — the same guard that closes SSRF on the outbound webhook delivery path.

Every decision is written to the `governance_decisions` audit table when a database pool is available; the hook is built after the pool exists precisely so its audit sink can persist.

## See also

- [The threat model](../security/threat-model.md) and [compliance control matrix](../security/compliance-control-matrix.md) for the full security treatment.
- [a2a-protocol.md](a2a-protocol.md) and [mcp.md](mcp.md) for the surfaces these tokens authenticate against.
- [The configuration guide](../guides/configure.md) for the `governance.authz` profile block.
