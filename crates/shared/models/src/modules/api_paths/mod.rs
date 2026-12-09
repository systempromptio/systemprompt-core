//! API path constants.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod builders;

#[derive(Debug, Clone, Copy)]
pub struct ApiPaths;

impl ApiPaths {
    pub const GATEWAY_BASE: &'static str = "/v1";
    pub const GATEWAY_PUBLIC_BASE: &'static str = "/api/public/gateway";

    pub const API_BASE: &'static str = "/api";
    pub const API_V1: &'static str = "/api/v1";
    pub const CORE_BASE: &'static str = "/api/v1/core";
    pub const AGENTS_BASE: &'static str = "/api/v1/agents";
    pub const MCP_BASE: &'static str = "/api/v1/mcp";
    pub const STREAM_BASE: &'static str = "/api/v1/stream";
    pub const CONTENT_BASE: &'static str = "/api/v1/content";
    pub const SYNC_BASE: &'static str = "/api/v1/sync";
    pub const ANALYTICS_BASE: &'static str = "/api/v1/analytics";
    pub const META_BASE: &'static str = "/api/v1/meta";
    pub const SLACK_BASE: &'static str = "/api/v1/slack";
    pub const TEAMS_BASE: &'static str = "/api/v1/teams";
    pub const RELAY_BASE: &'static str = "/api/v1/relay";

    pub const CORE_CONTEXTS: &'static str = "/api/v1/core/contexts";
    pub const CORE_TASKS: &'static str = "/api/v1/core/tasks";
    pub const CORE_ARTIFACTS: &'static str = "/api/v1/core/artifacts";

    pub const AGENT_RUNS: &'static str = "/api/v1/agent-runs";

    pub const AGENTS_REGISTRY: &'static str = "/api/v1/agents/registry";

    pub const MCP_REGISTRY: &'static str = "/api/v1/mcp/registry";
    pub const MCP_EXECUTIONS: &'static str = "/api/v1/mcp/executions";
    pub const MCP_SERVER_ENDPOINT_ROUTE: &'static str = "/api/v1/mcp/{server}/mcp";

    pub const STREAM_CONTEXTS: &'static str = "/api/v1/stream/contexts";
    pub const STREAM_AGUI: &'static str = "/api/v1/stream/agui";

    pub const AUTH_ME: &'static str = "/api/v1/auth/me";

    pub const OAUTH_BASE: &'static str = "/api/v1/core/oauth";
    pub const OAUTH_AUTHORIZE: &'static str = "/api/v1/core/oauth/authorize";
    pub const OAUTH_TOKEN: &'static str = "/api/v1/core/oauth/token";
    pub const OAUTH_REVOKE: &'static str = "/api/v1/core/oauth/revoke";
    pub const OAUTH_CLIENTS: &'static str = "/api/v1/core/oauth/clients";
    pub const SSO_BASE: &'static str = "/api/v1/core/sso";
    pub const SSO_OIDC_START: &'static str = "/api/v1/core/sso/oidc/start";
    pub const SSO_OIDC_CALLBACK: &'static str = "/api/v1/core/sso/oidc/callback";
    pub const AUTH_LINK_PASSKEY: &'static str = "/auth/link-passkey";
    pub const LEGACY_OAUTH_BASE: &'static str = "/api/v1/oauth";
    pub const LEGACY_USERS_BASE: &'static str = "/api/v1/users";
    pub const LEGACY_FILES_BASE: &'static str = "/api/v1/files";
    pub const SCHEDULER_BASE: &'static str = "/api/v1/scheduler";
    pub const INTERNAL_BASE: &'static str = "/api/v1/internal";
    pub const ISSUES: &'static str = "/api/v1/issues";
    pub const CONTENT_REDIRECT_BASE: &'static str = "/r";

    pub const CORE_USERS: &'static str = "/api/v1/core/users";

    pub const WEBHOOK: &'static str = "/api/v1/webhook";

    pub const HEALTH: &'static str = "/api/v1/health";
    pub const HEALTH_DETAIL: &'static str = "/api/v1/health/detail";
    pub const HEALTH_ROOT: &'static str = "/health";

