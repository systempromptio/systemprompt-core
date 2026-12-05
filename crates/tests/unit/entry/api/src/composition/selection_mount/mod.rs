//! Each word a route set selects is applied by the enumerating mount: a
//! request through a real mount of a forged core set fails when the mount
//! drops the set's protection layer, token gate, response contract or named
//! body limit; the per-route step-up and the provided-value condition are
//! proved the same way (`step_up_and_provided`), and so are the two layers
//! that read the request context (`request_context`) and the mark a token
//! gate's verified requests carry (`token_mark`).

use std::net::SocketAddr;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use systemprompt_api::services::middleware::{MountError, mount_admitted};
use systemprompt_api::services::server::routes::Composed;
use systemprompt_extension::admitted::AdmittedParts;
use systemprompt_extension::reserved::{
    PrivilegedShape, ReservationParts, Reservations, ReservedPath,
};
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, BodyLimit, NamedBodyLimit, ResponseContract,
    RouteLimits, RouteSet, RouteSetBuilder, RouteShape, RouteSpec, TokenGateDecl,
};
use systemprompt_extension::{
    Admitted, AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RouteGroup,
};
use tower::ServiceExt;

use super::admitted_mount::{kernel, layers};
use super::forge::{PLAIN_LIMITS, ProbeState, ok, routed};

mod request_context;
mod step_up_and_provided;
mod token_mark;

const DOCUMENTS: BasePath = BasePath::Api(ApiBase::Documents);
const FOLDERS: BasePath = BasePath::Api(ApiBase::DocumentFolders);
const UPLOADS: BasePath = BasePath::Api(ApiBase::Uploads);
const OWNER: &str = "files-http";
const GATE_HEADER: &str = "x-probe-gate";
const CONTRACT_HEADER: &str = "x-probe-contract";
const NAMED_LIMIT_BYTES: usize = 8;

const NAMED_LIMITS: RouteLimits = RouteLimits {
    rate: PLAIN_LIMITS.rate,
    body: BodyLimit::Named(NamedBodyLimit::DocumentContent),
};

const VERIFIED: AuthzPolicy = AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken);

const UPLOAD_VERIFIED: AuthzPolicy =
    AuthzPolicy::handler_verified(HandlerVerifier::DocumentUploadToken);

const PATHS: &[ReservedPath] = &[
    ReservedPath::prefix(OWNER, DOCUMENTS.path()),
    ReservedPath::prefix(OWNER, FOLDERS.path()),
    ReservedPath::prefix(OWNER, UPLOADS.path()),
];

const SHAPES: &[PrivilegedShape] = &[
    PrivilegedShape {
        owner: OWNER,
        base: BaseRef::Path(DOCUMENTS),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::HandlerVerified(HandlerVerifier::DocumentDownloadToken),
        shape: RouteShape {
            policy: VERIFIED,
            context: ContextKind::HandlerResolved,
            limits: PLAIN_LIMITS,
        },
        routes: None,
    },
    PrivilegedShape {
        owner: OWNER,
        base: BaseRef::Path(DOCUMENTS),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: RouteShape {
            policy: VERIFIED,
            context: ContextKind::HandlerResolved,
            limits: NAMED_LIMITS,
        },
        routes: None,
    },
    PrivilegedShape {
        owner: OWNER,
        base: BaseRef::Path(FOLDERS),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::HandlerVerified(HandlerVerifier::DocumentDownloadToken),
        shape: RouteShape {
            policy: VERIFIED,
            context: ContextKind::HandlerResolved,
            limits: PLAIN_LIMITS,
        },
        routes: None,
    },
    PrivilegedShape {
        owner: OWNER,
        base: BaseRef::Path(UPLOADS),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::HandlerVerified(HandlerVerifier::DocumentUploadToken),
        shape: RouteShape {
            policy: UPLOAD_VERIFIED,
            context: ContextKind::HandlerResolved,
            limits: PLAIN_LIMITS,
        },
        routes: None,
    },
];

fn table() -> Reservations {
    Reservations::__from_facade(ReservationParts {
        paths: PATHS,
        shapes: SHAPES,
        ..ReservationParts::default()
    })
}

