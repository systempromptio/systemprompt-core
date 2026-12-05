//! A remote role's Drive through the real mounted API, the authorization gate
//! in front of the document routes, signed in with its purpose-bound bearer.
//!
//! The role reads the list, a document and its read view. A held write its
//! owner allowed spends that allow once: a rename, a create, a comment and a
//! proposed edit land, and a second request naming the same held call is
//! refused `approval_spent`. A trash and a move, which the reference
//! composition's agent access policy grants no role (`Trash`, `Administer`),
//! are refused `agent_forbidden` before the ledger is asked, so the allow is
//! still there to spend and the document is as it was. A write naming no held
//! call is refused `approval_missing`; one its owner has not allowed is
//! refused by the hold, or by the agent policy first for a trash or a move;
//! either way the document's revision and name stay as they were. Every other
//! documents, folders, uploads and live-page route refuses the role at the
//! gate, before its handler: a literal sibling of `/{document_id}` (`/people`,
//! `/schema`, `/import`, the live-page broker) is not a document id, so the
//! role's templates do not reach it.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use systemprompt_api::services::server::{ReadinessState, setup_api_server};
use systemprompt_identifiers::{CallId, ContextId, JwtToken};
use systemprompt_manifest::profile::{NodeRole, RateLimitsConfig};
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::sessions::{DriveWrite, ENGINE_SERVER, HELD_CALL_HEADER, role_purpose};
use systemprompt_test_fixtures::{
    AuthedFixture, ensure_test_bootstrap, fixture_app_context_with_extensions, fixture_config,
    seed_bridge_credential, seed_purpose_bound_session, test_db_pool,
};
use systemprompt_traits::HeldCallAdmission;
use tower::ServiceExt;

use super::role_drive_hold::{Write, allowed, held, writes};
use super::role_held_calls::{self, Ledger, mount, session};

const ROLE_REFUSAL: &str = "a remote role's credential does not reach this route";
const POLICY_REFUSAL: &str = "agent_forbidden";

pub(super) struct Mounted {
    pub(super) app: Router,
    pub(super) ledger: Ledger,
    pub(super) owner: AuthedFixture,
}

pub(super) struct Answer {
    pub(super) status: StatusCode,
    pub(super) headers: HeaderMap,
    pub(super) text: String,
}

impl Answer {
    pub(super) fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }

    pub(super) fn error_key(&self) -> String {
        self.json()["error_key"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
}

pub(super) struct Sent<'a> {
    pub(super) method: Method,
    pub(super) path: String,
    pub(super) held: Option<&'a CallId>,
    // JSON: the request body, when the route takes one.
    pub(super) body: Option<Value>,
}

impl Sent<'_> {
    pub(super) fn bare(method: Method, path: String) -> Self {
        Self {
            method,
            path,
            held: None,
            body: None,
        }
    }
}

pub(super) async fn mounted(label: &str) -> Result<Mounted> {
    let bootstrap = ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let mut config = fixture_config(&bootstrap.database_url);
    config.role = NodeRole::All;
    config.rate_limits = RateLimitsConfig::disabled();
    config.trusted_proxies = Vec::new();
    let ctx = fixture_app_context_with_extensions(config, super::common::reference_admitted(&[])?)
        .await?;
    let app = setup_api_server(
        &ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(ReadinessState::new()),
    )
    .map_err(|e| anyhow::anyhow!("setup_api_server failed: {e}"))?;
    let owner = seed_bridge_credential(&pool, label).await?;
    let ledger = mount(&pool, ctx, super::routes_sessions::permitting()?);
    Ok(Mounted { app, ledger, owner })
}

pub(super) async fn role_bearer(owner: &AuthedFixture, context_id: &ContextId) -> Result<JwtToken> {
    seed_purpose_bound_session(&test_db_pool().await, owner, role_purpose(context_id)).await
}

