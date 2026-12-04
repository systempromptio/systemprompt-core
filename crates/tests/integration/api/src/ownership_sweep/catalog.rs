use super::table::{Row, free};

const PUBLIC: &str =
    "unauthenticated public metadata (health, discovery, well-known, JWKS); no per-user resource";
const ADMIN: &str =
    "admin-only operator surface, authorised by role rather than by resource ownership";
const OAUTH: &str = "OAuth/WebAuthn/SSO protocol endpoint; the presented credential or flow state is the subject, no stored user resource is addressed by id";
const REGISTER: &str = "RFC 7592 client configuration, authorised by the client's registration access token rather than a user";
const INFERENCE: &str =
    "AI gateway call acting on the caller's own request; no stored resource is addressed";
const BRIDGE_SELF: &str = "bridge self-service route acting only on the authenticated caller's own profile, device or session; no foreign id is addressable";
const ENTITLED: &str = "serves a marketplace plugin file to the authenticated bridge caller after resolving that caller's own plugin entitlement; the path names a catalog plugin, not another user's resource";
const CALLER: &str = "acts only on the authenticated caller's own identity or sessions; the path carries no resource id";
const WEBHOOK: &str =
    "inbound platform webhook authenticated by the platform's signature, not by a user";
const CONTENT: &str =
    "published content and link redirects/analytics, readable by design and not owned by a user";
const PUBLIC_LINK: &str = "anonymous open of a public link or invite link; the unguessable token is the credential, no session is read and no resource is addressed by id";
const INVITE_CLAIM: &str = "invite claim by the caller's own verified email; the token names the invite, and any mismatch answers the same not_found as an unknown token";
const MCP_HOP: &str = "session-less MCP-server call authenticated by the proxy hop token; the subject comes from the token and its ownership of the target is re-checked before signing (internal_links tests)";
const CATALOG: &str = "org-wide catalog (marketplace, registry, schema, subject directory) identical for every caller";
const PROXY: &str = "service proxy authorised per service by the proxy access check; owned resources behind it are probed on their own routes";
const INGEST: &str =
    "write-only ingest of the caller's own analytics or telemetry; nothing is addressed by id";
const STREAM: &str =
    "server-sent event stream filtered to the caller's own events by the event router";
const SERVICE: &str = "service-to-service sync restricted to the Service user type";
const GOVERN: &str =
    "brain governance queue authorised by the steward role, not by resource ownership";
const BRAIN_DECLARED: &str = "the brain's declared kinds or topics, read from the store-wide declarations and identical for every caller; no fact is read";
const BRAIN_OVERVIEW: &str = "the caller's brain overview: a non-admin sees the health of only the kinds they can see at least one fact of, their own personal-fact count and their own recall totals; no resource is addressed by id";
const BRAIN_VISIBLE: &str = "a brain read over facts filtered by the caller's per-fact visibility (retain_visible with the caller's held audiences); no resource is addressed by id";
const BRAIN_GRAPH: &str = "the subject graph built only from facts the caller may see; a fact outside the caller's scope is left out, proven in systemprompt-brain-integration-tests routes_views::the_graph_leaves_out_facts_outside_the_callers_scope";
const BRAIN_RECALLS: &str = "a caller lists only their own recall receipts and only an admin lists every principal's; another user's recall is not listed and reads as not found, proven in systemprompt-brain-integration-tests routes_views::another_users_recall_reads_as_not_found and routes_views::a_non_admin_cannot_list_every_principals_recalls";
const PUBLISH: &str =
    "stream publish is admitted by the stream's declared publishers, not by ownership";
const ABSENT_MEMBER: &str = "answers 404 for the reserved path of a member that is not admitted; it serves and reads nothing";
const BROADCAST: &str =
    "broadcasts only into the caller's own event stream; the body's user_id must equal the caller";
const CONSUMER: &str =
    "managed-consumer device protocol authenticated by the device enrollment credential";
