//! Tool-execution lookup.
//!
//! `GET /api/v1/mcp/executions/{id}` returns one execution's input
//! and output to the user it belongs to (or an admin). An execution owned by
//! another user answers exactly like a missing one, so ids cannot be probed.
//!
//! [`executions_routes`] is the route set the `mcp-http` member contributes:
//! authenticated, a user request context, the `mcp` rate scope and budget
//! and the default body limit, in the MCP-and-stream role group. Its base is
//! the member's reserved subtree nested in the kernel's `/api/v1/mcp`
//! namespace, beside the MCP proxy's `/{service_name}/...` routes. It is
//! mounted only while the kernel holds the MCP proxy backends, so it is absent
//! with the proxy.
//!
//! The ledger is the `ToolUsageRepository` the member builds in its provide
//! fn ([`crate::extension`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Extension, Path, State};
use axum::http::Method;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use std::sync::Arc;
use systemprompt_extension::router::{
    ApiBase, ApiHttpError, BasePath, BodyLimit, RouteCondition, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_identifiers::{McpExecutionId, McpServerId, McpToolName, UserId};
use systemprompt_mcp::repository::ToolUsageRepository;
use systemprompt_models::auth::UserType;
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::{ApiError, RequestContext};

use super::McpHttpRepositories;

#[derive(Debug, Serialize)]
pub struct ToolExecutionResponse {
    pub id: McpExecutionId,
    pub tool_name: McpToolName,
    pub server_name: McpServerId,
    pub server_endpoint: String,
    // JSON: MCP `tools/call` arguments — schema-less per tool.
    pub input: serde_json::Value,
    // JSON: MCP `tools/call` result — schema-less per tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<serde_json::Value>,
    pub status: String,
}

const EXECUTIONS: RouteSpec = RouteSpec::new(
    AuthzPolicy::authenticated(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::new("mcp", RateBudget::Mcp),
        body: BodyLimit::Default,
    },
);

#[derive(Clone, Debug)]
pub struct ExecutionsState {
    pub repo: Arc<ToolUsageRepository>,
}

impl FromState for ExecutionsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let repositories = r.get::<Arc<McpHttpRepositories>>()?;
        Ok(Self {
            repo: Arc::clone(&repositories.tool_usage),
        })
    }
}

#[must_use]
pub fn executions_routes() -> RouteSet {
    RouteSet::at::<ExecutionsState>(
        BasePath::Api(ApiBase::McpExecutions),
        RouteGroup::McpAndStream,
    )
    .when(RouteCondition::McpProxyBackends)
    .route(Method::GET, "/{id}", handle_get_execution, EXECUTIONS)
    .build()
}

pub fn executions_router(repo: Arc<ToolUsageRepository>) -> Router {
    Router::new()
        .route("/executions/{id}", get(handle_get_execution))
        .with_state(ExecutionsState { repo })
}

const fn reader_scope(req_ctx: &RequestContext) -> Option<&UserId> {
    match req_ctx.user_type() {
        UserType::Admin => None,
        _ => Some(req_ctx.user_id()),
    }
}

fn not_found() -> Response {
    ApiHttpError::not_found("Execution not found").into_response()
}

async fn handle_get_execution(
    Extension(req_ctx): Extension<RequestContext>,
    Path(raw_execution_id): Path<String>,
    State(state): State<ExecutionsState>,
) -> Response {
    let execution_id = match McpExecutionId::try_new(raw_execution_id) {
        Ok(id) => id,
        Err(error) => return ApiHttpError::from(ApiError::from(error)).into_response(),
    };
    if req_ctx.is_anonymous() {
        return not_found();
    }
    let execution = match state
        .repo
        .find_visible(&execution_id, reader_scope(&req_ctx))
        .await
    {
        Ok(Some(execution)) => execution,
        Ok(None) => return not_found(),
        Err(e) => {
            tracing::error!(execution_id = %execution_id, error = %e, "Failed to get execution");
            return ApiHttpError::internal("Failed to get execution", e).into_response();
        },
    };

    let input = match serde_json::from_str(&execution.input) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(execution_id = %execution_id, error = %e, "Invalid input JSON");
            return ApiHttpError::internal("Stored execution input is not valid JSON", e)
                .into_response();
        },
    };

    let output = execution.output.as_deref().and_then(|s| {
        serde_json::from_str(s)
            .map_err(|e| {
                tracing::warn!(
                    execution_id = %execution_id,
                    error = %e,
                    "Failed to parse execution output JSON"
                );
                e
            })
            .ok()
    });

    Json(ToolExecutionResponse {
        id: execution.mcp_execution_id,
        tool_name: execution.tool_name,
        server_endpoint: ApiPaths::mcp_server_endpoint(execution.server_name.as_str()),
        server_name: execution.server_name,
        input,
        output,
        status: execution.status.as_str().to_owned(),
    })
    .into_response()
}
