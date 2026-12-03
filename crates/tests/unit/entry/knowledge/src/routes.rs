//! The knowledge route handlers, called directly.

use std::sync::Arc;

use axum::Json;
use axum::body::{Bytes, to_bytes};
use axum::extract::{FromRequestParts, Path, Query};
use axum::http::{Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use systemprompt_identifiers::{
    Actor, AgentName, ContextId, KnowledgeAssetId, KnowledgeDocumentId, SessionId, TraceId, UserId,
};
use systemprompt_knowledge_entry::backend::DynKnowledgeBackend;
use systemprompt_knowledge_entry::http::params::{LangParams, UploadParams};
use systemprompt_knowledge_entry::http::signed::{
    KnowledgeSignedState, SignedParams, signed, signed_routes,
};
use systemprompt_knowledge_entry::http::{
    ADMIN_KNOWLEDGE_PATH, KNOWLEDGE_BASE_PATH, KnowledgeHttpError, KnowledgeHttpState,
    OpenKnowledge, access, admin, admin_routes, assets, read, user_routes, write,
};
use systemprompt_knowledge_entry::mcp::links::KnowledgeLinks;
use systemprompt_knowledge_entry::paths;
use systemprompt_models::knowledge::exchange::{KnowledgeRevisionConflict, KnowledgeSave};
use systemprompt_models::knowledge::{
    KnowledgeDocumentMove, KnowledgeGrantChange, KnowledgeLevel, KnowledgeSubject,
    KnowledgeVariantWrite, NewKnowledgeSpace, PropertySchema,
};
use systemprompt_models::{ApiPaths, RequestContext};

use crate::backend::{ASSET, CURRENT_REVISION, DOCUMENT, Fail, TestBackend};

const CALLER: &str = "reader-1";

fn context() -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::new("knowledge-routes"),
        Actor::user(UserId::new(CALLER)),
    )
}

fn open(backend: &Arc<TestBackend>) -> OpenKnowledge {
    let backend: DynKnowledgeBackend = Arc::<TestBackend>::clone(backend);
    OpenKnowledge::of(&KnowledgeHttpState::new(backend), &context())
}

fn document() -> Path<KnowledgeDocumentId> {
    Path(KnowledgeDocumentId::new(DOCUMENT))
}

fn variant_write(title: &str) -> KnowledgeVariantWrite {
    KnowledgeVariantWrite {
        title: title.to_owned(),
        description: String::new(),
        body: "Kept for thirty days.".to_owned(),
        front_matter: serde_json::Map::new(),
        properties: std::collections::BTreeMap::new(),
    }
}

