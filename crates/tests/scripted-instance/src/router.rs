//! The instance's router: every route a device calls, the product routes a
//! test mounts beside them, a layer that records each request before its
//! handler runs, and a fallback that records and refuses the rest.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, patch, post, put};
use systemprompt_models::ApiPaths;

use crate::record::{RecordedBody, Route};
use crate::routes::{
    self, approvals, attach, auth, brain, consumer, decisions, documents, drive, hooks, manage,
    model, notify, person, release, schedules, session_manage, sessions, sync,
};
use crate::state::{Arrival, InstanceState};

const BODY_LIMIT: usize = 64 * 1024 * 1024;

pub(crate) fn router(state: Arc<InstanceState>, mounted: Vec<Router>) -> Router {
    mounted
        .into_iter()
        .fold(routes().with_state(Arc::clone(&state)), |served, extra| {
            served.merge(extra)
        })
        .fallback(unrouted)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state, record))
}

fn routes() -> Router<Arc<InstanceState>> {
    Router::new()
        .route(ApiPaths::HEALTH, get(auth::health))
        .route(ApiPaths::WELLKNOWN_BRIDGE, get(auth::discovery))
        .route(ApiPaths::BRIDGE_AUTH_CAPABILITIES, get(auth::capabilities))
        .route(
            ApiPaths::BRIDGE_DEVICE_LINK_FALLBACK,
            get(auth::device_link),
        )
        .route(ApiPaths::BRIDGE_AUTH_SESSION_PAT, post(auth::code_to_pat))
        .route(ApiPaths::BRIDGE_AUTH_SESSION, post(auth::code_to_session))
        .route(ApiPaths::BRIDGE_AUTH_PAT, post(auth::pat_to_session))
        .route(ApiPaths::BRIDGE_WHOAMI, get(auth::whoami))
        .route(ApiPaths::BRIDGE_PUBKEY, get(sync::pubkey))
        .route(ApiPaths::BRIDGE_MANIFEST, get(sync::manifest))
        .route(ApiPaths::GATEWAY_MODELS, get(sync::models))
        .route(ApiPaths::BRIDGE_PROFILE, get(sync::profile))
        .route(ApiPaths::BRIDGE_HEARTBEAT, post(sync::heartbeat))
        .route(ApiPaths::BRIDGE_AUTH_OAUTH_CLIENT, post(hooks::client))
        .route(ApiPaths::OAUTH_TOKEN, post(hooks::token))
        .route(ApiPaths::OAUTH_REVOKE, post(person::revoke))
        .route(ApiPaths::PUBLIC_HOOKS_TRACK, post(hooks::track))
        .route(ApiPaths::PUBLIC_HOOKS_GOVERN, post(hooks::govern))
        .route(ApiPaths::PUBLIC_HOOKS_DECISIONS, get(decisions::list))
        .route(ApiPaths::GATEWAY_MESSAGES, post(model::messages))
        .route(ApiPaths::GATEWAY_CHAT_COMPLETIONS, post(model::chat))
        .route(ApiPaths::BRIDGE_DEVICE, post(consumer::enrol))
        .route(
            ApiPaths::BRIDGE_PLUGIN_FILE_ROUTE,
            get(consumer::plugin_file),
        )
        .route(ApiPaths::CONSUMER_BUNDLE_ROUTE, get(consumer::plan))
        .route(ApiPaths::CONSUMER_RECEIPTS, post(consumer::receipt))
        .route(
            ApiPaths::CONSUMER_SESSION_BINDINGS,
            post(consumer::session_binding),
        )
        .route(ApiPaths::DOCUMENTS, get(drive::documents))
        .route(ApiPaths::DOCUMENT_PEOPLE, get(documents::people))
        .route(ApiPaths::DOCUMENT_IMPORT, post(manage::import))
        .route(
            ApiPaths::DOCUMENT_ROUTE,
            get(documents::read)
                .patch(manage::update)
                .delete(manage::trash),
        )
        .route(ApiPaths::DOCUMENT_UNTRASH_ROUTE, post(manage::untrash))
        .route(ApiPaths::DOCUMENT_CONTENT_ROUTE, get(manage::content))
        .route(ApiPaths::DOCUMENT_READ_ROUTE, get(documents::outline))
        .route(
            ApiPaths::DOCUMENT_COMMENT_RESOLVE_ROUTE,
            post(documents::resolve),
        )
        .route(
            ApiPaths::DOCUMENT_COMMENT_REOPEN_ROUTE,
            post(documents::reopen),
        )
        .route(
            ApiPaths::DOCUMENT_COMMENTS_ROUTE,
            get(documents::comments).post(documents::comment),
        )
        .route(
            ApiPaths::DOCUMENT_FOLDERS,
            get(drive::folders).post(manage::create_folder),
        )
        .route(
            ApiPaths::DOCUMENT_FOLDER_ROUTE,
            patch(manage::update_folder).delete(manage::delete_folder),
        )
        .route(ApiPaths::BRIDGE_DRIVE_TOKEN, post(drive::token))
        .route(ApiPaths::BRIDGE_DRIVE_MANIFEST, get(drive::manifest))
        .route(ApiPaths::BRIDGE_DRIVE_CHANGES, get(drive::changes))
        .route(ApiPaths::BRIDGE_DRIVE_BLOB_ROUTE, get(drive::blob))
        .route(ApiPaths::BRIDGE_DRIVE_COMMIT, post(drive::commit))
        .route(ApiPaths::BRIDGE_DRIVE_TRASH, post(drive::trash))
        .route(ApiPaths::BRIDGE_DRIVE_MOVE, post(drive::move_document))
        .route(ApiPaths::SESSIONS, get(sessions::list))
        .route(
            ApiPaths::SESSION_ROUTE,
            get(sessions::read).delete(session_manage::remove),
        )
        .route(ApiPaths::SESSION_TITLE_ROUTE, put(session_manage::rename))
        .route(
            ApiPaths::SESSION_ARCHIVE_ROUTE,
            put(session_manage::archive),
        )
        .route(ApiPaths::SESSION_STREAM_ROUTE, get(sessions::stream))
        .route(ApiPaths::SESSION_CONTROL_ROUTE, post(sessions::control))
        .route(ApiPaths::SESSIONS_REMOTE, post(sessions::start_remote))
        .route(ApiPaths::SESSION_MODES, get(sessions::modes))
        .route(
            ApiPaths::SESSION_SCHEDULES,
            get(schedules::list).post(schedules::create),
        )
        .route(
            ApiPaths::SESSION_SCHEDULE_ROUTE,
            get(schedules::one)
                .put(schedules::update)
                .delete(schedules::remove),
        )
        .route(
            ApiPaths::SESSION_SCHEDULE_PAUSE_ROUTE,
            put(schedules::pause),
        )
        .route(ApiPaths::SESSION_SCHEDULE_RUN_ROUTE, post(schedules::run))
        .route(ApiPaths::APPROVALS, get(approvals::pending))
        .route(ApiPaths::APPROVAL_ROUTE, get(approvals::one))
        .route(ApiPaths::APPROVAL_DECISION_ROUTE, post(approvals::decide))
        .route(ApiPaths::NOTIFICATIONS, get(notify::feed))
        .route(ApiPaths::NOTIFICATIONS_READ, post(notify::mark_read))
        .route(ApiPaths::NOTIFICATION_TARGET_ROUTE, get(notify::target))
        .route(ApiPaths::NOTIFICATIONS_SEEN, post(notify::mark_seen))
        .route(ApiPaths::BRIDGE_NOTIFICATIONS, get(notify::feed))
        .route(ApiPaths::BRIDGE_NOTIFICATIONS_READ, post(notify::mark_read))
        .route(ApiPaths::BRIDGE_NOTIFICATIONS_SEEN, post(notify::mark_seen))
        .route(ApiPaths::BRIDGE_LATEST, get(release::latest))
        .route(ApiPaths::BRIDGE_DOWNLOAD_ROUTE, get(release::download))
        .route(ApiPaths::HARNESS_LATEST, get(release::harness_latest))
        .route(
            ApiPaths::HARNESS_DOWNLOAD_ROUTE,
            get(release::harness_download),
        )
        .route(
            ApiPaths::NOTIFICATIONS_PUSH_TOKEN,
            put(notify::register).delete(notify::revoke),
        )
        .route(ApiPaths::BRAIN_FACTS, get(brain::facts).post(brain::enter))
        .route(ApiPaths::BRAIN_FACT_ROUTE, get(brain::fact))
        .route(
            ApiPaths::BRAIN_FACT_ACTION_ROUTE,
            get(brain::fact_action)
                .post(brain::fact_action)
                .patch(brain::fact_action),
        )
        .route(
            ApiPaths::BRAIN_PROPOSALS,
            get(brain::proposals).post(brain::propose),
        )
        .route(ApiPaths::BRAIN_PROPOSAL_ACTION_ROUTE, post(brain::decide))
        .route(ApiPaths::AGENTS_REGISTRY, get(attach::agents))
        .route(ApiPaths::UPLOADS, post(attach::open))
        .route(ApiPaths::UPLOAD_PART_ROUTE, put(attach::put_part))
        .route(ApiPaths::UPLOAD_COMPLETE_ROUTE, post(attach::complete))
}

async fn record(State(state): State<Arc<InstanceState>>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, BODY_LIMIT).await else {
        return routes::refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "the request body is over the scripted instance's limit",
        );
    };
    let recorded = if bytes.is_empty() {
        RecordedBody::Empty
    } else {
        serde_json::from_slice(&bytes).map_or_else(
            |_not_json| RecordedBody::Bytes(bytes.to_vec()),
            RecordedBody::Json,
        )
    };
    let path = parts.uri.path().to_owned();
    let wants_turn =
        Route::of(&path).is_model_call() && routes::holds_model_credential(&state, &parts.headers);
    let admitted = state.admit(
        Arrival {
            method: parts.method.clone(),
            path,
            query: parts.uri.query().map(str::to_owned),
            headers: parts.headers.clone(),
            body: recorded,
        },
        wants_turn,
    );
    let mut request = Request::from_parts(parts, Body::from(bytes));
    request.extensions_mut().insert(admitted);
    next.run(request).await
}

async fn unrouted() -> Response {
    routes::refuse(
        StatusCode::NOT_FOUND,
        "the scripted instance does not serve this route",
    )
}
