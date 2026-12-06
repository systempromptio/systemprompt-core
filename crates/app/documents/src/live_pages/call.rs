//! One tool call a live page asks for, run as the person viewing it, and the
//! one-shot approval of a write.
//!
//! The caller has already checked the viewer sees the document and read its
//! manifest. Then: the call's admission ([`super::admit`]), the viewer's
//! cache for a read, and the server's tool list as the viewer. A tool is a
//! read only when the operator's policy lists it in the server's `reads`
//! pinned to the input schema the server now lists, and the server says
//! `readOnlyHint: true` without `destructiveHint: true`; the server's hint
//! never makes a read on its own. A read runs without an approval only within
//! the policy's `reads_per_minute` for this viewer, document and server; past
//! it, and for every other tool, the call runs only on an approval of exactly
//! this call, which the call spends (`approval_required` without one).
//! Every call writes one audit row: outcome (`ok`, `cached` or the refusal
//! key), duration, input hash and admitting path (`read`, `approved`; null
//! when refused before it ran); a read whose row fails is refused. A denial
//! drops the viewer's cached reads from that server.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
// JSON: MCP-protocol boundary, a tool's arguments and result are schema-less.
use serde_json::{Map, Value};
use systemprompt_identifiers::{DocumentId, DocumentRevisionId};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::{
    ApprovalGrant, ApproveRequest, CallRequest, Capabilities, Freshness, LivePageCode, cache,
    input_hash,
};

use super::approval::spend_approval;
use super::{
    ApprovalKey, CallKey, CallPath, LivePageActor, LivePageRefusal, LivePageStore, LivePageTools,
    LivePages, ToolCallAudit, admit,
};

const OK: &str = "ok";
const CACHED: &str = "cached";
const APPROVAL_TTL_SECONDS: i64 = 120;
const WRITE: &str = "this tool changes things; the viewer approves each call";
const SPENT: &str = "this page used its reads for the minute; the viewer approves this call";

/// Everything one viewer's call on one page runs against.
#[derive(Clone, Copy)]
pub struct LivePageCall<'a> {
    pub live: &'a LivePages,
    pub store: &'a dyn LivePageStore,
    pub tools: &'a dyn LivePageTools,
    pub viewer: &'a AuthenticatedUser,
    pub session: Option<&'a RequestContext>,
    pub document: &'a DocumentId,
    pub manifest: Option<&'a Capabilities>,
}

impl<'a> LivePageCall<'a> {
    #[must_use]
    pub const fn actor(&self) -> LivePageActor<'a> {
        LivePageActor {
            user: self.viewer,
            session: self.session,
        }
    }
}

impl std::fmt::Debug for LivePageCall<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LivePageCall")
            .field("document", self.document)
            .finish_non_exhaustive()
    }
}

// JSON: MCP-protocol boundary, the call's arguments.
fn arguments(input: Option<&Value>) -> Result<Value, LivePageRefusal> {
    match input {
        None | Some(Value::Null) => Ok(Value::Object(Map::new())),
        Some(input @ Value::Object(_)) => Ok(input.clone()),
        Some(_) => Err(LivePageRefusal::new(
            LivePageCode::BadRequest,
            "`input` is a JSON object",
        )),
    }
}

async fn consents_admit(
    call: LivePageCall<'_>,
    server: &systemprompt_identifiers::McpServerId,
    tool: &systemprompt_identifiers::McpToolName,
) -> Result<(), LivePageRefusal> {
    let consents = call
        .store
        .list_consents(&call.viewer.id, call.document)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    admit(call.live, call.manifest, &consents, server, tool)
}

pub async fn approve(
    call: LivePageCall<'_>,
    request: &ApproveRequest,
    now: DateTime<Utc>,
) -> Result<ApprovalGrant, LivePageRefusal> {
    consents_admit(call, &request.server, &request.tool).await?;
    let input = arguments(request.input.as_ref())?;
    let id = format!(
        "{}{}",
        DocumentRevisionId::generate().as_str().replace('-', ""),
        DocumentRevisionId::generate().as_str().replace('-', "")
    );
    let expires_at = now + Duration::seconds(APPROVAL_TTL_SECONDS);
    let approval = ApprovalKey {
        id: id.clone(),
        call: CallKey {
            user: call.viewer.id.clone(),
            document: call.document.clone(),
            server: request.server.clone(),
            tool: request.tool.clone(),
            input_hash: input_hash(&input),
        },
    };
    call.store
        .insert_approval(&approval, expires_at)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    Ok(ApprovalGrant {
        approval: id,
        expires_at,
    })
}