const TOKEN: &str = "issues a Drive sync token for the calling device user only";
const STATIC: &str = "static site and prerendered page serving; no per-user resource";
const MODES: &str = "reports the execution modes this node can start for the calling surface; it names no session and reads no stored user resource";
const AGENT_PROCESS: &str = "the hosted agent process's A2A message endpoint, reached through the authorised agent proxy and checked by the agent's own OAuth middleware; it addresses no stored resource by id";

const RELAY_CREDENTIAL: &str = "relay route handler-verified by its relay credential (the person token, a device or mobile credential, the relay-mobile token or a pairing token); it reads and changes only the verified person's own devices and pairings, and another person's revocation is refused in systemprompt-relay-entry-tests";
const RELAY_SIGN_IN: &str = "the phone's relay sign-in step (discovery, the consent page and decision behind the instance's browser sign-in, the one-time code exchange with its PKCE verifier); the flow state is the subject, no stored resource is addressed by id";

#[rustfmt::skip]
pub(super) const NOT_USER_OWNED: &[Row] = &[
    free("agent-runs/http/sessions/mod.rs::remote_routes", "GET", r#""/modes""#, MODES),
    free("files/http/documents/public_link.rs::router", "GET", r#""/{token}""#, PUBLIC_LINK),
    free("files/http/documents/public_link.rs::router", "POST", r#""/{token}""#, PUBLIC_LINK),
    free("routes/admin/cli.rs::router_with_binary", "POST", r#""/""#, ADMIN),
    free("identity/http/admin_keys.rs::router", "DELETE", r#""/{key_id}""#, ADMIN),
    free("identity/http/admin_keys.rs::router", "GET", r#""/""#, ADMIN),
    free("identity/http/admin_keys.rs::router", "POST", r#""/""#, ADMIN),
    free("routes/admin/services/mod.rs::router", "GET", r#""/status""#, ADMIN),
    free("routes/admin/services/mod.rs::router", "POST", r#""/refresh""#, ADMIN),
    free("agent/http/webhook/mod.rs::router", "POST", r#""/a2a""#, BROADCAST),
    free("agent/http/webhook/mod.rs::router", "POST", r#""/agui""#, BROADCAST),
    free("agent/http/mod.rs::registry_routes", "GET", r#""/""#, CATALOG),
    free("services/server/routes/protocol/agent.rs::mount_agent", "ANY", r#""/""#, ABSENT_MEMBER),
    free("brain/http/mount.rs::admin_routes", "POST", r#""/simulate""#, ADMIN),
    free("brain/http/mount.rs::user_routes", "GET", r#""/proposals""#, GOVERN),
    free("brain/http/mount.rs::user_routes", "GET", r#""/overview""#, BRAIN_OVERVIEW),
    free("brain/http/mount.rs::user_routes", "GET", r#""/kinds""#, BRAIN_DECLARED),
    free("brain/http/mount.rs::user_routes", "GET", r#""/topics""#, BRAIN_DECLARED),
    free("brain/http/mount.rs::user_routes", "GET", r#""/search""#, BRAIN_VISIBLE),
    free("brain/http/mount.rs::user_routes", "GET", r#""/disputes""#, BRAIN_VISIBLE),
    free("brain/http/mount.rs::user_routes", "GET", r#""/graph""#, BRAIN_GRAPH),
    free("brain/http/mount.rs::user_routes", "GET", r#""/recalls""#, BRAIN_RECALLS),
    free("brain/http/mount.rs::user_routes", "GET", r#""/recalls/{id}""#, BRAIN_RECALLS),
    free("brain/http/mount.rs::user_routes", "POST", r#""/proposals/{id}/approve""#, GOVERN),
    free("brain/http/mount.rs::user_routes", "POST", r#""/proposals/{id}/reject""#, GOVERN),
    free("brain/http/mount.rs::user_routes", "POST", r#""/proposals/{id}/replay""#, GOVERN),
    free("content/http/mod.rs::authenticated_routes", "POST", r#""/links/generate""#, CONTENT),
    free("content/http/mod.rs::authenticated_routes", "GET", r#""/links""#, ADMIN),
    free("content/http/mod.rs::authenticated_routes", "GET", r#""/links/campaigns/{campaign_id}/performance""#, ADMIN),
    free("content/http/mod.rs::authenticated_routes", "GET", r#""/links/journey""#, ADMIN),
    free("content/http/mod.rs::authenticated_routes", "GET", r#""/links/{link_id}/clicks""#, ADMIN),
    free("content/http/mod.rs::authenticated_routes", "GET", r#""/links/{link_id}/performance""#, ADMIN),
    free("content/http/mod.rs::public_routes", "GET", r#""/{source_id}""#, CONTENT),
    free("content/http/mod.rs::public_routes", "GET", r#""/{source_id}/{slug}""#, CONTENT),
    free("content/http/mod.rs::public_routes", "GET", r#""/{source_id}/{slug}/{suffix}""#, CONTENT),
    free("content/http/mod.rs::public_routes", "POST", r#""/query""#, CONTENT),
    free("content/http/mod.rs::redirect_routes", "GET", r#""/r/{short_code}""#, CONTENT),
    free("relay/mount.rs::relay_routes", "GET", "DESKTOP_SOCKET", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "GET", "DEVICE_SOCKET", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "POST", "PAIRINGS", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "POST", "PAIRING_CLAIM", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "GET", "DEVICES", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "DELETE", "DEVICE", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "GET", "MOBILE_DISCOVERY", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_routes", "GET", "MOBILE_AUTHORIZE", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_routes", "POST", "MOBILE_DECISION", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_routes", "POST", "MOBILE_TOKEN", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_routes", "POST", "MOBILE_REFRESH", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "GET", "MOBILE_SESSION", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_routes", "POST", "MOBILE_REVOKE", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "GET", "DESKTOP_SOCKET", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "GET", "DEVICE_SOCKET", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "POST", "PAIRINGS", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "POST", "PAIRING_CLAIM", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "GET", "DEVICES", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "DELETE", "DEVICE", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "GET", "MOBILE_DISCOVERY", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_router", "GET", "MOBILE_AUTHORIZE", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_router", "POST", "MOBILE_DECISION", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_router", "POST", "MOBILE_TOKEN", RELAY_SIGN_IN),
    free("relay/mount.rs::relay_router", "POST", "MOBILE_REFRESH", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "GET", "MOBILE_SESSION", RELAY_CREDENTIAL),
    free("relay/mount.rs::relay_router", "POST", "MOBILE_REVOKE", RELAY_CREDENTIAL),
    free("files/http/drive/mod.rs::router", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_TOKEN)", TOKEN),
    free("files/http/documents/mod.rs::router", "GET", r#""/people""#, CATALOG),
    free("files/http/documents/external.rs::with_public_links", "POST", r#""/invites/claim""#, INVITE_CLAIM),
    free("files/http/documents/mod.rs::router", "GET", r#""/schema""#, CATALOG),
    free("files/http/documents/mod.rs::router", "GET", r#""/subject-kinds""#, CATALOG),
    free("files/http/documents/mod.rs::router", "GET", r#""/subjects""#, CATALOG),
    free("gateway/http/bridge/mod.rs::release_routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DOWNLOAD_ROUTE)", PUBLIC),
    free("gateway/http/bridge/mod.rs::release_routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_LATEST)", PUBLIC),
    free("gateway/http/bridge/mod.rs::release_routes", "GET", "ApiPaths::gateway_relative(ApiPaths::HARNESS_DOWNLOAD_ROUTE)", CATALOG),
    free("gateway/http/bridge/mod.rs::release_routes", "GET", "ApiPaths::gateway_relative(ApiPaths::HARNESS_LATEST)", CATALOG),
    free("gateway/http/mod.rs::build", "GET", r#""/""#, CATALOG),
    free("gateway/http/mod.rs::build", "GET", r#""/models""#, CATALOG),
    free("identity/http/bridge/mod.rs::router", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_AUTH_CAPABILITIES)", OAUTH),
    free("identity/http/bridge/mod.rs::router", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_AUTH_OAUTH_CLIENT)", OAUTH),
    free("identity/http/bridge/mod.rs::router", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_AUTH_PAT)", OAUTH),
    free("identity/http/bridge/mod.rs::router", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_AUTH_SESSION)", OAUTH),
    free("identity/http/bridge/mod.rs::router", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_AUTH_SESSION_PAT)", OAUTH),
    free("gateway/http/bridge/mod.rs::routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_MANIFEST)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_PLUGIN_FILE_ROUTE)", ENTITLED),
    free("gateway/http/bridge/mod.rs::principal_bound", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_PROFILE)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_PUBKEY)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_WHOAMI)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DEVICE)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_PROFILE_ENABLED_HOSTS)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_PROFILE_HOST_MODEL_FILTER)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_PROFILE_USAGE)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_STREAM)", BRIDGE_SELF),
    free("gateway/http/bridge/mod.rs::routes", "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_HEARTBEAT)", BRIDGE_SELF),
    free("gateway/http/mod.rs::routes", "POST", r#""/chat/completions""#, INFERENCE),
    free("gateway/http/mod.rs::routes", "POST", r#""/messages""#, INFERENCE),
    free("gateway/http/mod.rs::routes", "POST", r#""/messages/count_tokens""#, INFERENCE),
    free("gateway/http/mod.rs::routes", "POST", r#""/responses""#, INFERENCE),
    free("gateway/http/otel/mod.rs::routes", "POST", "ApiPaths::OTEL", INGEST),
    free("gateway/http/otel/mod.rs::routes", "POST", "ApiPaths::OTEL_REST_ROUTE", INGEST),
    free("gateway/http/sessions.rs::public_router", "POST", r#""/sessions""#, BRIDGE_SELF),
    free("documents/http/internal_links.rs::links_router", "POST", r#""/""#, MCP_HOP),
    free("files/http/issues/mod.rs::router", "GET", r#""/admin""#, ADMIN),
    free("files/http/issues/mod.rs::router", "PATCH", r#""/admin/{id}""#, ADMIN),
    free("marketplace/http/managed/consumer/mod.rs::router", "GET", "ApiPaths::api_v1_relative(ApiPaths::CONSUMER_BUNDLE_ROUTE)", CONSUMER),
    free("marketplace/http/managed/consumer/mod.rs::router", "POST", "ApiPaths::api_v1_relative(ApiPaths::CONSUMER_DEVICE_ENROLLMENT)", CONSUMER),
    free("marketplace/http/managed/consumer/mod.rs::router", "POST", "ApiPaths::api_v1_relative(ApiPaths::CONSUMER_RECEIPTS)", CONSUMER),
    free("marketplace/http/managed/consumer/mod.rs::router", "POST", "ApiPaths::api_v1_relative(ApiPaths::CONSUMER_SESSION_BINDINGS)", CONSUMER),
    free("marketplace/http/mod.rs::public_routes", "GET", r#""/marketplace.json""#, CATALOG),
    free("marketplace/http/mod.rs::public_routes", "GET", r#""/marketplaces""#, CATALOG),
    free("marketplace/http/mod.rs::public_routes", "GET", r#""/marketplaces/{id}""#, CATALOG),
    free("marketplace/http/mod.rs::public_routes", "GET", r#""/marketplaces/{id}/manifest.yaml""#, CATALOG),
    free("marketplace/http/mod.rs::public_routes", "GET", r#""/plugins/{plugin_id}/{*path}""#, CATALOG),
    free("mcp/http/mod.rs::registry_routes", "GET", r#""/""#, CATALOG),
    free("analytics/extension.rs::contribute", "GET", r#""/stream""#, INGEST),
    free("analytics/extension.rs::contribute", "POST", r#""/events""#, INGEST),
    free("analytics/extension.rs::contribute", "POST", r#""/events/batch""#, INGEST),
    free("analytics/extension.rs::contribute", "POST", r#""/""#, INGEST),
    free("analytics/extension.rs::contribute", "POST", r#""/batch""#, INGEST),
    free("notifications/http/mod.rs::admin_routes", "GET", "devices::ADMIN_DEVICES_ROUTE", ADMIN),
    free("notifications/http/mod.rs::admin_routes", "POST", r#""/simulate""#, ADMIN),
    free("notifications/http/mod.rs::user_routes", "POST", r#""/streams/{id}/publish""#, PUBLISH),
    free("identity/http/oauth/core.rs::authenticated_router", "GET", r#""/userinfo""#, OAUTH),
    free("identity/http/oauth/core.rs::authenticated_router", "POST", r#""/introspect""#, OAUTH),
    free("identity/http/oauth/core.rs::authenticated_router", "POST", r#""/logout""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "DELETE", r#""/register/{client_id}""#, REGISTER),
    free("identity/http/oauth/core.rs::public_router", "GET", r#""/authorize""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "GET", r#""/health""#, PUBLIC),
    free("identity/http/oauth/core.rs::public_router", "GET", r#""/register/{client_id}""#, REGISTER),
    free("identity/http/oauth/core.rs::public_router", "GET", r#""/webauthn/complete""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "GET", r#""/webauthn/link/start""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/authorize""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/register""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/session""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/token""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/webauthn/auth/finish""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/webauthn/auth/start""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/webauthn/link/finish""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/webauthn/register/finish""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "POST", r#""/webauthn/register/start""#, OAUTH),
    free("identity/http/oauth/core.rs::public_router", "PUT", r#""/register/{client_id}""#, REGISTER),
    free("identity/http/oauth/core.rs::revocation_router", "POST", r#""/revoke""#, OAUTH),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", r#""/.well-known/oauth-protected-resource/{*path}""#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", r#"&format!("{}/",ApiPaths::WELLKNOWN_OAUTH_PROTECTED)"#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", r#"&format!("{}/",ApiPaths::WELLKNOWN_OAUTH_SERVER)"#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", r#"&format!("{}/",ApiPaths::WELLKNOWN_OPENID_CONFIG)"#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", "ApiPaths::WELLKNOWN_OAUTH_PROTECTED", PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", "ApiPaths::WELLKNOWN_OAUTH_SERVER", PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "GET", "ApiPaths::WELLKNOWN_OPENID_CONFIG", PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", r#""/.well-known/oauth-protected-resource/{*path}""#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", r#"&format!("{}/",ApiPaths::WELLKNOWN_OAUTH_PROTECTED)"#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", r#"&format!("{}/",ApiPaths::WELLKNOWN_OAUTH_SERVER)"#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", r#"&format!("{}/",ApiPaths::WELLKNOWN_OPENID_CONFIG)"#, PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", "ApiPaths::WELLKNOWN_OAUTH_PROTECTED", PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", "ApiPaths::WELLKNOWN_OAUTH_SERVER", PUBLIC),
    free("identity/http/oauth/wellknown.rs::wellknown_routes", "OPTIONS", "ApiPaths::WELLKNOWN_OPENID_CONFIG", PUBLIC),
    free("routes/proxy/agents.rs::router", "ANY", r#""/{service_name}""#, PROXY),
    free("routes/proxy/agents.rs::router", "ANY", r#""/{service_name}/{*path}""#, PROXY),
    free("routes/proxy/mcp/mod.rs::router", "ANY", r#""/{service_name}/{*path}""#, PROXY),
    free("routes/proxy/mcp/mod.rs::router", "GET", r#""/{service_name}/mcp/.well-known/oauth-authorization-server""#, PUBLIC),
    free("routes/proxy/mcp/mod.rs::router", "GET", r#""/{service_name}/mcp/.well-known/oauth-protected-resource""#, PUBLIC),
    free("slack/http/mod.rs::routes", "POST", r#""/commands""#, WEBHOOK),
    free("slack/http/mod.rs::routes", "POST", r#""/events""#, WEBHOOK),
    free("slack/http/mod.rs::routes", "POST", r#""/interactivity""#, WEBHOOK),
    free("identity/http/sso/mod.rs::router", "GET", r#""/{id}/callback""#, OAUTH),
    free("identity/http/sso/mod.rs::router", "GET", r#""/{id}/metadata""#, OAUTH),
    free("identity/http/sso/mod.rs::router", "GET", r#""/{id}/start""#, OAUTH),
    free("identity/http/sso/mod.rs::router", "POST", r#""/{id}/callback""#, OAUTH),
    free("agent/http/stream/mod.rs::router", "GET", r#""/a2a""#, STREAM),
    free("agent/http/stream/mod.rs::router", "GET", r#""/agui""#, STREAM),
    free("agent/http/stream/mod.rs::router", "GET", r#""/contexts""#, STREAM),
    free("cloud/http/mod.rs::router", "GET", r#""/files""#, SERVICE),
    free("cloud/http/mod.rs::router", "GET", r#""/files/manifest""#, SERVICE),
    free("teams/http/mod.rs::routes", "POST", r#""/messages""#, WEBHOOK),
    free("identity/http/users/mod.rs::router", "POST", r#""/me/sessions/revoke_all""#, CALLER),
    free("agent/http/agent_cards.rs::router", "GET", r#"&format!("{}/{{agent_name}}",ApiPaths::WELLKNOWN_AGENT_CARDS)"#, PUBLIC),
    free("agent/http/agent_cards.rs::router", "GET", "ApiPaths::WELLKNOWN_AGENT_CARD", PUBLIC),
    free("agent/http/agent_cards.rs::router", "GET", "ApiPaths::WELLKNOWN_AGENT_CARDS", PUBLIC),
    free("agent/a2a_server/server.rs::create_router", "POST", r#""/""#, AGENT_PROCESS),
    free("agent/a2a_server/server.rs::create_router", "GET", "ApiPaths::A2A_CARD", PUBLIC),
    free("agent/a2a_server/server.rs::create_router", "GET", "ApiPaths::WELLKNOWN_AGENT_CARD", PUBLIC),
    free("routes/wellknown/android.rs::asset_links_router", "GET", "ApiPaths::WELLKNOWN_ASSETLINKS", PUBLIC),
    free("routes/wellknown/apple.rs::apple_app_site_association_router", "GET", "ApiPaths::WELLKNOWN_APPLE_APP_SITE_ASSOCIATION", PUBLIC),
    free("routes/wellknown/bridge.rs::bridge_discovery_router", "GET", "ApiPaths::WELLKNOWN_BRIDGE", PUBLIC),
    free("routes/wellknown/jwks.rs::jwks_router", "GET", "ApiPaths::WELLKNOWN_JWKS", PUBLIC),
    free("services/server/discovery.rs::authenticated_discovery_router", "GET", "ApiPaths::HEALTH_DETAIL", ADMIN),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::HEALTH_ROOT", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::AGENTS_BASE", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::CORE_BASE", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::DISCOVERY", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::HEALTH", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::LIVEZ", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::MCP_BASE", PUBLIC),
    free("services/server/discovery.rs::discovery_router", "GET", "ApiPaths::READYZ", PUBLIC),
    free("services/server/discovery.rs::probes_router", "GET", "ApiPaths::HEALTH_ROOT", PUBLIC),
    free("services/server/discovery.rs::probes_router", "GET", "ApiPaths::HEALTH", PUBLIC),
    free("services/server/discovery.rs::probes_router", "GET", "ApiPaths::LIVEZ", PUBLIC),
    free("services/server/discovery.rs::probes_router", "GET", "ApiPaths::READYZ", PUBLIC),
    free("services/server/metrics.rs::metrics_router", "GET", r#""/metrics""#, ADMIN),
    free("identity/http/mod.rs::build", "GET", "ApiPaths::AUTH_LINK_PASSKEY", OAUTH),
    free("services/server/routes/static_setup.rs::build_static_router", "GET", r#""/""#, STATIC),
    free("services/server/startup.rs::starting_router", "GET", "ApiPaths::HEALTH_ROOT", PUBLIC),
    free("services/server/startup.rs::starting_router", "GET", "ApiPaths::HEALTH", PUBLIC),
    free("services/server/startup.rs::starting_router", "GET", "ApiPaths::LIVEZ", PUBLIC),
    free("services/server/startup.rs::starting_router", "GET", "ApiPaths::READYZ", PUBLIC),
];
