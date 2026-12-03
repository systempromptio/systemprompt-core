//! The HTTP client against the real handlers over a local socket.

use std::sync::Arc;

use axum::routing::{get, post, put};
use axum::{Extension, Router};
use systemprompt_identifiers::{
    Actor, AgentName, ContextId, KnowledgeAssetId, KnowledgeDocumentId, SessionId, SessionToken,
    TraceId, UserId,
};
use systemprompt_knowledge_entry::backend::DynKnowledgeBackend;
use systemprompt_knowledge_entry::client::{
    KnowledgeApi, KnowledgeClient, KnowledgeClientError, refusal,
};
use systemprompt_knowledge_entry::http::{KnowledgeHttpState, access, admin, assets, read, write};
use systemprompt_knowledge_entry::paths;
use systemprompt_models::RequestContext;
use systemprompt_models::knowledge::exchange::{
    KnowledgeRevisionConflict, KnowledgeSave, KnowledgeSearchQuery, KnowledgeTarget,
};
use systemprompt_models::knowledge::{KnowledgeInheritChange, KnowledgeVariantWrite};

use crate::backend::{ASSET, CURRENT_REVISION, DOCUMENT, Fail, TestBackend};

fn routes() -> Router<KnowledgeHttpState> {
    Router::new()
        .route(paths::TREE, get(read::tree))
        .route(paths::DOCUMENT, get(read::document))
        .route(paths::DOCUMENT_VARIANT, put(write::save_variant))
        .route(paths::DOCUMENT_REVISIONS, get(read::revisions))
        .route(paths::DOCUMENT_ACCESS, get(access::document_access))
        .route(paths::DOCUMENT_INHERIT, put(access::set_inherit))
        .route(paths::DOCUMENT_ASSETS, post(assets::upload))
        .route(paths::ASSET, get(assets::serve))
        .route(paths::SEARCH, post(read::search))
        .route(paths::ASSET_STREAM, get(assets::stream))
}

fn admin() -> Router<KnowledgeHttpState> {
    Router::new().route(paths::CONSOLE, get(admin::console))
}

async fn serve(backend: Arc<TestBackend>) -> KnowledgeClient {
    let installed = rustls::crypto::ring::default_provider().install_default();
    assert!(installed.is_ok() || rustls::crypto::CryptoProvider::get_default().is_some());
    let backend: DynKnowledgeBackend = backend;
    let caller = RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::new("knowledge-client"),
        Actor::user(UserId::new("reader-1")),
    );
    let app = Router::new()
        .nest(paths::KNOWLEDGE_BASE, routes())
        .nest(paths::ADMIN_KNOWLEDGE_BASE, admin())
        .with_state(KnowledgeHttpState::new(backend))
        .layer(Extension(caller));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    KnowledgeClient::new(
        &format!("http://{address}"),
        SessionToken::new("token"),
        reqwest::Client::new(),
    )
    .unwrap()
}

fn document() -> KnowledgeDocumentId {
    KnowledgeDocumentId::new(DOCUMENT)
}

#[tokio::test]
async fn the_client_reads_the_tree_and_a_document() {
    let client = serve(TestBackend::shared()).await;
    let tree = client.tree(Some("en")).await.unwrap();
    assert_eq!(tree.spaces.len(), 1);
    let read = client.read_document(&document(), None).await.unwrap();
    assert_eq!(read.variant.revision, CURRENT_REVISION);
}

#[tokio::test]
async fn a_stale_save_comes_back_as_a_revision_conflict() {
    let client = serve(TestBackend::shared()).await;
    let save = KnowledgeSave {
        expected_revision: Some(1),
        variant: KnowledgeVariantWrite {
            title: "Backups".into(),
            description: String::new(),
            body: String::new(),
            front_matter: serde_json::Map::new(),
            properties: std::collections::BTreeMap::new(),
        },
    };
    let error = client
        .save_variant(&document(), "en", &save)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        KnowledgeClientError::RevisionConflict(KnowledgeRevisionConflict { expected: 1, current })
            if current == CURRENT_REVISION
    ));
}

#[tokio::test]
async fn a_refusal_carries_its_status_and_key() {
    let client = serve(TestBackend::failing(Fail::Forbidden)).await;
    let error = client
        .access(&KnowledgeTarget::Document(document()))
        .await
        .unwrap_err();
    assert_eq!(error.key(), Some("knowledge_forbidden"));
    assert!(matches!(
        error,
        KnowledgeClientError::Refused { status: 403, .. }
    ));
}

#[tokio::test]
async fn an_empty_search_is_refused_as_empty_query() {
    let client = serve(TestBackend::shared()).await;
    let error = client
        .search(&KnowledgeSearchQuery::default())
        .await
        .unwrap_err();
    assert_eq!(error.key(), Some("empty_query"));
}

#[tokio::test]
async fn uploads_downloads_inheritance_and_the_console_round_trip() {
    let client = serve(TestBackend::shared()).await;
    let uploaded = client
        .upload_asset(&document(), "plan b.pdf", b"%PDF".to_vec())
        .await
        .unwrap();
    assert_eq!(uploaded.asset.name, "plan b.pdf");
    let file = client
        .download_asset(&KnowledgeAssetId::new(ASSET))
        .await
        .unwrap();
    assert_eq!(file.mimetype, "text/html");
    assert_eq!(file.bytes, b"<p>");
    let change = KnowledgeInheritChange {
        inherit: false,
        copy_inherited: true,
    };
    assert!(
        !client
            .set_inherit(&document(), change)
            .await
            .unwrap()
            .inherit_access
    );
    assert_eq!(client.console().await.unwrap().chunks, 4);
    assert!(
        client
            .list_revisions(&document(), "en")
            .await
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_body_that_is_no_envelope_is_kept_as_the_message() {
    let error = refusal(502, b"bad gateway");
    assert!(matches!(
        error,
        KnowledgeClientError::Refused { status: 502, key: None, ref message } if message == "bad gateway"
    ));
}

#[test]
fn a_taken_slug_comes_back_typed() {
    let error = refusal(
        409,
        br#"{"message":"the slug `hr` is already taken here","error_key":"slug_taken"}"#,
    );
    assert_eq!(error.key(), Some("slug_taken"));
    assert!(matches!(
        error,
        KnowledgeClientError::SlugTaken { ref message } if message.contains("hr")
    ));
}

#[tokio::test]
async fn a_file_streams_in_chunks_with_its_type_and_size() {
    use futures::StreamExt;
    let client = serve(TestBackend::shared()).await;
    let mut download = client
        .download_asset_stream(&KnowledgeAssetId::new(ASSET))
        .await
        .unwrap();
    assert_eq!(download.mimetype, "text/html");
    let mut bytes = Vec::new();
    while let Some(chunk) = download.body.next().await {
        bytes.extend_from_slice(&chunk.unwrap());
    }
    assert_eq!(bytes, b"<p>");
}

#[test]
fn the_console_goes_to_the_kernel_admin_base() {
    assert_eq!(paths::ADMIN_KNOWLEDGE_BASE, "/api/v1/admin/knowledge");
    assert_eq!(paths::CONSOLE, "/console");
    assert_eq!(paths::REINDEX, "/reindex");
}
