//! The bridge Drive feed under `/v1/bridge/drive/`: manifest, change feed,
//! blob download, commit, trash, move, presence and open proposals.
//!
//! Every route but `token` takes only the Drive sync token (audience
//! `bridge.drive_sync`, see `drive_token`) and answers 401 for anything else,
//! a plain bridge token included; `token` trades the bridge token for it. Blobs
//! are resolved through the document service, so a hash opens content only for
//! a caller who can view a document holding it. A commit is
//! `multipart/form-data` with a `meta` part (`DriveCommitMeta`) and a `blob`
//! part; an `If-Match` header names the base revision and must agree with
//! `meta.base_revision` when both are sent. A stale base answers 409 with the
//! head revision and its content hash.
//!
//! The Drive sync is a bearer client, so every route runs as an agent named
//! and attended from the bridge token's signed claims, on the `drive_sync`
//! channel, under the document's agent cap; a whole-file commit is a
//! `replace_content` write the agent access policy must allow, and may allow
//! for this channel alone. A trash is the `trash` capability on the same terms;
//! its `If-Match` names the revision the device last synced, and a newer head
//! answers 409 so a delete never discards an edit the device has not seen.
//!
//! [`drive_routes`] is the gateway route declaration the `files-http` member
//! contributes at its own built-in gateway prefixes: the gateway credential is
//! verified by each handler (the Drive sync token, or the bridge token on
//! `token`), the routes draw on the shared gateway traffic throttle with the
//! bearer window, so a device's Drive and inference requests spend one budget,
//! and every body is bounded at the configured document upload limit plus
//! slack. It is mounted while `files.documents.enabled` is on and the gateway
//! is composed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use systemprompt_documents::http::body_limit;
use systemprompt_documents::http::error::DocumentsResult;
use systemprompt_documents::http::headers::{hash_etag, none_match, range};
use systemprompt_extension::router::{
    BodyLimit, GatewayPath, GatewayRouteDecl, NamedBodyLimit, RouteCondition, RouteLimits,
    RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, HandlerVerifier, MissingDependency, RateLimit, Resolved,
    RouteGroup, SharedRateScope,
};
use systemprompt_files::documents::DocumentService;
use systemprompt_files::documents::agents::act_as;
use systemprompt_files::documents::service::parse_drive_cursor;
use systemprompt_identifiers::{ContentHash, TraceId};
use systemprompt_models::ApiPaths;
use systemprompt_models::api::ApiError;
use systemprompt_models::documents::{
    DriveChanges, DriveManifest, DriveProposal, DriveProposals, PresenceBeacon,
};
use systemprompt_traits::{DriveTokens, DynDriveTokens};

use self::commit::commit;
use self::token::device_user;
use crate::http::handles_of;

mod commit;
mod local;
mod token;

const DEFAULT_CHANGES: i64 = 500;

/// Router-scoped state of the bridge Drive routes: the document service,
/// and the Drive token view that trades and verifies sync tokens.
#[derive(Clone)]
pub struct DriveState {
    pub(super) service: Arc<DocumentService>,
    tokens: DynDriveTokens,
}

impl std::fmt::Debug for DriveState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriveState").finish_non_exhaustive()
    }
}

impl DriveState {
    #[must_use]
    pub fn new(service: Arc<DocumentService>, tokens: DynDriveTokens) -> Self {
        Self { service, tokens }
    }

    pub(super) fn tokens(&self) -> &dyn DriveTokens {
        self.tokens.as_ref()
    }
}

impl FromState for DriveState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let service = handles_of(r)?
            .service
            .clone()
            .ok_or_else(MissingDependency::of::<Arc<DocumentService>>)?;
        Ok(Self::new(service, r.get::<DynDriveTokens>()?))
    }
}

const DRIVE: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::GatewayTraffic).with_bearer_window(),
        body: BodyLimit::Named(NamedBodyLimit::DriveUpload),
    },
);

