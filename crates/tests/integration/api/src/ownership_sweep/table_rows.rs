use super::table::Family::{
    AgentRuns, Approvals, Artifacts, Brain, BridgeNotifications, Contexts, Documents, Drive,
    Folders, Issues, LivePages, McpExecutions, Notifications, OAuthClients, ProviderCredentials,
    Schedules, Sessions, Subscriptions, Tasks, Uploads, Webhooks,
};
use super::table::Payload::{Built, Empty, Json, Multipart, Raw};
use super::table::Shape::{CallerScoped, Create, Forbidden, Listing, NotFound};
use super::table::{Row, free, owned, owned_at};

const DOC: &str = "files/http/documents/mod.rs::router";
const COMMENTS: &str = "files/http/documents/mod.rs::with_comments";
const LIVE: &str = "files/http/live_pages/mod.rs::router";
const COLLAB: &str = "files/http/documents/mod.rs::with_collab";
const EXTERNAL: &str = "files/http/documents/external.rs::with_public_links";
const VIEWS: &str = "files/http/documents/mod.rs::with_views";
const FOLDER: &str = "files/http/documents/folders.rs::folders_router";
const FOLDER_ITEMS: &str = "files/http/documents/folders.rs::folder_item_routes";
const FOLDER_SHARING: &str = "files/http/documents/folders.rs::folder_sharing_routes";
const DRIVE: &str = "files/http/drive/mod.rs::router";
const UPLOAD: &str = "files/http/uploads/mod.rs::routes";
const ISSUE: &str = "files/http/issues/mod.rs::router";
const ISSUE_SET: &str = "files/http/issues/mod.rs::issues_routes";
const RUN: &str = "agent-runs/http/mod.rs::routes";
const CONTEXT: &str = "agent/http/mod.rs::contexts_routes";
const WEBHOOK: &str = "agent/http/webhook/mod.rs::router";
const WEBHOOK_SET: &str = "agent/http/webhook/mod.rs::webhook_routes";
const TASK: &str = "agent/http/mod.rs::tasks_routes";
const ARTIFACT: &str = "agent/http/mod.rs::artifacts_routes";
const EXECUTION: &str = "mcp/http/executions.rs::executions_router";
const EXECUTION_SET: &str = "mcp/http/executions.rs::executions_routes";
const NOTIFY: &str = "notifications/http/mod.rs::user_routes";
const BRIDGE_NOTIFY: &str = "notifications/http/mod.rs::bridge_routes";
const BYOK: &str = "gateway/http/provider_credentials.rs::routes";
const BRAIN: &str = "brain/http/mount.rs::user_routes";
const CLIENTS: &str = "identity/http/oauth/clients.rs::router";
const CLIENTS_SET: &str = "identity/http/oauth/routes.rs::authenticated_routes";
const SESSION: &str = "agent-runs/http/sessions/mod.rs::record_routes";
const REMOTE: &str = "agent-runs/http/sessions/mod.rs::remote_routes";
const SCHEDULE: &str = "agent-runs/http/sessions/mod.rs::schedule_routes";
const SCHEDULE_BODY: &str = r#"{"name":"Sweep","agent":"test-agent","prompt":"Probe","workspace":{"kind":"none"},"cadence":{"cron":"0 2 * * *"}}"#;
const SCHEDULE_PAUSED: &str = r#"{"paused":true}"#;
const SESSION_TITLE: &str = r#"{"title":"taken over"}"#;
const SESSION_ARCHIVED: &str = r#"{"archived":true}"#;
const APPROVAL: &str = "agent-runs/http/sessions/mod.rs::approval_routes";
const DEVICE_SESSION: &str = "agent-runs/http/sessions/mod.rs::bridge_session_routes";
const DEVICE_SCOPED: &str = "owned by the verified device the bridge credential names, not by the caller alone; another device of the same user, a caller with no device and another user's device are each refused in bridge_sessions_device";

const SHARE: &str = r#"{"subject_kind":"user","subject_value":"sweep-nobody","level":"view"}"#;
const COMMIT: &str = r#"{"document_id":"$ID","path":"sweep-probe.md","content_sha256":"25be323556dad377abb57fe7ec8c4b99a6527f488dda28d0c9b686528659c909","size_bytes":6,"device_id":"sweep"}"#;
const PRESENCE: &str =
    r#"{"document_id":"$ID","state":"viewing","source_kind":"bridge","source_ref":"sweep"}"#;
