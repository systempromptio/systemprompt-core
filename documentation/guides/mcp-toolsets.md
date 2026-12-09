# MCP toolsets: one server declared in YAML

A toolset is a named group of MCP tools compiled into a binary. A deployment in the services tree lists the toolsets it hosts and who may use each tool; core's generic host serves them. The server binary needs no `ServerHandler` of its own, no router code and no per-call authentication: it calls `serve`.

Implementation: the trait is `crates/domain/mcp/src/toolset/mod.rs`, the host is `crates/app/mcp-host/src/host/`, the `ToolsetSlot` contribution point is `crates/app/mcp-host/src/contract.rs` and `serve` is `crates/app/mcp-host/src/toolsets/serve.rs`. YAML types are in `crates/shared/models/src/mcp/toolset.rs`.

## What the host does on every request

1. **Authenticates** through `enforce_rbac_from_registry`: the bearer JWT (or proxy-verified identity) is checked against the server's `oauth` block, and the governance authz hook runs for the server. Each outcome goes to the contributed access recorders.
2. **`tools/list`** returns only the tools whose resolved access admits the caller, each naming the toolset that serves it under `toolset` in its `_meta` (a native engine groups deferred tools by it; see [deferred-tools.md](deferred-tools.md)).
3. **`tools/call`** refuses a tool outside the caller's access with an `invalid_request` error whose `data` is `{"reason": "forbidden", "tool": "<name>"}`, records a `forbidden` outcome, and never runs it. An allowed call records `used` and runs in the owning toolset through one `McpToolExecutor`. The executor records the execution and claims the intent.
4. **`get_info`** answers the deployment's `description` as the title, the default icons, the instructions of every hosted toolset joined in order, and the resources capability when any hosted toolset serves resources.

## Declaring a server

```yaml
mcp_servers:
  toolbox:
    server_type: internal
    binary: systemprompt-mcp-toolbox
    package: toolbox
    port: 5020
    enabled: true
    display_in_web: true
    removable: false
    description: Issue reports and platform administration
    tool_policy: allow
    oauth:
      required: true
      scopes: [user]
      audience: mcp
      client_id: null
    toolsets:
      - id: issues
      - id: admin
        access:
          scopes: [admin]
      - id: experimental
        enabled: false
    tools:
      grant_role:
        access:
          groups: [platform]
        tool_policy: prompt
```

- `toolsets[].id` names a toolset an admitted member contributes. `enabled` defaults to `true`. `access` is optional.
- `tools.<name>.access` narrows one tool. `tools.<name>.tool_policy` overrides the server's `tool_policy` for that tool in the signed bridge manifest; the server's value is still published under `*`.
- `description` and `removable` (default `true`) are part of the deployment.

### Access resolution

The most specific declaration wins:

1. the tool's own `tools.<name>.access`,
2. else the `access` of the toolset that serves the tool,
3. else the server's `oauth.scopes`, which RBAC has already enforced, so the tool is visible to every authenticated caller.

An `access` block is satisfied by **any** match: a held scope that implies a listed scope (`admin` implies `user`), a listed role in the token, or a listed group. Groups are read per request from the subject-attribute provider contributed for the `group` dimension. They are looked up only when a decision depends on one. With no such provider, no caller is in any group.

### Validation

| Check | Where | Result |
|---|---|---|
| `toolsets:` on an external server, an id listed twice, an empty id, an empty `access: {}` block | `Deployment::validate` (services load) | load error |
| an enabled internal server with neither `binary:` nor toolsets | startup validation | validation error |
| an enabled toolset id no admitted member contributes, on an enabled internal server with no `binary:` | building `ToolsetSlot` | composition refused: `UnregisteredToolsets` |
| a listed toolset id no admitted member contributes when the host starts | `serve` / `build_server` | start fails: `McpHostError::UnknownToolset` |
| a `tools:` entry no hosted toolset serves; two toolsets serving one tool name | `ToolsetServer::new` | start fails: `ToolsetHostError::UnhostedTool` / `DuplicateTool` |

## Writing a toolset