    pub const LIVEZ: &'static str = "/livez";

    pub const READYZ: &'static str = "/readyz";
    pub const DISCOVERY: &'static str = "/api/v1";

    pub const WELLKNOWN_BASE: &'static str = "/.well-known";
    pub const WELLKNOWN_AGENT_CARD: &'static str = "/.well-known/agent-card.json";
    pub const WELLKNOWN_AGENT_CARDS: &'static str = "/.well-known/agent-cards";
    pub const WELLKNOWN_AGENT_CARD_ROUTE: &'static str = "/.well-known/agent-cards/{agent_name}";
    pub const WELLKNOWN_OAUTH_SERVER: &'static str = "/.well-known/oauth-authorization-server";
    pub const WELLKNOWN_OPENID_CONFIG: &'static str = "/.well-known/openid-configuration";
    pub const WELLKNOWN_OAUTH_PROTECTED: &'static str = "/.well-known/oauth-protected-resource";
    pub const WELLKNOWN_OAUTH_SERVER_SLASHED: &'static str =
        "/.well-known/oauth-authorization-server/";
    pub const WELLKNOWN_OPENID_CONFIG_SLASHED: &'static str = "/.well-known/openid-configuration/";
    pub const WELLKNOWN_OAUTH_PROTECTED_SLASHED: &'static str =
        "/.well-known/oauth-protected-resource/";
    pub const WELLKNOWN_OAUTH_PROTECTED_ROUTE: &'static str =
        "/.well-known/oauth-protected-resource/{*path}";
    pub const WELLKNOWN_JWKS: &'static str = "/.well-known/jwks.json";
    pub const WELLKNOWN_BRIDGE: &'static str = "/.well-known/systemprompt-bridge";
    pub const WELLKNOWN_APPLE_APP_SITE_ASSOCIATION: &'static str =
        "/.well-known/apple-app-site-association";
    pub const WELLKNOWN_ASSETLINKS: &'static str = "/.well-known/assetlinks.json";

    pub const A2A_CARD: &'static str = "/api/a2a/card";

    pub const ASSETS_BASE: &'static str = "/assets";
    pub const FILES_BASE: &'static str = "/files";
    pub const GENERATED_BASE: &'static str = "/generated";
    pub const IMAGES_BASE: &'static str = "/images";
    pub const STATIC_BASE: &'static str = "/static";
    pub const NEXT_BASE: &'static str = "/_next";
    pub const DOCS_BASE: &'static str = "/docs";
    pub const SWAGGER_BASE: &'static str = "/swagger";
    pub const OPENAPI_BASE: &'static str = "/openapi";

    pub const TRACK_BASE: &'static str = "/track";
    pub const TRACK_ENGAGEMENT: &'static str = "/track/engagement";

    pub const ADMIN_BASE: &'static str = "/api/v1/admin";

    pub const MARKETPLACE_BASE: &'static str = "/api/v1/marketplace";

    pub const CLOUD_TENANTS: &'static str = "/api/v1/tenants";

