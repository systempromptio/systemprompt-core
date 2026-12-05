//! A token gate that names the mark its verified requests carry lets a marked
//! request past the gate's inner user protection, and only a marked one: an
//! unmarked request meets the user protection, and a gate that names no mark
//! leaves the marked request to it too.

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use systemprompt_extension::router::TokenGateDecl;
use systemprompt_extension::{ContextKind, HandlerVerifier};

use super::{PLAIN_LIMITS, documents, get, mount, ok, send, spec};

const MARK_HEADER: &str = "x-probe-token";
const DOCUMENT: &str = "/api/v1/documents/doc-1";

#[derive(Clone)]
struct Verified;

async fn marking(mut request: Request, next: Next) -> Response {
    if request.headers().contains_key(MARK_HEADER) {
        request.extensions_mut().insert(Verified);
    }
    next.run(request).await
}

const fn gate() -> TokenGateDecl {
    TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::User)
}

fn marked() -> Request {
    Request::get(DOCUMENT)
        .header(MARK_HEADER, "verified")
        .body(Body::empty())
        .expect("valid request")
}

#[tokio::test]
async fn a_request_the_gate_marked_passes_the_inner_user_protection() {
    let set = documents()
        .token_gated_marking::<Verified, _, _>(gate(), |_state, request, next| {
            marking(request, next)
        })
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    let router = mount(set).await.expect("the marking gated set mounts");
    assert_eq!(
        send(router.clone(), marked()).await.status(),
        StatusCode::OK,
        "the marked request reaches the route without a user"
    );
    assert_eq!(
        send(router, get(DOCUMENT)).await.status(),
        StatusCode::UNAUTHORIZED,
        "an unmarked request meets the inner user protection"
    );
}

#[tokio::test]
async fn a_gate_that_names_no_mark_leaves_a_marked_request_to_the_user_protection() {
    let set = documents()
        .token_gated(gate(), |_state, request, next| marking(request, next))
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    let router = mount(set).await.expect("the gated set mounts");
    assert_eq!(
        send(router, marked()).await.status(),
        StatusCode::UNAUTHORIZED,
        "negative control: without the named mark nothing passes the user protection"
    );
}