```rust
use async_trait::async_trait;
use systemprompt::identifiers::McpServerId;
use systemprompt::extension::prelude::*;
use systemprompt::mcp::host::{ToolsetBuildResult, ToolsetSlot};
use systemprompt::mcp::{CallToolResult, McpError, McpToolset, ToolsetCall};
use systemprompt::system::HostContext;

#[derive(Debug)]
struct AdminToolset { /* services the tools need */ }

#[async_trait]
impl McpToolset for AdminToolset {
    fn id(&self) -> &str { "admin" }

    fn instructions(&self) -> &'static str { "Platform administration. ..." }

    fn tools(&self) -> Vec<rmcp::model::Tool> { /* handler.tool_definition(..) per tool */ }

    async fn call(&self, call: ToolsetCall<'_>) -> Result<CallToolResult, McpError> {
        match call.request.name.as_ref() {
            "users_list" => call.executor.execute(&UsersList, call.request, call.context, call.client).await,
            other => Err(McpError::invalid_params(format!("Unknown tool: '{other}'"), None)),
        }
    }
}

fn build(host: &HostContext, server: &McpServerId) -> ToolsetBuildResult {
    Ok(Some(Box::new(AdminToolset { /* from host */ })))
}

// in the member's `Extension::contribute`:
// c.slot::<ToolsetSlot>().toolset("admin", build);
```

`ToolsetCall` carries the executor, the request, the authenticated `RequestContext`, the client profile and the verified hop token of the call. When `call` runs, the caller is already authenticated and admitted. `toolset(id, build)` takes a `fn(&HostContext, &McpServerId) -> ToolsetBuildResult`; two toolsets with one id refuse the slot build. A build function returns `Ok(None)` when the toolset is unavailable in this installation; it is skipped with a warning. An `Err` fails start.

A toolset that serves resources overrides `serves_resources`, `list_resources` and `read_resource`. `read_resource` answers `None` for a URI the toolset does not own, so the host asks the next toolset.

Core contributes three toolsets: `issues` (wrapping `IssuesMcpTools`), `documents` (wrapping `DocumentsMcpTools`) and `agent_settings` (wrapping `SettingsProposalTools`: `propose_settings_change`, always held for the signed-in person and applied only when that person allows it on `POST /api/v1/approvals/{call_id}/decision`). The libraries stay public for servers that compose them by hand.

### What a model reads from a result

A handler returns its typed output and a one-line summary. The output is sent whole as `structuredContent` to a client that takes it, and the text block a model reads is the summary followed by the output rendered compactly (`systemprompt_extension::mcp::model_text`): compact JSON with null fields, empty strings and empty arrays and objects left out, within a byte budget of 8 KiB (`MODEL_TEXT_BUDGET`). Override `McpToolHandler::model_text_budget` to change the budget for one tool; return `0` when the summary already says everything, and nothing is appended. A rendering over the budget drops trailing items of its largest arrays first (only when no array is left does it cut the text) and ends with a sentence naming how many items or bytes were left out and asking the caller to narrow the request. A client that negotiated the MCP Apps UI gets the summary alone beside its embedded resource, and a client that takes no structured content gets the whole output as text. For a list the model reads, for example:

```text
50 deals
{"deals":[{"id":"deal_01","name":"Acme renewal","stage":"proposal","value":12000},{"id":"deal_02","name":"Globex pilot","stage":"qualified"}]}
[30 more items not shown; narrow the request with a filter or a limit, or fetch one record by id.]
```

## The server binary

An enabled internal server with `toolsets:` and no `binary:` is hosted by the composed binary itself: the API spawns `admin mcp serve --server <id>`, which admits the composition against the profile the API granted it and serves the server's toolsets.

```rust
pub async fn serve(ctx: Arc<HostContext>, server_id: McpServerId) -> Result<(), McpHostError>
```

`HostContext::from_process_env(admit)` boots from the environment the API spawned the server with: the profile path, the database URLs, the public verification key set and the secrets the deployment grants under `secrets:`; `admit` is the composition's admission (`AdmitFn`), run once against that profile. It holds no signing key, so a toolset that needs a signed document link asks the API for it through `host.link_issuer(&server_id)?`, passing the call's hop token; the API signs only for a server that declares the `documents` toolset (an upload link also admits `issues`). Rebuild every MCP binary against the core the API runs.

