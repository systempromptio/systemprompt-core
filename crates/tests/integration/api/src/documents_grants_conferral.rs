//! The `document-grants` conferral from a member's point of view: a member
//! that declared it shares, lists and revokes grants in process as the user
//! a request names, under the same rules the sharing routes apply to that
//! user. A user without `share` on the document is refused, a UI session
//! past the step-up window is refused, and an unknown account is refused
//! before the document store is touched. A browser-session credential that
//! did not arrive as the session cookie is not origin-checked; one that did
//! is refused from a foreign origin.

use std::sync::Arc;

use anyhow::Result;
use axum::Extension;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt_extension::reserved::InstallConferral;
use systemprompt_extension::{ProvideError, Resolved};
use systemprompt_files_entry::http::documents::{DocumentsState, router};
use systemprompt_identifiers::{AgentName, DocumentId, TraceId, UserId};
use systemprompt_models::document_grants::{
    ConferredShare, DocumentGrantTarget, DocumentGrants, DocumentGrantsError, GrantCaller,
    GrantSubject,
};
use systemprompt_models::documents::AccessLevel;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AuthedFixture, Probe, ensure_test_bootstrap, fixture_admitted_of,
    fixture_app_context_with_extensions, fixture_config, fixture_core_members,
    seed_bridge_credential, test_db_pool,
};
use tower::ServiceExt;
use uuid::Uuid;

use super::common::{documents_state, edge_view, request_context};
use super::documents::{create_markdown, id_of};

#[derive(Clone, Debug)]
struct MemberGrants(Arc<dyn DocumentGrants>);

fn member() -> Probe {
    Probe::new("grants-member", |c| {
        c.conferral(InstallConferral::DocumentGrants);
        c.provide(|r: &Resolved<'_>| -> Result<MemberGrants, ProvideError> {
            Ok(MemberGrants(r.document_grants()?))
        });
    })
}

struct Instance {
    ctx: Arc<AppContext>,
    state: DocumentsState,
    grants: Arc<dyn DocumentGrants>,
}

async fn instance() -> Result<Instance> {
    let boot = ensure_test_bootstrap();
    let mut members = fixture_core_members();
    members.push(Box::new(member()));
    let ctx = fixture_app_context_with_extensions(
        fixture_config(&boot.database_url),
        fixture_admitted_of(members),
    )
    .await?;
    let grants = Arc::clone(
        &ctx.kernel()
            .state()
            .get::<MemberGrants>()
            .expect("the member's handle is issued on the API kernel")
            .0,
    );
    Ok(Instance {
        state: documents_state(&ctx)?,
        ctx,
        grants,
    })
}

async fn person(name: &str) -> Result<AuthedFixture> {
    let pool = test_db_pool().await;
    seed_bridge_credential(&pool, &format!("{name}-{}", Uuid::new_v4().simple())).await
}

fn as_person(user: &AuthedFixture) -> GrantCaller {
    GrantCaller::from_request(&request_context(user.user_id.as_str()).with_browser_session())
}

fn view_for(document: &DocumentId, user: &UserId) -> ConferredShare {
    ConferredShare {
        target: DocumentGrantTarget::Document(document.clone()),
        subject: GrantSubject::user(user),
        level: AccessLevel::View,
        valid_until: None,
        message: Some("Shared in a conversation".to_owned()),
    }
}

async fn document(at: &Instance, owner: &AuthedFixture) -> Result<DocumentId> {
    let created = create_markdown(&at.state, owner).await?;
    Ok(DocumentId::try_new(id_of(&created)).expect("a document id"))
}

#[tokio::test]
async fn a_member_shares_lists_and_revokes_as_the_owner() -> Result<()> {
    let at = instance().await?;
    let owner = person("grants-owner").await?;
    let reader = person("grants-reader").await?;
    let id = document(&at, &owner).await?;
    let target = DocumentGrantTarget::Document(id.clone());

    let grant = at
        .grants
        .share(&as_person(&owner), view_for(&id, &reader.user_id))
        .await?;
    assert_eq!(grant.level, AccessLevel::View);
    assert_eq!(grant.subject, GrantSubject::user(&reader.user_id));
    assert_eq!(grant.granted_by, owner.user_id);

    let listed = at.grants.list(&as_person(&owner), &target).await?;
    assert!(listed.iter().any(|row| row.id == grant.id), "{listed:?}");

    at.grants
        .revoke(&as_person(&owner), &target, grant.id)
        .await?;
    let listed = at.grants.list(&as_person(&owner), &target).await?;
    assert!(listed.iter().all(|row| row.id != grant.id), "{listed:?}");
    Ok(())
}