    pub const BRIDGE_BASE: &'static str = "/v1/bridge";
    pub const BRIDGE_PUBKEY: &'static str = "/v1/bridge/pubkey";
    pub const BRIDGE_MANIFEST: &'static str = "/v1/bridge/manifest";
    pub const BRIDGE_PLUGINS: &'static str = "/v1/bridge/plugins";
    pub const BRIDGE_PLUGIN_FILE_ROUTE: &'static str = "/v1/bridge/plugins/{plugin_id}/{*path}";
    pub const BRIDGE_LATEST: &'static str = "/v1/bridge/latest";
    pub const BRIDGE_DOWNLOAD: &'static str = "/v1/bridge/download";
    pub const BRIDGE_DOWNLOAD_ROUTE: &'static str = "/v1/bridge/download/{platform}";
    pub const HARNESS_LATEST: &'static str = "/v1/harness/latest";
    pub const HARNESS_DOWNLOAD: &'static str = "/v1/harness/download";
    pub const HARNESS_DOWNLOAD_ROUTE: &'static str = "/v1/harness/download/{platform}";
    pub const BRIDGE_WHOAMI: &'static str = "/v1/bridge/whoami";
    pub const BRIDGE_PROFILE: &'static str = "/v1/bridge/profile";
    pub const BRIDGE_PROFILE_ENABLED_HOSTS: &'static str = "/v1/bridge/profile/enabled_hosts";
    pub const BRIDGE_PROFILE_HOST_MODEL_FILTER: &'static str =
        "/v1/bridge/profile/host-model-filter";
    pub const BRIDGE_PROFILE_USAGE: &'static str = "/v1/bridge/profile/usage";
    pub const BRIDGE_DEVICE: &'static str = "/v1/bridge/device";
    pub const BRIDGE_HEARTBEAT: &'static str = "/v1/bridge/heartbeat";
    pub const BRIDGE_STREAM: &'static str = "/v1/bridge/stream";
    pub const BRIDGE_NOTIFICATIONS: &'static str = "/v1/bridge/notifications";
    pub const BRIDGE_NOTIFICATIONS_READ: &'static str = "/v1/bridge/notifications/read";
    pub const BRIDGE_NOTIFICATIONS_SEEN: &'static str = "/v1/bridge/notifications/seen";
    pub const BRIDGE_NOTIFICATIONS_UNREAD: &'static str = "/v1/bridge/notifications/unread";
    pub const BRIDGE_NOTIFICATIONS_ESCALATE_ROUTE: &'static str =
        "/v1/bridge/notifications/{id}/escalate";
    pub const BRIDGE_NOTIFICATIONS_SUBSCRIPTIONS: &'static str =
        "/v1/bridge/notifications/subscriptions";
    pub const BRIDGE_NOTIFICATIONS_SUBSCRIPTION_ROUTE: &'static str =
        "/v1/bridge/notifications/subscriptions/{id}";
    pub const BRIDGE_NOTIFICATIONS_STREAMS: &'static str = "/v1/bridge/notifications/streams";
    pub const BRIDGE_DRIVE_MANIFEST: &'static str = "/v1/bridge/drive/manifest";
    pub const BRIDGE_DRIVE_CHANGES: &'static str = "/v1/bridge/drive/changes";
    pub const BRIDGE_DRIVE_BLOB: &'static str = "/v1/bridge/drive/blob";
    pub const BRIDGE_DRIVE_BLOB_ROUTE: &'static str = "/v1/bridge/drive/blob/{sha256}";
    pub const BRIDGE_DRIVE_COMMIT: &'static str = "/v1/bridge/drive/commit";
    pub const BRIDGE_DRIVE_PRESENCE: &'static str = "/v1/bridge/drive/presence";
    pub const BRIDGE_DRIVE_PROPOSALS: &'static str = "/v1/bridge/drive/proposals";
    pub const BRIDGE_DRIVE_TRASH: &'static str = "/v1/bridge/drive/trash";
    pub const BRIDGE_DRIVE_MOVE: &'static str = "/v1/bridge/drive/move";
    pub const BRIDGE_DRIVE_TOKEN: &'static str = "/v1/bridge/drive/token";
    pub const DOCUMENTS: &'static str = "/api/v1/documents";
    pub const DOCUMENT_ROUTE: &'static str = "/api/v1/documents/{document_id}";
    pub const DOCUMENT_COMMENTS_ROUTE: &'static str = "/api/v1/documents/{document_id}/comments";
    pub const DOCUMENT_COMMENT_RESOLVE_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/comments/{comment_id}/resolve";
    pub const DOCUMENT_COMMENT_REOPEN_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/comments/{comment_id}/reopen";
    pub const DOCUMENT_READ_ROUTE: &'static str = "/api/v1/documents/{document_id}/read";
    pub const DOCUMENT_LIVE_ROUTE: &'static str = "/api/v1/documents/{document_id}/live";
    pub const DOCUMENT_PROPOSALS_ROUTE: &'static str = "/api/v1/documents/{document_id}/proposals";
    pub const DOCUMENT_PROPOSAL_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/proposals/{proposal_id}";
    pub const DOCUMENT_PROPOSAL_ACCEPT_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/proposals/{proposal_id}/accept";
    pub const DOCUMENT_PROPOSAL_REJECT_ROUTE: &'static str =
        "/api/v1/documents/{document_id}/proposals/{proposal_id}/reject";
    pub const DOCUMENT_PEOPLE: &'static str = "/api/v1/documents/people";
    pub const DOCUMENT_LIVE_PAGES: &'static str = "/api/v1/documents/live-pages";
    pub const DOCUMENT_FOLDERS: &'static str = "/api/v1/document-folders";
    pub const UPLOADS: &'static str = "/api/v1/uploads";
    pub const UPLOAD_PART_ROUTE: &'static str = "/api/v1/uploads/{upload_id}/parts/{part}";
    pub const UPLOAD_COMPLETE_ROUTE: &'static str = "/api/v1/uploads/{upload_id}/complete";
    pub const INTERNAL_LINKS: &'static str = "/api/v1/internal/links";
    pub const PUBLIC_DOCUMENT_LINKS: &'static str = "/s";
    pub const NOTIFICATIONS: &'static str = "/api/v1/notifications";
    pub const NOTIFICATIONS_READ: &'static str = "/api/v1/notifications/read";
    pub const NOTIFICATION_TARGET_ROUTE: &'static str =
        "/api/v1/notifications/{notification_id}/target";
    pub const NOTIFICATIONS_SEEN: &'static str = "/api/v1/notifications/seen";
    pub const NOTIFICATIONS_PUSH_TOKEN: &'static str = "/api/v1/notifications/push-token";
    pub const ADMIN_NOTIFICATIONS: &'static str = "/api/v1/admin/notifications";
    pub const ADMIN_NOTIFICATIONS_DEVICES: &'static str = "/api/v1/admin/notifications/devices";
    pub const BRAIN: &'static str = "/api/v1/brain";
    pub const ADMIN_BRAIN: &'static str = "/api/v1/admin/brain";
    pub const ADMIN_API_KEYS: &'static str = "/api/v1/admin/api-keys";
    pub const ADMIN_SERVICES: &'static str = "/api/v1/admin/services";
    pub const ADMIN_CLI: &'static str = "/api/v1/admin/cli";
    pub const BRIDGE_AUTH_PAT: &'static str = "/v1/auth/bridge/pat";
    pub const BRIDGE_AUTH_SESSION: &'static str = "/v1/auth/bridge/session";
    pub const BRIDGE_AUTH_SESSION_PAT: &'static str = "/v1/auth/bridge/session-pat";
    pub const BRIDGE_AUTH_OAUTH_CLIENT: &'static str = "/v1/auth/bridge/oauth-client";
    pub const BRIDGE_AUTH_CAPABILITIES: &'static str = "/v1/auth/bridge/capabilities";
    pub const BRIDGE_PERSONAL_KEYS: &'static str = "/v1/me/provider-credentials";
    pub const OTEL: &'static str = "/otel";
    pub const OTEL_REST_ROUTE: &'static str = "/otel/{*rest}";
    pub const MCP: &'static str = "/mcp";
    pub const PUBLIC_HOOKS: &'static str = "/api/public/hooks";
    pub const PUBLIC_HOOKS_TRACK: &'static str = "/api/public/hooks/track";
    pub const CONSUMER_BASE: &'static str = "/api/v1/consumer";
    pub const CONSUMER_DEVICES: &'static str = "/api/v1/consumer-devices";
    pub const CONSUMER_RECEIPTS: &'static str = "/api/v1/consumer/receipts";
    pub const CONSUMER_SESSION_BINDINGS: &'static str = "/api/v1/consumer/session-bindings";
    pub const CONSUMER_DEVICE_ENROLLMENT: &'static str = "/api/v1/consumer-devices/enrollment";
    pub const CONSUMER_BUNDLE_ROUTE: &'static str =
        "/api/v1/consumer/resources/{resource}/publications/{publication}/bundle";

    // Why: `/otel` and `/mcp` are route families, not single endpoints; the
    // bare path and every path below it belong to the family and nothing that
    // merely shares the prefix (`/otelx`, `/mcpx`) does. Stated once here so
    // the server's routing and the bridge's credential scoping cannot disagree.
}
