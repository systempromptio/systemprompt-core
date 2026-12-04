//! Fallback handler returning JSON 404s for unmatched API paths and static
//! content otherwise.
//!
//! A file the web dist holds under `/.well-known/` is
//! static content: routes the kernel mounts there match before the fallback,
//! so they keep precedence, and a well-known path with no dist file keeps the
//! JSON 404.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::State;
use axum::http::{HeaderMap, Method, Uri};
use axum::response::IntoResponse;
use std::path::Path;
use std::sync::Arc;
use systemprompt_config::AppPaths;
use systemprompt_models::api::ApiError;
use systemprompt_models::modules::ApiPaths;

use super::static_files::StaticContentState;
use crate::error::ApiHttpError;

pub(crate) async fn smart_fallback_handler(
    State(state): State<StaticContentState>,
    uri: Uri,
    method: Method,
    headers: HeaderMap,
    req_ctx: Option<axum::Extension<systemprompt_models::RequestContext>>,
) -> impl IntoResponse {
    let path = uri.path();

    if is_api_path(path) && !is_dist_well_known_file(&state, path) {
        return ApiHttpError::from(
            ApiError::not_found(format!("No route matches {method} {path}"))
                .with_path(path)
                .with_details(get_api_suggestions(path).join("; ")),
        )
        .into_response();
    }

    super::serve_static_content(State(state), uri, method, headers, req_ctx)
        .await
        .into_response()
}

fn is_dist_well_known_file(state: &StaticContentState, path: &str) -> bool {
    state
        .ctx
        .kernel()
        .state()
        .find::<Arc<AppPaths>>()
        .is_some_and(|paths| well_known_dist_file(paths.web().dist(), path))
}

#[must_use]
pub fn well_known_dist_file(dist_dir: &Path, path: &str) -> bool {
    let Some(relative) = path
        .strip_prefix(ApiPaths::WELLKNOWN_BASE)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    if relative.is_empty()
        || relative
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return false;
    }
    dist_dir
        .join(ApiPaths::WELLKNOWN_BASE.trim_start_matches('/'))
        .join(relative)
        .is_file()
}

pub fn is_api_path(path: &str) -> bool {
    path.starts_with(ApiPaths::API_BASE)
        || path.starts_with(ApiPaths::WELLKNOWN_BASE)
        || path.starts_with("/server/")
        || path.starts_with("/mcp/")
        || path.starts_with(ApiPaths::HEALTH_ROOT)
        || path.starts_with(ApiPaths::OPENAPI_BASE)
        || path.starts_with(ApiPaths::DOCS_BASE)
        || path.starts_with(ApiPaths::SWAGGER_BASE)
        || path.starts_with("/v1/")
        || path.starts_with("/auth/")
        || path.starts_with("/oauth/")
}

pub fn get_api_suggestions(path: &str) -> Vec<String> {
    if path.starts_with(ApiPaths::API_BASE) {
        vec![
            format!("{} - API discovery endpoint", ApiPaths::DISCOVERY),
            format!("{} - Health check", ApiPaths::HEALTH),
            format!(
                "{} - Core services (contexts, tasks, artifacts)",
                ApiPaths::CORE_BASE
            ),
            format!("{} - Agent registry", ApiPaths::AGENTS_REGISTRY),
            format!("{} - MCP server registry", ApiPaths::MCP_REGISTRY),
        ]
    } else if path.starts_with(ApiPaths::WELLKNOWN_BASE) {
        vec![
            format!("{} - OAuth metadata", ApiPaths::WELLKNOWN_OAUTH_SERVER),
            format!("{} - Agent card", ApiPaths::WELLKNOWN_AGENT_CARD),
        ]
    } else if path.contains("health") {
        vec![format!("{} - Health check endpoint", ApiPaths::HEALTH)]
    } else if path.contains("openapi") || path.contains("swagger") {
        vec![format!(
            "{} - API discovery (OpenAPI not yet available)",
            ApiPaths::DISCOVERY
        )]
    } else {
        vec![
            format!("{} - Start here for API discovery", ApiPaths::DISCOVERY),
            "/ - Frontend application".to_owned(),
        ]
    }
}
