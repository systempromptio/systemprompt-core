//! The restricted-role gate over a plain router and a stub authenticator: every
//! credential carrier, two credentials at once, a route the list does not name
//! and one added beside a listed parameter, a WebSocket upgrade, path tricks,
//! unreadable accounts, and the static content any visitor reads.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::routing::any;
use systemprompt_api::services::middleware::{RESTRICTED_ROLE_KEY, RestrictedRoleGate};
use systemprompt_extension::SiteAuthConfig;
use systemprompt_extension::router::{CredentialAccounts, GatewayKeyPurposes};
use systemprompt_identifiers::{JwtToken, UserId};
use systemprompt_manifest::profile::{
    RestrictedRoleConfig, RestrictedRoles, RestrictedRouteConfig,
};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::{
    API_KEY_PREFIX, JwtAudience, JwtUserContext, RequestAuthenticator,
};
use systemprompt_models::execution::context::{ContextExtractionError, UserUnavailable};
use systemprompt_traits::{AuthUser, BoxedSource};
use tower::ServiceExt;

const DEMO: &str = "eyJ.demo.sig";
const ORDINARY: &str = "eyJ.user.sig";
const ADMIN: &str = "eyJ.admin-demo.sig";
const GONE: &str = "eyJ.gone.sig";
const UNREADABLE: &str = "eyJ.unreadable.sig";
const FORGED: &str = "eyJ.demo.forged";

#[derive(Debug)]
struct Accounts;

#[async_trait]
impl RequestAuthenticator for Accounts {
    async fn authenticate(
        &self,
        _headers: &HeaderMap,
        _audiences: &[JwtAudience],
    ) -> Result<RequestContext, ContextExtractionError> {
        Err(ContextExtractionError::MissingAuthHeader)
    }

    async fn decode_for_audiences(
        &self,
        _token: &JwtToken,
        _audiences: &[JwtAudience],
    ) -> Result<(JwtUserContext, AuthUser), ContextExtractionError> {
        Err(ContextExtractionError::MissingAuthHeader)
    }

    async fn decode_for_gateway(
        &self,
        _token: &JwtToken,
    ) -> Result<(JwtUserContext, AuthUser), ContextExtractionError> {
        Err(ContextExtractionError::MissingAuthHeader)
    }

    fn signed_purpose(&self, _token: &JwtToken) -> Option<String> {
        None
    }

    fn signed_subject(&self, token: &JwtToken) -> Option<UserId> {
        token
            .as_str()
            .strip_prefix("eyJ.")
            .and_then(|rest| rest.strip_suffix(".sig"))
            .map(UserId::new)
    }

    async fn load_user(
        &self,
        user_id: &UserId,
        _route_context: &str,
    ) -> Result<AuthUser, ContextExtractionError> {
        let roles: &[&str] = match user_id.as_str() {
            "demo" => &["user", "demo"],
            "admin-demo" => &["admin", "demo"],
            "user" => &["user"],
            "unreadable" => {
                return Err(ContextExtractionError::DatabaseError {
                    context: "users".to_owned(),
                    source: "down".into(),
                });
            },
            _ => {
                return Err(ContextExtractionError::UserNotFound {
                    user_id: user_id.clone(),
                    state: UserUnavailable::Missing,
                });
            },
        };
        Ok(AuthUser {
            id: user_id.clone(),
            name: "account".to_owned(),
            email: "account@restricted.invalid".to_owned(),
            roles: roles.iter().map(|role| (*role).to_owned()).collect(),
            is_active: true,
            is_service_account: false,
        })
    }
}

#[derive(Debug)]
struct Keys;

#[async_trait]
impl GatewayKeyPurposes for Keys {
    async fn purpose_of(&self, _presented: &str) -> Result<Option<String>, BoxedSource> {
        Ok(None)
    }

    async fn account_of(&self, presented: &str) -> Result<Option<UserId>, BoxedSource> {
        match presented.trim_start_matches(API_KEY_PREFIX) {
            "down" => Err("down".into()),
            "revoked" => Ok(None),
            owner => Ok(Some(UserId::new(owner))),
        }
    }
}

struct Phones;

#[async_trait]
impl CredentialAccounts for Phones {
    async fn account_of(&self, credential: &str) -> Result<Option<UserId>, BoxedSource> {
        Ok(credential.strip_prefix("phone_").map(UserId::new))
    }
}