#[tokio::test]
async fn a_user_without_share_access_is_refused() -> Result<()> {
    let at = instance().await?;
    let owner = person("grants-owner").await?;
    let reader = person("grants-reader").await?;
    let third = person("grants-third").await?;
    let id = document(&at, &owner).await?;
    at.grants
        .share(&as_person(&owner), view_for(&id, &reader.user_id))
        .await?;

    let refused = at
        .grants
        .share(&as_person(&reader), view_for(&id, &third.user_id))
        .await
        .expect_err("a viewer cannot share");
    assert!(
        matches!(
            refused,
            DocumentGrantsError::Forbidden(_) | DocumentGrantsError::NotFound(_)
        ),
        "{refused:?}"
    );
    let stranger = at
        .grants
        .list(&as_person(&third), &DocumentGrantTarget::Document(id))
        .await
        .expect_err("a stranger cannot list the grants");
    assert!(
        matches!(
            stranger,
            DocumentGrantsError::Forbidden(_) | DocumentGrantsError::NotFound(_)
        ),
        "{stranger:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_stale_ui_session_needs_a_step_up() -> Result<()> {
    let at = instance().await?;
    let owner = person("grants-owner").await?;
    let reader = person("grants-reader").await?;
    let id = document(&at, &owner).await?;
    let stale =
        GrantCaller::from_request(&request_context(owner.user_id.as_str()).with_ui_session(1));
    let refused = at
        .grants
        .share(&stale, view_for(&id, &reader.user_id))
        .await
        .expect_err("a sign-in from 1970 is past any step-up window");
    assert!(
        matches!(refused, DocumentGrantsError::StepUpRequired { .. }),
        "{refused:?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_unknown_account_is_refused() -> Result<()> {
    let at = instance().await?;
    let ghost = GrantCaller::agent(
        UserId::new(format!("no-such-user-{}", Uuid::new_v4().simple())),
        TraceId::generate(),
        AgentName::new("grants-member"),
    );
    let refused = at
        .grants
        .list(
            &ghost,
            &DocumentGrantTarget::Document(DocumentId::generate()),
        )
        .await
        .expect_err("an unknown account acts on nothing");
    assert!(
        matches!(refused, DocumentGrantsError::InactiveUser),
        "{refused:?}"
    );
    Ok(())
}

async fn list_status(at: &Instance, owner: &AuthedFixture, cookie: bool) -> Result<StatusCode> {
    let id = document(at, owner).await?;
    let mut ctx = request_context(owner.user_id.as_str()).with_browser_session();
    if cookie {
        ctx = ctx.with_cookie_transport();
    }
    let app = router(at.state.clone())
        .layer(Extension(ctx))
        .layer(Extension(edge_view(&at.ctx)));
    let request = Request::builder()
        .method(Method::GET)
        .uri(format!("/{}/grants", id.as_str()))
        .header(header::ORIGIN, "https://evil.example.test")
        .header("sec-fetch-site", "cross-site")
        .body(Body::empty())?;
    Ok(app.oneshot(request).await?.status())
}

#[tokio::test]
async fn only_the_session_cookie_is_origin_checked() -> Result<()> {
    let at = instance().await?;
    let owner = person("grants-origin").await?;
    assert_eq!(
        list_status(&at, &owner, true).await?,
        StatusCode::FORBIDDEN,
        "the ambient cookie acts only from the site's own pages"
    );
    assert_eq!(
        list_status(&at, &owner, false).await?,
        StatusCode::OK,
        "a credential the caller sent deliberately is not subject to the CSRF check"
    );
    Ok(())
}