`serve(host, server_id)` binds `127.0.0.1:<port:>` from the deployment. `serve_on(host, server_id, listener)` takes a listener the binary bound before a slow bring-up. `build_server(&host, &server_id)` returns the `ToolsetServer` for composing the router yourself.

The toolsets, access recorders and UI renderers a host serves are the built `ToolsetSlot`, `AccessRecorderSlot` and `UiSlot` of its admitted members: a member that is not composed, or is disabled in the profile, contributes nothing.

## Recording access

Core decides who may list and call; the installation chooses where outcomes are written. Implement `McpAccessRecorder` and contribute a factory to `systemprompt::mcp::contract::AccessRecorderSlot`:

```rust
use systemprompt::extension::prelude::*;
use systemprompt::mcp::contract::AccessRecorderSlot;
use systemprompt::mcp::host::{McpAccessEvent, McpAccessOutcome, McpAccessRecorder, SharedMcpAccessRecorder};

#[derive(Debug)]
struct AuditRecorder { db: std::sync::Arc<dyn systemprompt::traits::DatabaseHandle> }

#[async_trait]
impl McpAccessRecorder for AuditRecorder {
    async fn record(&self, event: McpAccessEvent<'_>) {
        // event.server, event.tool, event.user_id, event.outcome
        // (Authenticated | Used | Subscribed | Rejected { reason } | Forbidden { reason });
        // outcome.action() is "authenticated" | "used" | "subscribed" | "rejected" | "forbidden".
    }
}

// in the member's `Extension::contribute`; the factory runs once, against the resolved state:
// c.slot::<AccessRecorderSlot>().recorder(|r: &Resolved<'_>| -> Result<SharedMcpAccessRecorder, FactoryError> {
//     Ok(std::sync::Arc::new(AuditRecorder { db: r.db() }))
// });
```

Recording is best-effort: `record` returns nothing, so a failed audit write cannot fail the call. For `tools/list` and resource requests, `event.tool` is the method name (`tools/list`, `resources/list`, `resources/read`). An opened event stream is recorded as `Subscribed` with the event type as `event.tool`; it is never a tool execution.

## Events

A toolset can declare event types and publish events (MCP Events, SEP-3415, an extension of protocol `2026-07-28`). The host then declares `capabilities.extensions["io.modelcontextprotocol/events"]` in `server/discover` and serves:

- `events/list`: the event types the caller may use, each with `delivery: ["push"]`, its `inputSchema` and its `payloadSchema`.
- `events/stream`: a request that stays open and carries `notifications/events/active`, `event`, `heartbeat`, `error` and `terminated`. Every notification carries the request id in `_meta["io.modelcontextprotocol/subscriptionId"]`.

Poll and webhook delivery are not served.

### Declaring and publishing

```rust
use systemprompt::identifiers::McpEventKey;
use systemprompt::mcp::host::McpEventPublisher;
use systemprompt::models::mcp::{EventAudience, EventSubscription, ToolsetEvent, ToolsetEventType};

#[async_trait]
impl McpToolset for HelpdeskToolset {
    // id, tools and call as above.

    fn event_types(&self) -> Vec<ToolsetEventType> {
        vec![ToolsetEventType {
            name: "ticket.created".to_owned(),
            description: "Fires when a helpdesk ticket is created".to_owned(),
            input_schema: team_schema(),
            payload_schema: ticket_schema(),
        }]
    }

    fn validate_subscription(&self, subscription: &EventSubscription<'_>) -> Result<(), McpError> {
        // Refuse arguments the type cannot honour: McpError::invalid_params(..).
        Ok(())
    }

    fn accepts(&self, subscription: &EventSubscription<'_>, event: &ToolsetEvent) -> bool {
        // Decide per event whether this subscription's arguments match it.
        subscription.arguments.get("team") == event.data.get("team")
    }
}

// Built in the toolset factory, or anywhere that shares the database.
let publisher = McpEventPublisher::new(host.mcp_event_repository().clone(), server.clone());
let key = McpEventKey::new(format!("ticket:{ticket_id}:created"));
publisher.publish("ticket.created", &key, &EventAudience::User(owner), data).await?;
```