fn spec(limits: RouteLimits) -> RouteSpec {
    RouteSpec::new(VERIFIED, ContextKind::HandlerResolved, limits)
}

fn documents() -> RouteSetBuilder<ProbeState> {
    RouteSet::at::<ProbeState>(DOCUMENTS, RouteGroup::ContentAndMisc)
}

fn folders() -> RouteSetBuilder<ProbeState> {
    RouteSet::at::<ProbeState>(FOLDERS, RouteGroup::ContentAndMisc)
}

async fn echo(body: String) -> String {
    body
}

async fn stamped(header: &'static str, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header, HeaderValue::from_static("applied"));
    response
}

async fn mount(set: RouteSet) -> Result<Router, MountError> {
    let admitted = Admitted::__from_facade(AdmittedParts {
        reservations: table(),
        routes: vec![routed(OWNER, set, Vec::new())],
        ..AdmittedParts::default()
    });
    mount_admitted(
        Router::new(),
        Composed {
            admitted: &admitted,
            kernel: &kernel(),
        },
        &layers().await,
        &|_| true,
        &|_, router| router,
    )
}

async fn send(router: Router, request: Request) -> Response {
    let mut request = request;
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4000))));
    router.oneshot(request).await.expect("infallible")
}

fn get(uri: &str) -> Request {
    Request::get(uri)
        .body(Body::empty())
        .expect("valid request")
}

#[tokio::test]
async fn a_selected_protection_layer_reaches_its_primitive() {
    let set = documents()
        .layer(ProtectionLayer::RefuseFileManagedClientWrites)
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    let outcome = mount(set).await;
    assert!(
        matches!(
            &outcome,
            Err(MountError::GuardUnavailable {
                layer: ProtectionLayer::RefuseFileManagedClientWrites,
                ..
            })
        ),
        "the mount applies the selected layer, so it needs the guard the bare layers lack: \
         {outcome:?}"
    );
    let plain = documents()
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    assert!(
        mount(plain).await.is_ok(),
        "negative control: the same set without the layer mounts on the bare layers"
    );
}

#[tokio::test]
async fn a_selected_token_gate_wraps_the_inner_user_protection() {
    let set = documents()
        .token_gated(
            TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::User),
            |_state, request, next| stamped(GATE_HEADER, request, next),
        )
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    let response = send(
        mount(set).await.expect("the gated set mounts"),
        get("/api/v1/documents/doc-1"),
    )
    .await;
    assert_eq!(
        response.headers().get(GATE_HEADER),
        Some(&HeaderValue::from_static("applied")),
        "the member's gate sits around the route"
    );
    assert_eq!(
        response.status(),
        StatusCode::UNAUTHORIZED,
        "the inner user protection refuses a request with no user"
    );
}

#[tokio::test]
async fn a_selected_response_contract_wraps_the_protected_route() {
    let set = documents()
        .normalised(
            ResponseContract::ManagedConsumer,
            |_state, request, next| stamped(CONTRACT_HEADER, request, next),
        )
        .route(http::Method::GET, "/{id}", ok, spec(PLAIN_LIMITS))
        .build();
    let response = send(
        mount(set).await.expect("the normalised set mounts"),
        get("/api/v1/documents/doc-1"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(CONTRACT_HEADER),
        Some(&HeaderValue::from_static("applied")),
        "the response contract normalises the route's answer"
    );
}

#[tokio::test]
async fn a_named_body_limit_bounds_the_route_body() {
    let set = documents()
        .named_limit(NamedBodyLimit::DocumentContent, |_state| NAMED_LIMIT_BYTES)
        .route(http::Method::POST, "/{id}", echo, spec(NAMED_LIMITS))
        .build();
    let router = mount(set).await.expect("the limited set mounts");
    let within = Request::post("/api/v1/documents/doc-1")
        .body(Body::from("short"))
        .expect("valid request");
    assert_eq!(send(router.clone(), within).await.status(), StatusCode::OK);
    let over = Request::post("/api/v1/documents/doc-1")
        .body(Body::from("a body past the named limit"))
        .expect("valid request");
    assert_eq!(
        send(router, over).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "the named limit the set resolves bounds the body"
    );
}