const LIVE_TOOL: &str = r#"{"server":"crm","tool":"lookup"}"#;
const FACT_NOTE: &str = r#"{"reason":"sweep"}"#;
const CONTROL: &str = r#"{"command":{"kind":"cancel"}}"#;
const DECISION: &str = r#"{"decision":{"kind":"allow"}}"#;
const HELD_CHECK: &str = r#"{"op":"rename","document_id":"$ID","name":"sweep.md"}"#;

fn context_event(_context: &str) -> String {
    serde_json::to_string(&systemprompt_models::ContextEvent::System(
        systemprompt_models::SystemEventBuilder::heartbeat(),
    ))
    .expect("system event")
}

#[rustfmt::skip]
pub(super) const OWNED: &[Row] = &[
    owned(DOC, "GET", r#""/""#, Documents, Listing, Empty),
    owned(DOC, "POST", r#""/""#, Documents, Create, Json("{}")),
    owned(DOC, "POST", r#""/import""#, Documents, Create, Json("{}")),
    owned(DOC, "POST", r#""/held-writes/check""#, Documents, NotFound, Json(HELD_CHECK)),
    owned(DOC, "GET", r#""/{id}""#, Documents, NotFound, Empty),
    owned(DOC, "HEAD", r#""/{id}""#, Documents, NotFound, Empty),
    owned(DOC, "PATCH", r#""/{id}""#, Documents, NotFound, Json(r#"{"name":"renamed.md"}"#)),
    owned(DOC, "DELETE", r#""/{id}""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/content""#, Documents, NotFound, Empty),
    owned(DOC, "HEAD", r#""/{id}/content""#, Documents, NotFound, Empty),
    owned(DOC, "PUT", r#""/{id}/content""#, Documents, NotFound, Raw),
    owned(DOC, "POST", r#""/{id}/edits""#, Documents, NotFound, Json(r#"{"ops":[{"op":"append_markdown","markdown":"x"}]}"#)),
    owned(DOC, "GET", r#""/{id}/read""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/thumbnail""#, Documents, NotFound, Empty),
    owned(DOC, "HEAD", r#""/{id}/thumbnail""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/live""#, Documents, NotFound, Empty),
    owned(DOC, "POST", r#""/{id}/collab/awareness""#, Documents, NotFound, Json(r##"{"color":"#336699","mode":"viewing"}"##)),
    owned(COMMENTS, "GET", r#""/{id}/comments""#, Documents, NotFound, Empty),
    owned(COMMENTS, "POST", r#""/{id}/comments""#, Documents, NotFound, Json(r#"{"body":"x"}"#)),
    owned(COMMENTS, "POST", r#""/{id}/comments/{comment_id}/resolve""#, Documents, NotFound, Empty),
    owned(COMMENTS, "POST", r#""/{id}/comments/{comment_id}/reopen""#, Documents, NotFound, Empty),
    owned(COMMENTS, "PATCH", r#""/{id}/comments/{comment_id}""#, Documents, NotFound, Json(r#"{"body":"x"}"#)),
    owned(COMMENTS, "DELETE", r#""/{id}/comments/{comment_id}""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/export/docx""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/export/markdown""#, Documents, NotFound, Empty),
    owned_at(DOC, "GET", r#""/{id}/media""#, "/{id}/media?ref=x", (Documents, NotFound, Empty)),
    owned(DOC, "GET", r#""/{id}/access""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/agent-cap""#, Documents, NotFound, Empty),
    owned(DOC, "PUT", r#""/{id}/agent-cap""#, Documents, NotFound, Json(r#"{"cap":null}"#)),
    owned(DOC, "POST", r#""/{id}/transfer""#, Documents, NotFound, Json(r#"{"transfer_to":"$CALLER"}"#)),
    owned(DOC, "DELETE", r#""/{id}/grants/all""#, Documents, NotFound, Empty),
    owned(DOC, "POST", r#""/{id}/untrash""#, Documents, NotFound, Empty),
    owned(DOC, "POST", r#""/{id}/copy""#, Documents, NotFound, Json("{}")),
    owned(DOC, "POST", r#""/{id}/access-requests""#, Documents, NotFound, Json(r#"{"level":"view"}"#)),
    owned(DOC, "POST", r#""/{id}/access-requests/{rid}/grant""#, Documents, NotFound, Empty),
    owned(DOC, "POST", r#""/{id}/access-requests/{rid}/decline""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/revisions""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/proposals""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/proposals/{pid}""#, Documents, NotFound, Empty),
    owned(DOC, "POST", r#""/{id}/proposals/{pid}/accept""#, Documents, NotFound, Json("{}")),
    owned(DOC, "POST", r#""/{id}/proposals/{pid}/reject""#, Documents, NotFound, Json("{}")),
    owned(VIEWS, "GET", r#""/{id}/projection""#, Documents, NotFound, Empty),
    owned(VIEWS, "GET", r#""/{id}/preview""#, Documents, NotFound, Empty),
    owned(VIEWS, "GET", r#""/{id}/rendered""#, Documents, NotFound, Empty),
    owned(VIEWS, "HEAD", r#""/{id}/rendered""#, Documents, NotFound, Empty),
    owned(DOC, "GET", r#""/{id}/grants""#, Documents, NotFound, Empty),
    owned(DOC, "POST", r#""/{id}/grants""#, Documents, NotFound, Json(SHARE)),
    owned_at(DOC, "DELETE", r#""/{id}/grants""#, "/{id}/grants?grant_id={grant}", (Documents, NotFound, Empty)),
    owned(EXTERNAL, "GET", r#""/{id}/public-links""#, Documents, NotFound, Empty),
    owned(EXTERNAL, "POST", r#""/{id}/public-links""#, Documents, NotFound, Json("{}")),
    owned_at(EXTERNAL, "DELETE", r#""/{id}/public-links/{link_id}""#, "/{id}/public-links/8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d60", (Documents, NotFound, Empty)),
    owned(EXTERNAL, "GET", r#""/{id}/invites""#, Documents, NotFound, Empty),
    owned(EXTERNAL, "POST", r#""/{id}/invites""#, Documents, NotFound, Json(r#"{"email":"sweep@example.com","level":"view"}"#)),
    owned_at(EXTERNAL, "DELETE", r#""/{id}/invites/{invite_id}""#, "/{id}/invites/8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d61", (Documents, NotFound, Empty)),
    owned(DOC, "GET", r#""/{id}/presence""#, Documents, NotFound, Empty),
    owned(DOC, "PUT", r#""/{id}/presence""#, Documents, NotFound, Json(r#"{"state":"viewing"}"#)),
    owned(DOC, "POST", r#""/{id}/lock""#, Documents, NotFound, Json(r#"{"holder_id":"sweep"}"#)),
    owned_at(DOC, "DELETE", r#""/{id}/lock""#, "/{id}/lock?holder_id=sweep", (Documents, NotFound, Empty)),
    owned(COLLAB, "POST", r#""/{id}/collab/join""#, Documents, NotFound, Json(r#"{"mode":"edit"}"#)),
    owned_at(COLLAB, "POST", r#""/{id}/collab/updates""#, "/{id}/collab/updates?session_id=8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d60", (Documents, NotFound, Raw)),
    owned(COLLAB, "POST", r#""/{id}/collab/leave""#, Documents, NotFound, Json(r#"{"session_id":"8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d60"}"#)),
    owned(COLLAB, "POST", r#""/{id}/collab/cursor""#, Documents, NotFound, Json(r#"{"session_id":"8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d60","cursor":{}}"#)),
    owned(FOLDER, "GET", r#""/""#, Folders, Listing, Empty),
    owned(FOLDER, "POST", r#""/""#, Folders, Create, Json(r#"{"name":"x"}"#)),
    owned(FOLDER, "PATCH", r#""/{id}""#, Folders, NotFound, Json(r#"{"name":"renamed"}"#)),
    owned(FOLDER, "DELETE", r#""/{id}""#, Folders, NotFound, Empty),
    owned(FOLDER, "GET", r#""/{id}/grants""#, Folders, NotFound, Empty),
    owned(FOLDER, "POST", r#""/{id}/grants""#, Folders, NotFound, Json(SHARE)),
    owned_at(FOLDER, "DELETE", r#""/{id}/grants""#, "/{id}/grants?grant_id={grant}", (Folders, NotFound, Empty)),
    owned(FOLDER, "GET", r#""/{id}/access""#, Folders, NotFound, Empty),
    owned(FOLDER, "GET", r#""/{id}/agent-cap""#, Folders, NotFound, Empty),
    owned(FOLDER, "PUT", r#""/{id}/agent-cap""#, Folders, NotFound, Json(r#"{"cap":null}"#)),
    owned(FOLDER, "GET", r#""/{id}/inherit""#, Folders, NotFound, Empty),
    owned(FOLDER, "PUT", r#""/{id}/inherit""#, Folders, NotFound, Json(r#"{"inherit_grants":false}"#)),
    owned(FOLDER_ITEMS, "GET", r#""/""#, Folders, Listing, Empty),
    owned(FOLDER_ITEMS, "POST", r#""/""#, Folders, Create, Json(r#"{"name":"x"}"#)),
    owned(FOLDER_ITEMS, "PATCH", r#""/{id}""#, Folders, NotFound, Json(r#"{"name":"renamed"}"#)),
    owned(FOLDER_ITEMS, "DELETE", r#""/{id}""#, Folders, NotFound, Empty),
    owned(FOLDER_ITEMS, "GET", r#""/{id}/agent-cap""#, Folders, NotFound, Empty),
    owned(FOLDER_ITEMS, "PUT", r#""/{id}/agent-cap""#, Folders, NotFound, Json(r#"{"cap":null}"#)),
    owned(FOLDER_SHARING, "GET", r#""/{id}/grants""#, Folders, NotFound, Empty),
    owned(FOLDER_SHARING, "POST", r#""/{id}/grants""#, Folders, NotFound, Json(SHARE)),
    owned_at(FOLDER_SHARING, "DELETE", r#""/{id}/grants""#, "/{id}/grants?grant_id={grant}", (Folders, NotFound, Empty)),
    owned(FOLDER_SHARING, "GET", r#""/{id}/access""#, Folders, NotFound, Empty),
    owned(FOLDER_SHARING, "GET", r#""/{id}/inherit""#, Folders, NotFound, Empty),
    owned(FOLDER_SHARING, "PUT", r#""/{id}/inherit""#, Folders, NotFound, Json(r#"{"inherit_grants":false}"#)),
    owned_at(LIVE, "GET", r#""/{id}/manifest""#, "/live-pages/{id}/manifest", (LivePages, NotFound, Empty)),
    owned_at(LIVE, "PUT", r#""/{id}/manifest""#, "/live-pages/{id}/manifest", (LivePages, NotFound, Json("{}"))),
    owned_at(LIVE, "GET", r#""/{id}/permissions""#, "/live-pages/{id}/permissions", (LivePages, NotFound, Empty)),
    owned_at(LIVE, "POST", r#""/{id}/permissions""#, "/live-pages/{id}/permissions", (LivePages, NotFound, Json(r#"{"scope":"mcp","decision":"granted"}"#))),
    owned_at(LIVE, "DELETE", r#""/{id}/permissions/{scope}""#, "/live-pages/{id}/permissions/{scope}", (LivePages, NotFound, Empty)),
    owned_at(LIVE, "POST", r#""/{id}/mcp/approve""#, "/live-pages/{id}/mcp/approve", (LivePages, NotFound, Json(LIVE_TOOL))),
    owned_at(LIVE, "POST", r#""/{id}/mcp/call""#, "/live-pages/{id}/mcp/call", (LivePages, NotFound, Json(LIVE_TOOL))),
    owned_at(LIVE, "POST", r#""/{id}/artifact/publish""#, "/live-pages/{id}/artifact/publish", (LivePages, NotFound, Json(r#"{"html":"<p>taken over</p>","base_revision":"8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d60"}"#))),
    owned_at(DRIVE, "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_MANIFEST)", "/bridge/drive/manifest", (Drive, Listing, Empty)),
    owned_at(DRIVE, "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_CHANGES)", "/bridge/drive/changes", (Drive, Listing, Empty)),
    owned_at(DRIVE, "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_PROPOSALS)", "/bridge/drive/proposals", (Drive, Listing, Empty)),
    owned_at(DRIVE, "GET", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_BLOB_ROUTE)", "/bridge/drive/blob/{sha256}", (Drive, NotFound, Empty)),
    owned_at(DRIVE, "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_COMMIT)", "/bridge/drive/commit", (Drive, NotFound, Multipart(COMMIT))),
    owned_at(DRIVE, "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_TRASH)", "/bridge/drive/trash", (Drive, NotFound, Json(r#"{"document_id":"$ID"}"#))),
    owned_at(DRIVE, "POST", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_MOVE)", "/bridge/drive/move", (Drive, NotFound, Json(r#"{"document_id":"$ID","path":"moved.md"}"#))),
    owned_at(DRIVE, "PUT", "ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_PRESENCE)", "/bridge/drive/presence", (Drive, NotFound, Json(PRESENCE))),
    owned(UPLOAD, "POST", r#""/""#, Uploads, Create, Json("{}")),
    owned(UPLOAD, "GET", r#""/{id}""#, Uploads, NotFound, Empty),
    owned(UPLOAD, "DELETE", r#""/{id}""#, Uploads, NotFound, Empty),
    owned_at(UPLOAD, "PUT", "ApiPaths::uploads_relative(ApiPaths::UPLOAD_PART_ROUTE)", "/{id}/parts/1", (Uploads, NotFound, Raw)),
    owned_at(UPLOAD, "POST", "ApiPaths::uploads_relative(ApiPaths::UPLOAD_COMPLETE_ROUTE)", "/{id}/complete", (Uploads, NotFound, Empty)),
    owned(UPLOAD, "GET", r#""/{id}/content""#, Uploads, NotFound, Empty),
    owned(UPLOAD, "HEAD", r#""/{id}/content""#, Uploads, NotFound, Empty),
    owned(ISSUE, "GET", r#""/""#, Issues, Listing, Empty),
    owned(ISSUE, "POST", r#""/""#, Issues, Create, Json("{}")),
    owned(ISSUE, "GET", r#""/{id}""#, Issues, NotFound, Empty),
    owned(ISSUE, "POST", r#""/{id}/attachments""#, Issues, NotFound, Json(r#"{"file_name":"a.txt","mime":"text/plain","size":6,"sha256":"25be323556dad377abb57fe7ec8c4b99a6527f488dda28d0c9b686528659c909"}"#)),
    owned(ISSUE, "POST", r#""/{id}/attachments/{upload_id}""#, Issues, NotFound, Empty),
    owned(ISSUE_SET, "GET", r#""/""#, Issues, Listing, Empty),
    owned(ISSUE_SET, "POST", r#""/""#, Issues, Create, Json("{}")),
    owned(ISSUE_SET, "GET", r#""/{id}""#, Issues, NotFound, Empty),
    owned(ISSUE_SET, "POST", r#""/{id}/attachments""#, Issues, NotFound, Json(r#"{"file_name":"a.txt","mime":"text/plain","size":6,"sha256":"25be323556dad377abb57fe7ec8c4b99a6527f488dda28d0c9b686528659c909"}"#)),
    owned(ISSUE_SET, "POST", r#""/{id}/attachments/{upload_id}""#, Issues, NotFound, Empty),
    owned(RUN, "POST", r#""/""#, AgentRuns, Create, Json("{}")),
    owned(RUN, "GET", r#""/{id}""#, AgentRuns, NotFound, Empty),
    owned(RUN, "POST", r#""/{id}/cancel""#, AgentRuns, NotFound, Empty),
    owned(RUN, "GET", r#""/{id}/events""#, AgentRuns, NotFound, Empty),
    owned(RUN, "GET", r#""/{id}/events/stream""#, AgentRuns, NotFound, Empty),
    owned(RUN, "GET", r#""/{id}/outputs""#, AgentRuns, NotFound, Empty),
    owned(RUN, "GET", r#""/{id}/outputs/{*path}""#, AgentRuns, NotFound, Empty),
    owned(CONTEXT, "GET", r#""/""#, Contexts, Listing, Empty),
    owned(CONTEXT, "POST", r#""/""#, Contexts, Create, Json(r#"{"name":"x"}"#)),
    owned(CONTEXT, "GET", r#""/{id}""#, Contexts, NotFound, Empty),
    owned(CONTEXT, "PUT", r#""/{id}""#, Contexts, NotFound, Json(r#"{"name":"renamed"}"#)),
    owned(CONTEXT, "DELETE", r#""/{id}""#, Contexts, NotFound, Empty),
    owned(CONTEXT, "GET", r#""/{context_id}/tasks""#, Contexts, NotFound, Empty),
    owned(CONTEXT, "GET", r#""/{context_id}/artifacts""#, Contexts, NotFound, Empty),
    owned(CONTEXT, "POST", r#""/{context_id}/notifications""#, Contexts, NotFound, Json(r#"{"jsonrpc":"2.0","method":"notifications/taskStatusUpdate","params":{"agentId":"a","taskId":"t","status":{"state":"completed"},"task":{"id":"t"}}}"#)),
    owned(CONTEXT, "POST", r#""/{context_id}/events""#, Contexts, NotFound, Built(context_event)),
    owned_at(WEBHOOK, "POST", r#""/broadcast""#, "/broadcast", (Webhooks, Forbidden, Json(r#"{"event_type":"task_created","entity_id":"e","context_id":"$ID","user_id":"$CALLER"}"#))),
    owned_at(WEBHOOK_SET, "POST", r#""/broadcast""#, "/broadcast", (Webhooks, Forbidden, Json(r#"{"event_type":"task_created","entity_id":"e","context_id":"$ID","user_id":"$CALLER"}"#))),
    owned(TASK, "GET", r#""/""#, Tasks, Listing, Empty),
    owned(TASK, "GET", r#""/{task_id}""#, Tasks, NotFound, Empty),
    owned(TASK, "DELETE", r#""/{task_id}""#, Tasks, NotFound, Empty),
    owned(TASK, "GET", r#""/{task_id}/messages""#, Tasks, NotFound, Empty),
    owned(TASK, "GET", r#""/{task_id}/artifacts""#, Tasks, NotFound, Empty),
    owned(ARTIFACT, "GET", r#""/""#, Artifacts, Listing, Empty),
    owned(ARTIFACT, "GET", r#""/{artifact_id}""#, Artifacts, NotFound, Empty),
    owned(ARTIFACT, "GET", r#""/{artifact_id}/ui""#, Artifacts, NotFound, Empty),
    owned(EXECUTION, "GET", r#""/executions/{id}""#, McpExecutions, NotFound, Empty),
    owned_at(EXECUTION_SET, "GET", r#""/{id}""#, "/executions/{id}", (McpExecutions, NotFound, Empty)),
    owned(NOTIFY, "GET", r#""/""#, Notifications, Listing, Empty),
    owned(NOTIFY, "GET", r#""/unread""#, Notifications, CallerScoped, Empty),
    owned_at(NOTIFY, "POST", "ApiPaths::notifications_relative(ApiPaths::NOTIFICATIONS_READ)", "/read", (Notifications, CallerScoped, Json(r#"{"ids":["$ID"]}"#))),
    owned_at(NOTIFY, "POST", "ApiPaths::notifications_relative(ApiPaths::NOTIFICATIONS_SEEN)", "/seen", (Notifications, CallerScoped, Json(r#"{"ids":["$ID"]}"#))),
    owned(NOTIFY, "POST", r#""/{id}/escalate""#, Notifications, NotFound, Json("{}")),
    owned_at(NOTIFY, "GET", "ApiPaths::notifications_relative(ApiPaths::NOTIFICATION_TARGET_ROUTE)", "/{notification_id}/target", (Notifications, NotFound, Empty)),
    owned(NOTIFY, "GET", r#""/streams""#, Notifications, CallerScoped, Empty),
    owned(NOTIFY, "GET", r#""/rules""#, Notifications, CallerScoped, Empty),
    owned(NOTIFY, "PUT", r#""/rules""#, Notifications, CallerScoped, Json(r#"{"rules":[]}"#)),
    owned_at(NOTIFY, "PUT", "devices::PUSH_TOKEN_ROUTE", "/push-token", (Notifications, CallerScoped, Json(r#"{"provider":"fcm","token":"sweep-push-token","client":{"platform":"android","os_version":"16","app_version":"1.0.0","app_id":"io.example.app"}}"#))),
    owned_at(NOTIFY, "DELETE", "devices::PUSH_TOKEN_ROUTE", "/push-token", (Notifications, CallerScoped, Empty)),
    owned(NOTIFY, "GET", r#""/subscriptions""#, Subscriptions, Listing, Empty),
    owned(NOTIFY, "POST", r#""/subscriptions""#, Subscriptions, Create, Json("{}")),
    owned(NOTIFY, "DELETE", r#""/subscriptions/{id}""#, Subscriptions, NotFound, Empty),
    owned_at(BRIDGE_NOTIFY, "GET", "at(ApiPaths::BRIDGE_NOTIFICATIONS)", "/bridge/notifications", (BridgeNotifications, Listing, Empty)),
    owned_at(BRIDGE_NOTIFY, "POST", "at(ApiPaths::BRIDGE_NOTIFICATIONS_READ)", "/bridge/notifications/read", (BridgeNotifications, CallerScoped, Json(r#"{"ids":["$ID"]}"#))),
    owned_at(BRIDGE_NOTIFY, "POST", "at(ApiPaths::BRIDGE_NOTIFICATIONS_SEEN)", "/bridge/notifications/seen", (BridgeNotifications, CallerScoped, Json(r#"{"ids":["$ID"]}"#))),
    owned_at(BRIDGE_NOTIFY, "POST", "at(ApiPaths::BRIDGE_NOTIFICATIONS_ESCALATE_ROUTE)", "/bridge/notifications/{id}/escalate", (BridgeNotifications, NotFound, Json("{}"))),
    owned_at(BRIDGE_NOTIFY, "GET", "at(ApiPaths::BRIDGE_NOTIFICATIONS_STREAMS)", "/bridge/notifications/streams", (BridgeNotifications, CallerScoped, Empty)),
    owned_at(BRIDGE_NOTIFY, "GET", "at(ApiPaths::BRIDGE_NOTIFICATIONS_SUBSCRIPTIONS)", "/bridge/notifications/subscriptions", (BridgeNotifications, CallerScoped, Empty)),
    owned_at(BRIDGE_NOTIFY, "POST", "at(ApiPaths::BRIDGE_NOTIFICATIONS_SUBSCRIPTIONS)", "/bridge/notifications/subscriptions", (BridgeNotifications, Create, Json("{}"))),
    owned_at(BRIDGE_NOTIFY, "DELETE", "at(ApiPaths::BRIDGE_NOTIFICATIONS_SUBSCRIPTION_ROUTE)", "/bridge/notifications/subscriptions/{id}", (BridgeNotifications, NotFound, Empty)),
    owned(BYOK, "GET", r#""/me/provider-credentials""#, ProviderCredentials, CallerScoped, Empty),
    owned_at(BYOK, "PUT", r#""/me/provider-credentials/{credential}""#, "/me/provider-credentials/byok", (ProviderCredentials, CallerScoped, Json(r#"{"api_key":"good-key","label":"stranger"}"#))),
    owned_at(BYOK, "DELETE", r#""/me/provider-credentials/{credential}""#, "/me/provider-credentials/byok", (ProviderCredentials, CallerScoped, Empty)),
    owned(BRAIN, "GET", r#""/facts""#, Brain, Listing, Empty),
    owned(BRAIN, "POST", r#""/facts""#, Brain, Create, Json("{}")),
    owned(BRAIN, "GET", r#""/facts/{id}""#, Brain, NotFound, Empty),
    owned(BRAIN, "GET", r#""/facts/{id}/timeline""#, Brain, NotFound, Empty),
    owned(BRAIN, "GET", r#""/facts/{id}/why""#, Brain, NotFound, Empty),
    owned(BRAIN, "POST", r#""/facts/{id}/confirm""#, Brain, NotFound, Empty),
    owned(BRAIN, "POST", r#""/facts/{id}/dispute""#, Brain, NotFound, Json(FACT_NOTE)),
    owned(BRAIN, "POST", r#""/facts/{id}/retract""#, Brain, NotFound, Json(FACT_NOTE)),
    owned(BRAIN, "POST", r#""/facts/{id}/erase""#, Brain, NotFound, Empty),
    owned(BRAIN, "POST", r#""/facts/{id}/pin""#, Brain, NotFound, Empty),
    owned(BRAIN, "POST", r#""/facts/{id}/unpin""#, Brain, NotFound, Empty),
    owned_at(BRAIN, "POST", r#""/disputes/{id}/resolve""#, "/disputes/8f14e45f-ceea-4e7a-9d3f-6a1e2b4c5d60/resolve", (Brain, NotFound, Json(r#"{"fact_id":"$ID","outcome":"dismissed"}"#))),
    owned(BRAIN, "PATCH", r#""/facts/{id}/fields""#, Brain, NotFound, Json(r#"{"fields":{}}"#)),
    owned_at(BRAIN, "GET", r#""/subjects/{kind}/{id}""#, "/subjects/{subject}", (Brain, Listing, Empty)),
    owned_at(CLIENTS, "GET", r#""/""#, "/clients", (OAuthClients, Listing, Empty)),
    owned_at(CLIENTS, "POST", r#""/""#, "/clients", (OAuthClients, Create, Json("{}"))),
    owned_at(CLIENTS, "GET", r#""/{client_id}""#, "/clients/{client_id}", (OAuthClients, NotFound, Empty)),
    owned_at(CLIENTS, "PUT", r#""/{client_id}""#, "/clients/{client_id}", (OAuthClients, NotFound, Json(r#"{"name":"taken over","redirect_uris":["https://attacker.invalid/cb"],"scopes":["user"]}"#))),
    owned_at(CLIENTS, "DELETE", r#""/{client_id}""#, "/clients/{client_id}", (OAuthClients, NotFound, Empty)),
    owned_at(CLIENTS_SET, "GET", r#""/clients""#, "/clients", (OAuthClients, Listing, Empty)),
    owned_at(CLIENTS_SET, "POST", r#""/clients""#, "/clients", (OAuthClients, Create, Json("{}"))),
    owned_at(CLIENTS_SET, "GET", r#""/clients/{client_id}""#, "/clients/{client_id}", (OAuthClients, NotFound, Empty)),
    owned_at(CLIENTS_SET, "PUT", r#""/clients/{client_id}""#, "/clients/{client_id}", (OAuthClients, NotFound, Json(r#"{"name":"taken over","redirect_uris":["https://attacker.invalid/cb"],"scopes":["user"]}"#))),
    owned_at(CLIENTS_SET, "DELETE", r#""/clients/{client_id}""#, "/clients/{client_id}", (OAuthClients, NotFound, Empty)),
    owned(SESSION, "GET", r#""/""#, Sessions, Listing, Empty),
    owned(REMOTE, "POST", r#""/remote""#, Sessions, Create, Json("{}")),
    owned(SESSION, "GET", r#""/{context_id}""#, Sessions, NotFound, Empty),
    owned(SESSION, "DELETE", r#""/{context_id}""#, Sessions, NotFound, Empty),
    owned(SESSION, "PUT", r#""/{context_id}/title""#, Sessions, NotFound, Json(SESSION_TITLE)),
    owned(SESSION, "PUT", r#""/{context_id}/archive""#, Sessions, NotFound, Json(SESSION_ARCHIVED)),
    owned(SESSION, "GET", r#""/{context_id}/stream""#, Sessions, NotFound, Empty),
    owned(SESSION, "POST", r#""/{context_id}/control""#, Sessions, NotFound, Json(CONTROL)),
    owned(SCHEDULE, "GET", r#""/schedules""#, Schedules, Listing, Empty),
    owned(SCHEDULE, "POST", r#""/schedules""#, Schedules, Create, Json(SCHEDULE_BODY)),
    owned(SCHEDULE, "GET", r#""/schedules/{schedule_id}""#, Schedules, NotFound, Empty),
    owned(SCHEDULE, "PUT", r#""/schedules/{schedule_id}""#, Schedules, NotFound, Json(SCHEDULE_BODY)),
    owned(SCHEDULE, "DELETE", r#""/schedules/{schedule_id}""#, Schedules, NotFound, Empty),
    owned(SCHEDULE, "PUT", r#""/schedules/{schedule_id}/pause""#, Schedules, NotFound, Json(SCHEDULE_PAUSED)),
    owned(SCHEDULE, "POST", r#""/schedules/{schedule_id}/run""#, Schedules, NotFound, Empty),
    owned(APPROVAL, "GET", r#""/""#, Approvals, Listing, Empty),
    owned(APPROVAL, "GET", r#""/{call_id}""#, Approvals, NotFound, Empty),
    owned(APPROVAL, "POST", r#""/{call_id}/decision""#, Approvals, NotFound, Json(DECISION)),
    free(DEVICE_SESSION, "POST", "at(ApiPaths::BRIDGE_SESSION_EVENTS_ROUTE)", DEVICE_SCOPED),
    free(DEVICE_SESSION, "GET", "at(ApiPaths::BRIDGE_SESSION_CONTROL)", DEVICE_SCOPED),
    free(DEVICE_SESSION, "POST", "at(ApiPaths::BRIDGE_SESSION_CONTROL_ACK)", DEVICE_SCOPED),
];