`EventAudience::Everyone` reaches every permitted subscriber of the type. `EventAudience::User` reaches that person's streams only. The publisher need not run in the server's process: a webhook route in the API can publish, and the server's open streams are woken through the database. An extension's router finds the repository in its context, `ctx.dependencies().get::<McpEventRepository>()`, and the API's own code reads `AppContext::mcp_event_repository()`.

The key names the occurrence in the publisher's own terms: the source record and what happened to it. Publishing a key that is already stored for the same event type returns the stored event, with the same `eventId` and cursor, and wakes no stream, so a webhook delivered twice or two polls that overlap produce one event. A key is remembered for as long as its event is retained.

An event's `data` is at most 64 KiB when serialised (`MAX_EVENT_DATA_BYTES`). A larger one is refused with `McpDomainError::EventTooLarge` and nothing is stored. Publish a reference to a large record, not the record.

An event type whose `inputSchema` annotates a property with `x-mcp-header` fails the server's start. The host validates no `Mcp-Param-*` headers.

### Who receives what

An event type is granted to the callers its toolset's `access` admits, falling back to the server's `oauth.scopes`. A type the caller may not use is absent from `events/list`, and opening its stream is `Forbidden` (`-32024`). An unknown type is `NotFound` (`-32023`), invalid arguments are `-32602`, and a caller at the stream cap is `ResourceExhausted` (`-32025`) with `data.max`. None of these opens a stream.

Access is judged when the stream opens and again on every heartbeat, against the services configuration and group membership current then. A caller who loses access receives `notifications/events/terminated` with `Forbidden`.

The caller is attested when the stream opens, before a slot is taken: an inactive account or a revoked session is refused with `Forbidden` (`-32024`) and the reason `Credential no longer valid`, even while the API edge still holds the credential as valid. The heartbeat re-attests the caller: the account must still be active and the session its credential belongs to must not have been revoked. A caller who fails receives `notifications/events/terminated` with `Forbidden` and the reason `Credential no longer valid`. When the attestation cannot be read, the stream closes with its result and the subscriber reconnects.

### Cursors and replay

The cursor is an opaque string. `events/stream` with no cursor starts at the newest event. With a cursor it replays every later event the caller may see, with the same `eventId` each time, then continues live. `maxAgeMs` moves the start forward to that age. When the start cannot be honoured (an unreadable cursor, or events already past retention or `maxAgeMs`), the stream still opens and `notifications/events/active` reports `truncated: true`.

Published events are kept for 24 hours by default. The `mcp_session_cleanup` job prunes them; its `event_retention_hours` parameter changes the window.

### Limits

The `mcp_events:` profile block bounds every stream:

| Field | Default | Meaning |
|---|---|---|
| `heartbeat_secs` | 30 | The interval granted when the subscriber suggests none, and the ceiling for one it suggests. Held between 5 and 60. |
| `max_stream_lifetime_secs` | 3600 | The host closes the stream with its result after this long. The subscriber reconnects from its cursor with a current credential. |
| `max_streams_per_user` | 32 | Open streams one person may hold on one server. |
| `max_streams_per_service_account` | 256 | Open streams one service account may hold on one server. A service account holds one stream for each automation it owns, so it is counted against this cap and not the person's. The host reads the account's kind when it attests the caller, so a service account is counted as one whatever roles its credential carries; a credential carrying only service scopes is counted the same way. |

The API proxy forwards `Mcp-Method` and `Mcp-Name` to the server and applies no timeout to an open stream. It authenticates a request when it starts and tells the server when the presented credential expires. The server closes the stream with its result at that moment or at the maximum lifetime, whichever comes first, so a stream never outlives the credential that opened it.

### The demo toolset

`demo-events` serves no tools and publishes `tick` once a minute. Host it to exercise a client end to end:

```yaml
toolsets:
  - id: demo-events
```

Its subscription argument `every` (minutes, default 1) keeps only the ticks whose minute it divides.