fn gate() -> RestrictedRoleGate {
    let listed = |method: &str, path: &str| RestrictedRouteConfig {
        methods: vec![method.to_owned()],
        path: path.to_owned(),
    };
    let roles = RestrictedRoles::compile(&[RestrictedRoleConfig {
        role: "demo".to_owned(),
        routes: vec![
            listed("GET", "/api/v1/sessions"),
            listed("GET", "/api/v1/sessions/{id}"),
            listed("GET", "/api/v1/relay/device"),
        ],
    }])
    .expect("the list compiles");
    RestrictedRoleGate {
        roles: Arc::new(roles),
        authenticator: Arc::new(Accounts),
        keys: Some(Arc::new(Keys)),
        devices: None,
        accounts: Some(Arc::new(Phones)),
    }
}

fn routes() -> Router {
    let served = || any(|| async { StatusCode::OK });
    Router::new()
        .route("/api/v1/sessions", served())
        .route("/api/v1/sessions/{context_id}", served())
        .route("/api/v1/sessions/export", served())
        .route("/api/v1/relay/{socket}", served())
        .route("/v1/messages", served())
        .route("/admin/users", served())
        .nest(
            "/api/install",
            Router::new().route("/added-later", served()),
        )
}

fn app() -> Router {
    RestrictedRoleGate::over(Some(&gate()), routes())
}

async fn call(
    app: Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .oneshot(request.body(Body::empty()).expect("request"))
        .await
        .expect("infallible");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, String::from_utf8_lossy(&body).into_owned())
}

async fn get(uri: &str, headers: &[(&str, &str)]) -> StatusCode {
    call(app(), Method::GET, uri, headers).await.0
}

#[tokio::test]
async fn a_confined_account_reaches_its_list_and_nothing_else() {
    let bearer = format!("Bearer {DEMO}");
    let demo = [("authorization", bearer.as_str())];
    for listed in ["/api/v1/sessions", "/api/v1/sessions/one"] {
        assert_eq!(get(listed, &demo).await, StatusCode::OK, "{listed}");
    }
    for refused in [
        "/v1/messages",
        "/admin/users",
        "/api/install/added-later",
        "/api/v1/sessions/export",
        "/api/v1/unmounted",
    ] {
        assert_eq!(
            get(refused, &demo).await,
            StatusCode::FORBIDDEN,
            "{refused}"
        );
    }
    let (status, body) = call(app(), Method::POST, "/api/v1/sessions", &demo).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body.contains(RESTRICTED_ROLE_KEY), "{body}");
}

#[tokio::test]
async fn an_ordinary_account_an_admin_and_a_visitor_are_unaffected() {
    for credential in [ORDINARY, ADMIN, GONE, FORGED, "not-a-token"] {
        let bearer = format!("Bearer {credential}");
        assert_eq!(
            get("/v1/messages", &[("authorization", bearer.as_str())]).await,
            StatusCode::OK,
            "{credential}"
        );
    }
    assert_eq!(get("/v1/messages", &[]).await, StatusCode::OK);
}