pub(super) async fn call(app: &Router, bearer: &JwtToken, sent: Sent<'_>) -> Result<Answer> {
    let mut builder = Request::builder()
        .method(sent.method)
        .uri(sent.path)
        .header(header::HOST, "127.0.0.1")
        .header(header::USER_AGENT, "role-drive-mounted-test/1.0")
        .header(header::AUTHORIZATION, format!("Bearer {}", bearer.as_str()));
    if let Some(held) = sent.held {
        builder = builder.header(HELD_CALL_HEADER, held.as_str());
    }
    let mut req = match sent.body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))?,
        None => builder.body(Body::empty())?,
    };
    req.extensions_mut()
        .insert(ConnectInfo("203.0.113.11:40000".parse::<SocketAddr>()?));
    let resp = app.clone().oneshot(req).await?;
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), 16 * 1024 * 1024).await?;
    Ok(Answer {
        status,
        headers,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

pub(super) fn document_path(uri: &str) -> String {
    let rest = if uri == "/" { "" } else { uri };
    format!("{}{rest}", ApiPaths::DOCUMENTS)
}

pub(super) async fn create(mounted: &Mounted) -> Result<Value> {
    let body = json!({
        "template_id": "blank-markdown",
        "name": format!("mounted-{}.md", uuid::Uuid::new_v4().simple()),
    });
    let sent = Sent {
        body: Some(body),
        ..Sent::bare(Method::POST, ApiPaths::DOCUMENTS.to_owned())
    };
    let created = call(&mounted.app, &mounted.owner.jwt, sent).await?;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    Ok(created.json())
}

pub(super) fn id_and_head(created: &Value) -> (String, String) {
    (
        created["document"]["id"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        created["revision"]["id"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}

pub(super) async fn send_write(
    mounted: &Mounted,
    bearer: &JwtToken,
    write: &Write,
    held: Option<&CallId>,
) -> Result<Answer> {
    let sent = Sent {
        held,
        body: write.body.clone(),
        ..Sent::bare(write.method.clone(), document_path(&write.uri))
    };
    call(&mounted.app, bearer, sent).await
}

const fn refused_by_the_policy(write: &Write) -> bool {
    matches!(
        write.held,
        DriveWrite::Trash { .. } | DriveWrite::Move { .. }
    )
}

async fn spend_directly(
    mounted: &Mounted,
    context_id: &ContextId,
    write: &Write,
    call_id: &CallId,
) -> Result<HeldCallAdmission> {
    role_held_calls::send(
        &mounted.ledger,
        role_held_calls::Sent {
            context_id,
            owner: &mounted.owner.user_id,
            call_id: Some(call_id),
            server: ENGINE_SERVER,
            tool: write.held.tool(),
            arguments: write.input()?,
        },
    )
    .await
}

async fn first_node(mounted: &Mounted, id: &str) -> Result<String> {
    let read = call(
        &mounted.app,
        &mounted.owner.jwt,
        Sent::bare(
            Method::GET,
            document_path(&format!("/{id}/read?view=outline")),
        ),
    )
    .await?;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    let outline = read.json();
    let line = outline["lines"]
        .as_array()
        .and_then(|lines| lines.first())
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("the outline has no line: {}", read.text))?;
    let (anchor, _) = line
        .split_once('|')
        .ok_or_else(|| anyhow::anyhow!("not a hashline: {line}"))?;
    let (node, _) = anchor
        .rsplit_once(':')
        .ok_or_else(|| anyhow::anyhow!("not node:hash: {anchor}"))?;
    Ok(node.to_owned())
}

fn anchored(mut write: Write, node: &str) -> Write {
    if let DriveWrite::Comment { anchor, .. } = &mut write.held {
        anchor.node = node.to_owned();
        if let Some(body) = write.body.as_mut() {
            body["anchor"]["node"] = json!(node);
        }
    }
    write
}

pub(super) async fn unchanged(mounted: &Mounted, created: &Value) -> Result<()> {
    let (id, head) = id_and_head(created);
    let read = call(
        &mounted.app,
        &mounted.owner.jwt,
        Sent::bare(Method::GET, document_path(&format!("/{id}"))),
    )
    .await?;
    assert_eq!(read.status, StatusCode::OK, "the document is not trashed");
    assert_eq!(
        read.headers
            .get(header::ETAG)
            .and_then(|tag| tag.to_str().ok()),
        Some(format!("\"{head}\"").as_str()),
        "the document's head is unchanged"
    );
    assert_eq!(read.json()["document"]["name"], created["document"]["name"]);
    Ok(())
}

#[tokio::test]
async fn a_role_reads_the_drive_through_the_mounted_api() -> Result<()> {
    let mounted = mounted("role-mounted-read").await?;
    let context_id = session(&mounted.ledger, &mounted.owner.user_id).await?;
    let role = role_bearer(&mounted.owner, &context_id).await?;
    let (id, _) = id_and_head(&create(&mounted).await?);
    for path in [
        ApiPaths::DOCUMENTS.to_owned(),
        document_path(&format!("/{id}")),
        document_path(&format!("/{id}/read")),
    ] {
        let read = call(&mounted.app, &role, Sent::bare(Method::GET, path.clone())).await?;
        assert_eq!(read.status, StatusCode::OK, "{path}: {}", read.text);
    }
    Ok(())
}

#[tokio::test]
async fn an_allowed_held_write_is_spent_once_and_lands_unless_the_policy_refuses_it_first()
-> Result<()> {
    let mounted = mounted("role-mounted-allowed").await?;
    let context_id = session(&mounted.ledger, &mounted.owner.user_id).await?;
    let role = role_bearer(&mounted.owner, &context_id).await?;
    let holder = (&mounted.owner.user_id, &context_id);

    for index in 0..DriveWrite::TOOLS.len() {
        let created = create(&mounted).await?;
        let (id, head) = id_and_head(&created);
        let mut all = writes(&id, &head)?;
        let write = anchored(all.swap_remove(index), &first_node(&mounted, &id).await?);
        let call_id = allowed(&mounted.ledger, holder, &write).await?;

        let first = send_write(&mounted, &role, &write, Some(&call_id)).await?;
        let label = format!("{} {} {}", write.method, write.uri, first.text);
        if refused_by_the_policy(&write) {
            assert_eq!(first.status, StatusCode::FORBIDDEN, "{label}");
            assert_eq!(first.error_key(), POLICY_REFUSAL, "{label}");
            let again = send_write(&mounted, &role, &write, Some(&call_id)).await?;
            assert_eq!(again.status, StatusCode::FORBIDDEN, "{}", again.text);
            assert_eq!(again.error_key(), POLICY_REFUSAL, "{}", again.text);
            unchanged(&mounted, &created).await?;
            let unspent = spend_directly(&mounted, &context_id, &write, &call_id).await?;
            assert!(
                matches!(unspent, HeldCallAdmission::Spent),
                "{label}: the allow is still unspent after the refusal"
            );
            continue;
        }
        assert!(first.status.is_success(), "{label}");
        let second = send_write(&mounted, &role, &write, Some(&call_id)).await?;
        assert_eq!(second.status, StatusCode::FORBIDDEN, "{}", second.text);
        assert_eq!(second.error_key(), "approval_spent", "{}", second.text);
        let spent = spend_directly(&mounted, &context_id, &write, &call_id).await?;
        assert!(
            matches!(spent, HeldCallAdmission::Refused(_)),
            "{label}: the write spent its one allow"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_held_write_with_no_allow_is_refused_and_changes_nothing() -> Result<()> {
    let mounted = mounted("role-mounted-refused").await?;
    let context_id = session(&mounted.ledger, &mounted.owner.user_id).await?;
    let role = role_bearer(&mounted.owner, &context_id).await?;
    let created = create(&mounted).await?;
    let (id, head) = id_and_head(&created);

    for write in writes(&id, &head)? {
        let unnamed = send_write(&mounted, &role, &write, None).await?;
        assert_eq!(unnamed.status, StatusCode::FORBIDDEN, "{}", unnamed.text);
        assert_eq!(unnamed.error_key(), "approval_missing", "{}", unnamed.text);
        assert!(!unnamed.text.contains(ROLE_REFUSAL), "{}", unnamed.text);

        let pending = held(
            &mounted.ledger,
            (&mounted.owner.user_id, &context_id),
            &write,
        )
        .await?;
        let named = send_write(&mounted, &role, &write, Some(&pending)).await?;
        assert_eq!(named.status, StatusCode::FORBIDDEN, "{}", named.text);
        if refused_by_the_policy(&write) {
            assert_eq!(named.error_key(), POLICY_REFUSAL, "{}", named.text);
        } else {
            assert!(named.error_key().starts_with("approval_"), "{}", named.text);
        }
    }
    unchanged(&mounted, &created).await
}

fn other_routes(id: &str) -> Vec<(Method, String)> {
    let document = |rest: &str| format!("{}/{id}{rest}", ApiPaths::DOCUMENTS);
    let other = uuid::Uuid::new_v4().to_string();
    let mut routes = vec![
        (Method::HEAD, document("")),
        (Method::GET, document("/content")),
        (Method::PUT, document("/content")),
        (Method::GET, document("/live")),
        (Method::GET, document("/thumbnail")),
        (Method::GET, document("/rendered")),
        (Method::GET, document("/preview")),
        (Method::GET, document("/projection")),
        (Method::GET, document("/export/markdown")),
        (Method::GET, document("/export/docx")),
        (Method::GET, document("/media")),
        (Method::GET, document("/revisions")),
        (Method::GET, document("/access")),
        (Method::GET, document("/agent-cap")),
        (Method::PUT, document("/agent-cap")),
        (Method::GET, document("/comments")),
        (Method::PATCH, document(&format!("/comments/{other}"))),
        (Method::DELETE, document(&format!("/comments/{other}"))),
        (
            Method::POST,
            document(&format!("/comments/{other}/resolve")),
        ),
        (Method::POST, document(&format!("/comments/{other}/reopen"))),
        (Method::GET, document("/proposals")),
        (Method::GET, document(&format!("/proposals/{other}"))),
        (
            Method::POST,
            document(&format!("/proposals/{other}/accept")),
        ),
        (
            Method::POST,
            document(&format!("/proposals/{other}/reject")),
        ),
        (Method::GET, document("/grants")),
        (Method::POST, document("/grants")),
        (Method::DELETE, document("/grants")),
        (Method::DELETE, document("/grants/all")),
        (Method::GET, document("/presence")),
        (Method::PUT, document("/presence")),
        (Method::POST, document("/lock")),
        (Method::DELETE, document("/lock")),
        (Method::POST, document("/transfer")),
        (Method::POST, document("/untrash")),
        (Method::POST, document("/copy")),
        (Method::POST, document("/access-requests")),
        (Method::GET, document("/public-links")),
        (Method::POST, document("/public-links")),
        (Method::GET, document("/invites")),
        (Method::POST, document("/invites")),
        (Method::DELETE, document(&format!("/public-links/{other}"))),
        (Method::DELETE, document(&format!("/invites/{other}"))),
        (Method::POST, document("/collab/awareness")),
    ];
    for (method, literal) in [
        (Method::POST, "/import"),
        (Method::GET, "/schema"),
        (Method::GET, "/people"),
        (Method::GET, "/subjects"),
        (Method::GET, "/subject-kinds"),
        (Method::POST, "/invites/claim"),
    ] {
        routes.push((method, format!("{}{literal}", ApiPaths::DOCUMENTS)));
    }
    let live = format!("{}/live-pages/{id}", ApiPaths::DOCUMENTS);
    for (method, rest) in [
        (Method::GET, "/manifest"),
        (Method::PUT, "/manifest"),
        (Method::GET, "/permissions"),
        (Method::POST, "/permissions"),
        (Method::DELETE, "/permissions/read"),
        (Method::POST, "/mcp/approve"),
        (Method::POST, "/mcp/call"),
        (Method::POST, "/artifact/publish"),
    ] {
        routes.push((method, format!("{live}{rest}")));
    }
    let folder = format!("{}/{other}", ApiPaths::DOCUMENT_FOLDERS);
    let upload = format!("{}/{other}", ApiPaths::UPLOADS);
    routes.extend([
        (Method::GET, ApiPaths::DOCUMENT_FOLDERS.to_owned()),
        (Method::POST, ApiPaths::DOCUMENT_FOLDERS.to_owned()),
        (Method::PATCH, folder.clone()),
        (Method::DELETE, folder.clone()),
        (Method::GET, format!("{folder}/grants")),
        (Method::PUT, format!("{folder}/inherit")),
        (Method::GET, format!("{folder}/agent-cap")),
        (Method::POST, ApiPaths::UPLOADS.to_owned()),
        (Method::GET, upload.clone()),
        (Method::DELETE, upload.clone()),
        (Method::PUT, format!("{upload}/parts/1")),
        (Method::POST, format!("{upload}/complete")),
        (Method::GET, format!("{upload}/content")),
    ]);
    routes
}

#[tokio::test]
async fn every_other_drive_route_refuses_a_role_at_the_gate() -> Result<()> {
    let mounted = mounted("role-mounted-other").await?;
    let context_id = session(&mounted.ledger, &mounted.owner.user_id).await?;
    let role = role_bearer(&mounted.owner, &context_id).await?;
    let created = create(&mounted).await?;
    let (id, _) = id_and_head(&created);

    for (method, path) in other_routes(&id) {
        let sent = Sent {
            body: Some(json!({})),
            ..Sent::bare(method.clone(), path.clone())
        };
        let refused = call(&mounted.app, &role, sent).await?;
        assert_eq!(
            refused.status,
            StatusCode::FORBIDDEN,
            "{method} {path}: {}",
            refused.text
        );
        if method != Method::HEAD {
            assert!(
                refused.text.contains(ROLE_REFUSAL),
                "{method} {path} is refused by the role gate: {}",
                refused.text
            );
        }
    }
    unchanged(&mounted, &created).await
}