#[must_use]
pub fn drive_routes() -> GatewayRouteDecl {
    let routes = RouteSet::gateway::<DriveState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .named_limit(NamedBodyLimit::DriveUpload, |state| {
            body_limit(&state.service)
        })
        .when(RouteCondition::DocumentsEnabled)
        .when(RouteCondition::GatewayOperations)
        .route(
            Method::GET,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_MANIFEST),
            manifest,
            DRIVE,
        )
        .route(
            Method::GET,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_CHANGES),
            changes,
            DRIVE,
        )
        .route(
            Method::GET,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_BLOB_ROUTE),
            blob,
            DRIVE,
        )
        .route(
            Method::POST,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_COMMIT),
            commit,
            DRIVE,
        )
        .route(
            Method::POST,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_TRASH),
            local::trash,
            DRIVE,
        )
        .route(
            Method::POST,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_MOVE),
            local::move_document,
            DRIVE,
        )
        .route(
            Method::PUT,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_PRESENCE),
            presence,
            DRIVE,
        )
        .route(
            Method::POST,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_TOKEN),
            token::issue,
            DRIVE,
        )
        .route(
            Method::GET,
            ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_PROPOSALS),
            proposals,
            DRIVE,
        )
        .build();
    GatewayRouteDecl::new(routes).verified_by_handler()
}

async fn manifest(
    State(state): State<DriveState>,
    headers: HeaderMap,
) -> DocumentsResult<Json<DriveManifest>> {
    let (who, actor) = device_user(&state, &headers).await?;
    let trace = TraceId::generate();
    Ok(Json(
        act_as(actor, state.service.drive_manifest(&who, &trace)).await?,
    ))
}

#[derive(Debug, Deserialize)]
struct ChangesQuery {
    since: Option<String>,
    limit: Option<i64>,
}

async fn changes(
    State(state): State<DriveState>,
    headers: HeaderMap,
    Query(query): Query<ChangesQuery>,
) -> DocumentsResult<Json<DriveChanges>> {
    let (who, actor) = device_user(&state, &headers).await?;
    let trace = TraceId::generate();
    let since = query
        .since
        .as_deref()
        .filter(|since| !since.is_empty())
        .map(parse_drive_cursor)
        .transpose()?;
    let limit = query.limit.unwrap_or(DEFAULT_CHANGES);
    Ok(Json(
        act_as(
            actor,
            state.service.drive_changes(&who, since, limit, &trace),
        )
        .await?,
    ))
}

async fn blob(
    State(state): State<DriveState>,
    headers: HeaderMap,
    Path(sha256): Path<String>,
) -> DocumentsResult<Response> {
    let (who, actor) = device_user(&state, &headers).await?;
    let trace = TraceId::generate();
    let hash = ContentHash::try_new(sha256).map_err(ApiError::from)?;
    let tag = hash_etag(&hash);
    if none_match(&headers, &tag) {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    let read = act_as(
        actor,
        state
            .service
            .drive_blob(&who, &hash, range(&headers), &trace),
    )
    .await?;
    let status = if read.range.is_some() {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    let content_range = read.range.map(|served| served.content_range());
    let mut response = Response::new(Body::from_stream(read.body));
    *response.status_mut() = status;
    let out = response.headers_mut();
    out.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    out.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Ok(value) = HeaderValue::from_str(&tag) {
        out.insert(header::ETAG, value);
    }
    if let Some(value) = content_range.and_then(|value| HeaderValue::from_str(&value).ok()) {
        out.insert(header::CONTENT_RANGE, value);
    }
    Ok(response)
}

async fn presence(
    State(state): State<DriveState>,
    headers: HeaderMap,
    Json(beacon): Json<PresenceBeacon>,
) -> DocumentsResult<StatusCode> {
    let (who, actor) = device_user(&state, &headers).await?;
    let trace = TraceId::generate();
    act_as(actor, state.service.touch_presence(&who, beacon, &trace)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn proposals(
    State(state): State<DriveState>,
    headers: HeaderMap,
) -> DocumentsResult<Json<DriveProposals>> {
    let (who, actor) = device_user(&state, &headers).await?;
    let proposals = act_as(actor, state.service.open_proposals_for(&who)).await?;
    Ok(Json(DriveProposals {
        proposals: proposals
            .into_iter()
            .map(|p| DriveProposal {
                proposal_id: p.id,
                document_id: p.document_id,
                proposer_id: p.proposer_user_id,
                actor_kind: p.actor_kind,
                message: p.message,
                created_at: p.created_at,
            })
            .collect(),
    }))
}
