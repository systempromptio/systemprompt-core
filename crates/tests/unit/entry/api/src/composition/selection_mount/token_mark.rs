//! A token gate that names the mark its verified requests carry lets a marked
//! request past the gate's inner user protection, and only a marked one: an
//! unmarked request meets the user protection, and a gate that names no mark
//! leaves the marked request to it too. The mark is sealed to its gate's
//! verifier: a request carrying any other extension gets no bypass, and a gate
//! whose verifier is not the one its mark is sealed to does not mount. A
//! marked request to a route with path parameters is routed once, so the
//! handler extracts each parameter once, and a mark already on the request
//! before the gate runs is removed.

use axum::body::Body;
use axum::extract::{Path, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use systemprompt_api::services::middleware::MountError;
use systemprompt_extension::router::{
    RouteSet, RouteSetBuilder, RouteSpec, TokenGateDecl, UploadTokenMark,
};
use systemprompt_extension::{ContextKind, HandlerVerifier, RouteGroup};

use super::{
    PLAIN_LIMITS, ProbeState, UPLOAD_VERIFIED, UPLOADS, documents, get, mount, ok, send, spec,
};

const MARK_HEADER: &str = "x-probe-token";
const UPLOAD: &str = "/api/v1/uploads/up-1";
const PART: &str = "/api/v1/uploads/up-1/parts/3";

#[derive(Clone)]
struct Verified;

type Mark = UploadTokenMark<Verified>;

async fn marking(mut request: Request, next: Next) -> Response {
    if request.headers().contains_key(MARK_HEADER) {
        request.extensions_mut().insert(UploadTokenMark(Verified));
    }
    next.run(request).await
}

async fn unsealed(mut request: Request, next: Next) -> Response {
    if request.headers().contains_key(MARK_HEADER) {
        request.extensions_mut().insert(Verified);
    }
    next.run(request).await
}

fn uploads() -> RouteSetBuilder<ProbeState> {
    RouteSet::at::<ProbeState>(UPLOADS, RouteGroup::ContentAndMisc)
}

const fn upload_spec() -> RouteSpec {
    RouteSpec::new(UPLOAD_VERIFIED, ContextKind::HandlerResolved, PLAIN_LIMITS)
}

const fn gate() -> TokenGateDecl {
    TokenGateDecl::user(HandlerVerifier::DocumentUploadToken, ContextKind::User)
}

async fn part(Path((upload, part)): Path<(String, u32)>) -> String {
    format!("{upload}:{part}")
}

fn marked(uri: &str) -> Request {
    Request::get(uri)
        .header(MARK_HEADER, "verified")
        .body(Body::empty())
        .expect("valid request")
}

#[tokio::test]
async fn a_request_the_gate_marked_passes_the_inner_user_protection() {
    let set = uploads()
        .token_gated_marking::<Mark, _, _>(gate(), |_state, request, next| marking(request, next))
        .route(http::Method::GET, "/{id}", ok, upload_spec())
        .build();
    let router = mount(set).await.expect("the marking gated set mounts");
    assert_eq!(
        send(router.clone(), marked(UPLOAD)).await.status(),
        StatusCode::OK,
        "the marked request reaches the route without a user"
    );
    assert_eq!(
        send(router, get(UPLOAD)).await.status(),
        StatusCode::UNAUTHORIZED,
        "an unmarked request meets the inner user protection"
    );
}

#[tokio::test]
async fn a_marked_request_to_a_route_with_path_parameters_extracts_them_once() {
    let set = uploads()
        .token_gated_marking::<Mark, _, _>(gate(), |_state, request, next| marking(request, next))
        .route(
            http::Method::PUT,
            "/{upload_id}/parts/{part}",
            part,
            upload_spec(),
        )
        .build();
    let router = mount(set).await.expect("the marking gated set mounts");
    let put = |marked: bool| {
        let request = Request::put(PART);
        let request = if marked {
            request.header(MARK_HEADER, "verified")
        } else {
            request
        };
        request.body(Body::empty()).expect("valid request")
    };
    let response = send(router.clone(), put(true)).await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "the marked request reaches the handler with its two path parameters"
    );
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body reads");
    assert_eq!(
        &body[..],
        b"up-1:3",
        "the handler receives each parameter once"
    );
    assert_eq!(
        send(router, put(false)).await.status(),
        StatusCode::UNAUTHORIZED,
        "negative control: the unmarked request meets the inner user protection"
    );
}

#[tokio::test]
async fn a_mark_present_before_the_gate_runs_is_removed() {
    let set = uploads()
        .token_gated_marking::<Mark, _, _>(gate(), |_state, request, next| marking(request, next))
        .route(http::Method::GET, "/{id}", ok, upload_spec())
        .build();
    let router = mount(set).await.expect("the marking gated set mounts");
    let mut forged = get(UPLOAD);
    forged.extensions_mut().insert(UploadTokenMark(Verified));
    assert_eq!(
        send(router, forged).await.status(),
        StatusCode::UNAUTHORIZED,
        "only the gate's own verification sets the mark"
    );
}

#[tokio::test]
async fn a_gate_that_names_no_mark_leaves_a_marked_request_to_the_user_protection() {
    let set = uploads()
        .token_gated(gate(), |_state, request, next| marking(request, next))
        .route(http::Method::GET, "/{id}", ok, upload_spec())
        .build();
    let router = mount(set).await.expect("the gated set mounts");
    assert_eq!(
        send(router, marked(UPLOAD)).await.status(),
        StatusCode::UNAUTHORIZED,
        "negative control: without the named mark nothing passes the user protection"
    );
}

#[tokio::test]
async fn a_request_carrying_another_extension_gets_no_bypass() {
    let set = uploads()
        .token_gated_marking::<Mark, _, _>(gate(), |_state, request, next| unsealed(request, next))
        .route(http::Method::GET, "/{id}", ok, upload_spec())
        .build();
    let router = mount(set).await.expect("the marking gated set mounts");
    assert_eq!(
        send(router, marked(UPLOAD)).await.status(),
        StatusCode::UNAUTHORIZED,
        "only the sealed mark passes; the bare payload type is not the mark"
    );
}

#[tokio::test]
async fn a_mark_sealed_to_another_verifier_does_not_mount() {
    let set = documents()
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .token_gated_marking::<Mark, _, _>(
            TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::User),
            |_state, request, next| marking(request, next),
        )
        .build();
    let outcome = mount(set).await;
    assert!(
        matches!(&outcome, Err(MountError::TokenGateUnbound { .. })),
        "an upload mark on a download gate is refused: {outcome:?}"
    );
}