#[tokio::test]
async fn every_carrier_confines() {
    let key = format!("{API_KEY_PREFIX}demo");
    let bearer = format!("Bearer {DEMO}");
    let lowercase = format!("bearer {DEMO}");
    let bearer_key = format!("Bearer {key}");
    let cookie = format!("theme=dark; access_token={DEMO}");
    let quoted = format!("other=\"{DEMO}\"");
    for (name, value) in [
        ("authorization", bearer.as_str()),
        ("authorization", lowercase.as_str()),
        ("authorization", DEMO),
        ("authorization", bearer_key.as_str()),
        ("authorization", "Bearer phone_demo"),
        ("x-systemprompt-authorization", bearer.as_str()),
        ("x-systemprompt-authorization", key.as_str()),
        ("x-api-key", key.as_str()),
        ("x-api-key", DEMO),
        ("x-mcp-proxy-auth", bearer.as_str()),
        ("x-upload-token", DEMO),
        ("cookie", cookie.as_str()),
        ("cookie", quoted.as_str()),
    ] {
        assert_eq!(
            get("/v1/messages", &[(name, value)]).await,
            StatusCode::FORBIDDEN,
            "{name}: {value}"
        );
    }
    let query = format!("/v1/messages?access_token={DEMO}");
    assert_eq!(get(&query, &[]).await, StatusCode::FORBIDDEN);
    let encoded = format!("/v1/messages?t={}", DEMO.replace('.', "%2E"));
    assert_eq!(get(&encoded, &[]).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn one_confined_credential_among_several_confines_the_request() {
    let ordinary = format!("Bearer {ORDINARY}");
    let admin = format!("Bearer {ADMIN}");
    let cookie = format!("access_token={DEMO}");
    for beside in [ordinary.as_str(), admin.as_str()] {
        assert_eq!(
            get(
                "/v1/messages",
                &[("authorization", beside), ("cookie", cookie.as_str())]
            )
            .await,
            StatusCode::FORBIDDEN,
            "{beside}"
        );
    }
    let second = format!("Bearer {DEMO}");
    assert_eq!(
        get(
            "/v1/messages",
            &[
                ("authorization", ordinary.as_str()),
                ("authorization", second.as_str())
            ]
        )
        .await,
        StatusCode::FORBIDDEN,
        "a repeated header"
    );
}

#[tokio::test]
async fn a_websocket_upgrade_is_judged_like_any_request() {
    let bearer = format!("Bearer {DEMO}");
    let upgrade = [
        ("authorization", bearer.as_str()),
        ("connection", "upgrade"),
        ("upgrade", "websocket"),
    ];
    assert_eq!(get("/api/v1/relay/device", &upgrade).await, StatusCode::OK);
    assert_eq!(
        get("/api/v1/relay/desktop", &upgrade).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_path_with_two_readings_is_refused() {
    let bearer = format!("Bearer {DEMO}");
    let demo = [("authorization", bearer.as_str())];
    for path in [
        "/api/v1/sessions/..",
        "/api/v1/sessions/%2e%2e",
        "/api/v1/sessions/a%2F..%2Fb",
        "/api/v1/sessions/a%252f",
        "/api/v1/sessions/a;b",
        "/api/v1/sessions/",
        "/api/v1//sessions",
        "//api/v1/sessions",
        "/admin/../api/v1/sessions",
    ] {
        assert_eq!(get(path, &demo).await, StatusCode::FORBIDDEN, "{path}");
    }
}

#[tokio::test]
async fn an_account_that_cannot_be_read_is_refused_with_503() {
    let bearer = format!("Bearer {UNREADABLE}");
    assert_eq!(
        get("/api/v1/sessions", &[("authorization", bearer.as_str())]).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let down = format!("{API_KEY_PREFIX}down");
    assert_eq!(
        get("/api/v1/sessions", &[("x-api-key", down.as_str())]).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let revoked = format!("{API_KEY_PREFIX}revoked");
    assert_eq!(
        get("/v1/messages", &[("x-api-key", revoked.as_str())]).await,
        StatusCode::OK,
        "a key that does not verify is the route's to refuse"
    );
    let unlooked = RestrictedRoleGate {
        keys: None,
        ..gate()
    };
    let (status, _) = call(
        RestrictedRoleGate::over(Some(&unlooked), routes()),
        Method::GET,
        "/api/v1/sessions",
        &[("x-api-key", down.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn no_gate_is_no_change() {
    let bearer = format!("Bearer {DEMO}");
    let (status, _) = call(
        RestrictedRoleGate::over(None, routes()),
        Method::GET,
        "/v1/messages",
        &[("authorization", bearer.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_confined_account_reads_only_the_static_pages_any_visitor_reads() {
    let site_auth = SiteAuthConfig {
        login_path: "/login",
        protected_prefixes: &["/admin"],
        public_prefixes: &[],
        required_scope: "user",
    };
    let statics = Router::new().fallback(|| async { StatusCode::OK });
    let app = RestrictedRoleGate::over_statics(Some(&gate()), Some(site_auth), statics);
    let cookie = format!("access_token={DEMO}");
    let demo = [("cookie", cookie.as_str())];
    for public in ["/", "/blog/post", "/blog/", "/css/site.css", "/login"] {
        let (status, _) = call(app.clone(), Method::GET, public, &demo).await;
        assert_eq!(status, StatusCode::OK, "{public}");
    }
    for refused in [
        "/admin",
        "/admin/users",
        "/api/v1/nothing",
        "/v1/nothing",
        "/blog/../admin",
        "/blog/%2e%2e/admin",
    ] {
        let (status, _) = call(app.clone(), Method::GET, refused, &demo).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }
    let (status, _) = call(app, Method::POST, "/blog/post", &demo).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
