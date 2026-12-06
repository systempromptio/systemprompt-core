//! `/api/v1/internal/*`: calls only a managed MCP server makes.
//!
//! `POST /api/v1/internal/links` signs a document download or upload link for
//! the user of the MCP call being served. The route takes no session: the
//! caller presents the proxy's hop token for that call in `x-mcp-hop`, and
//! [`verify_link_hop`] verifies it for the server the body names;
//! [`mint_verified`] takes the subject from its claims and re-checks the
//! subject's access to the target before signing. A missing, expired or foreign
//! hop token answers 401; a server that hosts no `documents` toolset (an upload
//! link also admits `issues`), or a subject who may not open the target,
//! answers 403.
//!
//! The route is throttled per verified subject: the hop is verified first,
//! then the server-and-user key is charged on the content subject rate, so the
//! managed servers, which all call from loopback, never share one budget. The
//! API mount builds that limiter and hands it to the route as a
//! [`SubjectChargeHandle`]; a request that reaches the handler without one is
//! refused `500` rather than served unthrottled. Unauthenticated requests are
//! bounded by the server-wide pre-auth address throttle and are logged at
//! debug only.
//!
//! [`internal_links_routes`] is the route set the `documents` member
//! contributes at `/api/v1/internal/links`: handler-verified by the MCP hop
//! token, with no router rate limit, in the internal-links role group (served
//! on every node that runs managed MCP servers, a worker included), mounted
//! while `files.documents.enabled` is on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use http::{HeaderMap, Method};
use systemprompt_extension::router::{
    ApiBase, ApiHttpError, BasePath, BodyLimit, RouteCondition, RouteLimits, RouteSet, RouteSpec,
    SubjectChargeHandle, SubjectRate,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, HandlerVerifier, MissingDependency, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_files::documents::{DocumentService, DocumentsHandlesSlot};
use systemprompt_identifiers::headers;
use systemprompt_manifest::services::ServicesView;
use systemprompt_models::api::{ApiError, ErrorCode};

use crate::http::DocumentsHttpSettings;
use crate::links::{LinkMintError, LinkMinter, LinkRequest, mint_verified, verify_link_hop};
use crate::tokens::DocumentLinkTokens;

const LINKS: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::McpHopToken),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the internal link route: the minter over the bound
/// document store, the link token authority, the open live services view
/// and the external URL of the member's [`DocumentsHttpSettings`].
#[derive(Debug, Clone)]
pub struct InternalLinksState {
    minter: Arc<LinkMinter>,
}

impl FromState for InternalLinksState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let handles = crate::resolved_handles(r)
            .map_err(|_unbound| MissingDependency::of::<DocumentsHandlesSlot>())?;
        let documents = handles
            .service
            .clone()
            .ok_or_else(MissingDependency::of::<Arc<DocumentService>>)?;
        Ok(Self {
            minter: Arc::new(LinkMinter {
                tokens: r.get::<Arc<DocumentLinkTokens>>()?,
                documents,
                uploads: Arc::clone(&handles.uploads),
                services: r.get::<ServicesView>()?,
                api_external_url: r
                    .get::<DocumentsHttpSettings>()?
                    .api_external_url
                    .to_string(),
            }),
        })
    }
}

#[must_use]
pub fn internal_links_routes() -> RouteSet {
    RouteSet::at::<InternalLinksState>(
        BasePath::Api(ApiBase::InternalLinks),
        RouteGroup::InternalLinks,
    )
    .subject_rate(SubjectRate::Content)
    .when(RouteCondition::DocumentsEnabled)
    .route(Method::POST, "/", issue_link, LINKS)
    .build()
}

async fn issue_link(
    State(state): State<InternalLinksState>,
    Extension(subject): Extension<SubjectChargeHandle>,
    request_headers: HeaderMap,
    Json(request): Json<LinkRequest>,
) -> Response {
    let Some(hop) = request_headers
        .get(headers::MCP_HOP)
        .and_then(|value| value.to_str().ok())
    else {
        return ApiHttpError::from(ApiError::new(
            ErrorCode::Unauthorized,
            "a link request must carry the hop token of the MCP call it serves",
        ))
        .into_response();
    };
    let claims = match verify_link_hop(&state.minter, hop, &request) {
        Ok(claims) => claims,
        Err(error) => {
            tracing::debug!(server = %request.server, error = %error, cause = ?std::error::Error::source(&error), "refused an unverified internal link request");
            return ApiHttpError::from(refusal(error)).into_response();
        },
    };
    if let Some(charge) = subject.charge()
        && let Err(throttled) =
            charge.charge(&format!("{}:{}", request.server, claims.identity.user_id))
    {
        return throttled.into_response();
    }
    match mint_verified(&state.minter, &claims, &request).await {
        Ok(link) => Json(link).into_response(),
        Err(error) => {
            tracing::warn!(server = %request.server, error = %error, cause = ?std::error::Error::source(&error), "refused an internal link request");
            ApiHttpError::from(refusal(error)).into_response()
        },
    }
}

fn refusal(error: LinkMintError) -> ApiError {
    let code = match &error {
        LinkMintError::Hop(_) => ErrorCode::Unauthorized,
        LinkMintError::NotHosted { .. }
        | LinkMintError::Anonymous
        | LinkMintError::Upload(_)
        | LinkMintError::Document(_) => ErrorCode::Forbidden,
        LinkMintError::UploadClosed { .. } => ErrorCode::ConflictError,
        LinkMintError::Signing(_) => {
            return ApiError::internal("the link could not be signed", error);
        },
    };
    ApiError::new(code, error.to_string())
}