async fn refusal(error: KnowledgeHttpError) -> (StatusCode, serde_json::Value) {
    let response: Response = error.into_response();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn the_tree_is_read_as_the_verified_caller() {
    let backend = TestBackend::shared();
    let Json(tree) = read::tree(
        open(&backend),
        Query(LangParams {
            lang: Some("nl".into()),
        }),
    )
    .await
    .unwrap();
    assert_eq!(tree.spaces[0].documents[0].lang, "nl");
    let calls = backend.calls.lock().unwrap();
    assert_eq!(calls[0].0, "tree");
    assert_eq!(calls[0].1.user_id.as_str(), CALLER);
}

#[tokio::test]
async fn a_request_without_a_verified_caller_is_refused_with_401() {
    let backend: DynKnowledgeBackend = TestBackend::shared();
    let state = KnowledgeHttpState::new(backend);
    let (mut parts, ()) = Request::builder()
        .uri("/tree")
        .body(())
        .unwrap()
        .into_parts();
    let error = OpenKnowledge::from_request_parts(&mut parts, &state)
        .await
        .unwrap_err();
    let (status, _) = refusal(error).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_save_from_a_stale_revision_is_409_with_the_conflict() {
    let backend = TestBackend::shared();
    let save = KnowledgeSave {
        expected_revision: Some(1),
        variant: variant_write("Backups"),
    };
    let error = write::save_variant(
        open(&backend),
        Path((KnowledgeDocumentId::new(DOCUMENT), "en".to_owned())),
        Json(save),
    )
    .await
    .unwrap_err();
    let (status, body) = refusal(error).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error_key"], "revision_conflict");
    let conflict: KnowledgeRevisionConflict =
        serde_json::from_str(body["details"].as_str().unwrap()).unwrap();
    assert_eq!(
        conflict,
        KnowledgeRevisionConflict {
            expected: 1,
            current: CURRENT_REVISION
        }
    );
}

#[tokio::test]
async fn a_save_from_the_current_revision_writes_the_next_one() {
    let backend = TestBackend::shared();
    let save = KnowledgeSave {
        expected_revision: Some(CURRENT_REVISION),
        variant: variant_write("Backups"),
    };
    let Json(saved) = write::save_variant(
        open(&backend),
        Path((KnowledgeDocumentId::new(DOCUMENT), "en".to_owned())),
        Json(save),
    )
    .await
    .unwrap();
    assert_eq!(saved.revision, CURRENT_REVISION + 1);
}

#[tokio::test]
async fn a_blank_title_is_refused_before_the_backend_is_asked() {
    let backend = TestBackend::shared();
    let save = KnowledgeSave {
        expected_revision: None,
        variant: variant_write("  "),
    };
    let error = write::save_variant(
        open(&backend),
        Path((KnowledgeDocumentId::new(DOCUMENT), "en".to_owned())),
        Json(save),
    )
    .await
    .unwrap_err();
    let (status, body) = refusal(error).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error_key"], "invalid_input");
    assert!(backend.called().is_empty());
}

#[tokio::test]
async fn a_document_cannot_move_under_itself() {
    let backend = TestBackend::shared();
    let to = KnowledgeDocumentMove {
        parent: Some(KnowledgeDocumentId::new(DOCUMENT)),
        position: None,
    };
    let error = write::move_document(open(&backend), document(), Json(to))
        .await
        .unwrap_err();
    let (status, body) = refusal(error).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error_key"], "invalid_move");
    assert!(backend.called().is_empty());
}

#[tokio::test]
async fn refusals_and_failures_map_to_their_status_and_key() {
    let cases = [
        (Fail::NotFound, StatusCode::NOT_FOUND, "knowledge_not_found"),
        (
            Fail::Forbidden,
            StatusCode::FORBIDDEN,
            "knowledge_forbidden",
        ),
        (
            Fail::Store,
            StatusCode::SERVICE_UNAVAILABLE,
            "knowledge_unavailable",
        ),
        (
            Fail::Answers,
            StatusCode::SERVICE_UNAVAILABLE,
            "answer_unavailable",
        ),
    ];
    for (fail, expected, key) in cases {
        let backend = TestBackend::failing(fail);
        let error = read::document(open(&backend), document(), Query(LangParams::default()))
            .await
            .unwrap_err();
        let (status, body) = refusal(error).await;
        assert_eq!(status, expected, "{fail:?}");
        assert_eq!(body["error_key"], key, "{fail:?}");
        assert!(!body["message"].as_str().unwrap().contains("pool closed"));
    }
}

#[tokio::test]
async fn a_grant_with_an_empty_subject_is_refused() {
    let backend = TestBackend::shared();
    let grants = vec![KnowledgeGrantChange {
        subject: KnowledgeSubject::role(""),
        level: KnowledgeLevel::Read,
    }];
    let error = access::set_document_access(open(&backend), document(), Json(grants))
        .await
        .unwrap_err();
    let (status, _) = refusal(error).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(backend.called().is_empty());
}

#[tokio::test]
async fn the_access_panel_of_a_document_names_it() {
    let backend = TestBackend::shared();
    let Json(panel) = access::document_access(open(&backend), document())
        .await
        .unwrap();
    assert_eq!(panel.document.unwrap().as_str(), DOCUMENT);
}

#[tokio::test]
async fn an_upload_takes_the_raw_body_and_answers_201() {
    let backend = TestBackend::shared();
    let (status, Json(uploaded)) = assets::upload(
        open(&backend),
        document(),
        Query(UploadParams {
            name: "plan.pdf".into(),
        }),
        Bytes::from_static(b"%PDF-1"),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(uploaded.asset.name, "plan.pdf");
    assert_eq!(uploaded.asset.size_bytes, 6);
}

#[tokio::test]
async fn a_served_file_is_an_attachment_in_a_sandbox() {
    let backend = TestBackend::shared();
    let response = assets::serve(open(&backend), Path(KnowledgeAssetId::new(ASSET)))
        .await
        .unwrap();
    let headers = response.headers();
    assert_eq!(headers[header::CONTENT_TYPE], "text/html");
    assert_eq!(headers[header::CONTENT_DISPOSITION], "attachment");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], "sandbox");
    assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
}

#[tokio::test]
async fn the_console_and_a_reindex_answer_the_backend_figures() {
    let backend = TestBackend::shared();
    let Json(console) = admin::console(open(&backend)).await.unwrap();
    assert_eq!(console.chunks, 4);
    let (status, Json(queued)) = admin::reindex(open(&backend)).await.unwrap();
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(queued.queued, 1);
}

#[test]
fn the_route_sets_mount_at_a_valid_extension_base() {
    KNOWLEDGE_BASE_PATH.validate().unwrap();
    assert_eq!(KNOWLEDGE_BASE_PATH.path(), "/api/v1/knowledge");
    assert_eq!(user_routes().defs().len(), 23);
    assert_eq!(admin_routes().defs().len(), 2);
    assert_eq!(ADMIN_KNOWLEDGE_PATH.path(), paths::ADMIN_KNOWLEDGE_BASE);
    assert_eq!(ADMIN_KNOWLEDGE_PATH.path(), ApiPaths::ADMIN_KNOWLEDGE);
    assert_eq!(signed_routes().defs().len(), 1);
}

#[tokio::test]
async fn a_taken_slug_is_409_slug_taken() {
    let backend = TestBackend::failing(Fail::SlugTaken);
    let space = NewKnowledgeSpace {
        slug: "handbook".to_owned(),
        name: "Handbook".to_owned(),
        default_lang: "en".to_owned(),
        langs: vec!["en".to_owned()],
        properties: PropertySchema::default(),
    };
    let error = write::create_space(open(&backend), Json(space))
        .await
        .unwrap_err();
    let (status, body) = refusal(error).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error_key"], "slug_taken");
}

async fn body_of(response: Response) -> Bytes {
    to_bytes(response.into_body(), 1024).await.unwrap()
}

#[tokio::test]
async fn a_streamed_file_carries_the_same_guard_headers() {
    let backend = TestBackend::shared();
    let response = assets::stream(open(&backend), Path(KnowledgeAssetId::new(ASSET)))
        .await
        .unwrap();
    assert_eq!(
        response.headers()[header::CONTENT_DISPOSITION],
        "attachment"
    );
    assert_eq!(
        response.headers()[header::CONTENT_SECURITY_POLICY],
        "sandbox"
    );
    assert_eq!(body_of(response).await, Bytes::from_static(b"<p>"));
}

fn signed_state(backend: &Arc<TestBackend>, links: Option<KnowledgeLinks>) -> KnowledgeSignedState {
    let backend: DynKnowledgeBackend = Arc::<TestBackend>::clone(backend);
    KnowledgeSignedState::new(backend, links)
}

fn link_params(url: &str) -> SignedParams {
    let part = |key: &str| {
        url.split(['?', '&'])
            .find_map(|part| part.strip_prefix(&format!("{key}=")))
            .unwrap()
            .to_owned()
    };
    SignedParams {
        expires: part("expires").parse().unwrap(),
        sig: part("sig"),
    }
}

#[tokio::test]
async fn a_signed_link_serves_its_file_without_a_caller_and_nothing_else() {
    let backend = TestBackend::shared();
    let links = KnowledgeLinks::new(b"link-key", "https://kb.example").unwrap();
    let asset = KnowledgeAssetId::new(ASSET);
    let link = links.download(&asset, chrono::Utc::now());
    let state = axum::extract::State(signed_state(&backend, Some(links.clone())));
    let response = signed(
        state.clone(),
        Path(asset.clone()),
        Query(link_params(&link.url)),
    )
    .await
    .unwrap();
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    assert_eq!(body_of(response).await, Bytes::from_static(b"<p>"));
    assert!(backend.called().is_empty());
    let mut forged = link_params(&link.url);
    forged.expires += 60;
    let error = signed(state.clone(), Path(asset.clone()), Query(forged))
        .await
        .unwrap_err();
    assert_eq!(refusal(error).await.0, StatusCode::FORBIDDEN);
    let other = KnowledgeAssetId::generate();
    let error = signed(state, Path(other), Query(link_params(&link.url)))
        .await
        .unwrap_err();
    assert_eq!(refusal(error).await.0, StatusCode::FORBIDDEN);
    let unkeyed = axum::extract::State(signed_state(&backend, None));
    let error = signed(unkeyed, Path(asset), Query(link_params(&link.url)))
        .await
        .unwrap_err();
    assert_eq!(refusal(error).await.0, StatusCode::NOT_FOUND);
}