// JSON: MCP-protocol boundary, the tool's result.
pub async fn run_call(
    call: LivePageCall<'_>,
    request: &CallRequest,
    now: DateTime<Utc>,
) -> Result<Value, LivePageRefusal> {
    let started = Instant::now();
    let answer = run(call, request, now).await;
    let outcome = match &answer {
        Ok((_, Served::Cached)) => CACHED,
        Ok((result, Served::Ran(_))) => result_outcome(result),
        Err(refused) => refused.refusal.code.as_str(),
    };
    let path = match &answer {
        Ok((_, Served::Cached)) => Some(CallPath::Read),
        Ok((_, Served::Ran(path))) => Some(*path),
        Err(refused) => refused.path,
    };
    let audit = ToolCallAudit {
        user: call.viewer.id.clone(),
        document: call.document.clone(),
        server: request.server.clone(),
        tool: request.tool.clone(),
        outcome,
        duration_ms: i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX),
        input_hash: arguments(request.input.as_ref())
            .ok()
            .map(|input| input_hash(&input)),
        path,
    };
    if let Err(error) = call.store.insert_tool_call(&audit).await {
        tracing::error!(
            %error,
            outcome,
            path = path.map_or("none", CallPath::as_str),
            "a live-page call ran but its audit row was not written"
        );
        if path == Some(CallPath::Read) {
            return Err(LivePageRefusal::internal(&error));
        }
    }
    answer
        .map(|(result, _)| result)
        .map_err(|refused| refused.refusal)
}

// JSON: MCP-protocol boundary, `isError` on the tool's result.
fn result_outcome(result: &Value) -> &'static str {
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        LivePageCode::ToolError.as_str()
    } else {
        OK
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Served {
    Cached,
    Ran(CallPath),
}

struct Refused {
    refusal: LivePageRefusal,
    path: Option<CallPath>,
}

impl From<LivePageRefusal> for Refused {
    fn from(refusal: LivePageRefusal) -> Self {
        Self {
            refusal,
            path: None,
        }
    }
}

// JSON: MCP-protocol boundary, the result and how it was served.
async fn run(
    call: LivePageCall<'_>,
    request: &CallRequest,
    now: DateTime<Utc>,
) -> Result<(Value, Served), Refused> {
    let arguments = arguments(request.input.as_ref())?;
    consents_admit(call, &request.server, &request.tool).await?;
    let key = CallKey {
        user: call.viewer.id.clone(),
        document: call.document.clone(),
        server: request.server.clone(),
        tool: request.tool.clone(),
        input_hash: input_hash(&arguments),
    };
    let freshness = Freshness::of(request.cache.as_ref());
    if freshness.serve_within_ms > 0
        && let Some(hit) = call
            .store
            .find_cached_call(&key)
            .await
            .map_err(|error| LivePageRefusal::internal(&error))?
            .filter(|hit| freshness.serves(hit.stored_at, now))
    {
        return Ok((cache::served(hit.result, hit.stored_at), Served::Cached));
    }
    let ran = in_session(call, request, &key, arguments, now).await;
    let (result, path) = match ran {
        Ok(ran) => ran,
        Err(error) => {
            if error.refusal.code.is_denial()
                && let Err(dropped) = call
                    .store
                    .delete_cached_calls(&key.user, &key.document, Some(&key.server))
                    .await
            {
                tracing::warn!(error = %dropped, "a denied call's cached results were not dropped");
            }
            return Err(error);
        },
    };
    let result = cache::stripped(result);
    if path == CallPath::Read
        && cache::storable(&result)
        && let Some(expires_at) = freshness.expiry(now)
        && let Err(error) = call.store.set_cached_call(&key, &result, expires_at).await
    {
        tracing::warn!(%error, "a page's read ran but was not cached");
    }
    Ok((result, Served::Ran(path)))
}

// JSON: MCP-protocol boundary, the call's result.
async fn in_session(
    call: LivePageCall<'_>,
    request: &CallRequest,
    key: &CallKey,
    arguments: Value,
    now: DateTime<Utc>,
) -> Result<(Value, CallPath), Refused> {
    let tools = call
        .tools
        .list_tools_as(call.actor(), &request.server)
        .await?;
    let Some(listed) = tools.iter().find(|tool| tool.name == request.tool) else {
        return Err(LivePageRefusal::new(
            LivePageCode::BlockedByPolicy,
            "the server lists no such tool for this viewer",
        )
        .into());
    };
    let read = call.live.reads(&request.server, listed);
    let budgeted = read
        && call
            .live
            .take_read(&call.viewer.id, call.document, &request.server, now);
    let path = if budgeted {
        CallPath::Read
    } else {
        spend_approval(call, request, key, if read { SPENT } else { WRITE }).await?;
        CallPath::Approved
    };
    call.tools
        .call_tool_as(call.actor(), &request.server, &request.tool, arguments)
        .await
        .map(|result| (result, path))
        .map_err(|refusal| Refused {
            refusal,
            path: Some(path),
        })
}
