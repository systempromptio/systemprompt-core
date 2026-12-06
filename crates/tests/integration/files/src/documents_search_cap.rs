use systemprompt_files::documents::models::{
    NewDocument, NewRevision, RevisionAttribution, RevisionOrigin, SubjectPairs,
};
use systemprompt_files::documents::repository::{
    DocumentRepositories, DocumentRepository, HeadMove, SEARCH_CANDIDATES, SearchPage, SearchQuery,
};
use systemprompt_identifiers::{ContentHash, DocumentId, DocumentRevisionId, UserId};
use systemprompt_models::documents::{ActorKind, DocumentFormat};
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_traits::StoredFileId;
use uuid::Uuid;

use crate::documents_service_fixture::core_blob_holders;

const HIDDEN: i64 = SEARCH_CANDIDATES + 1;

fn word() -> String {
    format!("c{}", Uuid::new_v4().simple())
}

fn hash() -> ContentHash {
    ContentHash::try_new(format!(
        "{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    ))
    .expect("64 hex chars")
}

async fn seed_hidden(stranger: &UserId, text: &str) {
    let pool = test_db_pool().await.write_pool();
    let content = hash();
    sqlx::query(
        "INSERT INTO document_blobs (content_sha256, size_bytes, storage_id)
         VALUES ($1, 1, 'documents/blobs/' || $1)",
    )
    .bind(content.as_str())
    .execute(&*pool)
    .await
    .expect("blob");
    sqlx::query(
        "WITH docs AS (
             INSERT INTO documents (name, format, mime_type, owner_user_id, created_by)
             SELECT 'hidden-' || g || '-' || $2, 'markdown', 'text/markdown', $1, $1
             FROM generate_series(1, $5::int) g
             RETURNING id),
         revs AS (
             INSERT INTO document_revisions
                 (document_id, content_sha256, author_user_id, actor_kind, origin_kind)
             SELECT id, $3, $1, 'user', 'api' FROM docs
             RETURNING id, document_id)
         INSERT INTO document_text_index (document_id, revision_id, plain_text, body, text_config)
         SELECT document_id, id, $4, to_tsvector('simple', $4), 'simple' FROM revs",
    )
    .bind(stranger.as_str())
    .bind(Uuid::new_v4().simple().to_string())
    .bind(content.as_str())
    .bind(text)
    .bind(i32::try_from(HIDDEN).expect("fits"))
    .execute(&*pool)
    .await
    .expect("seed hidden documents");
}

async fn visible(repos: &DocumentRepositories, owner: &UserId, text: &str) -> DocumentId {
    let document = repos
        .documents
        .insert(NewDocument {
            folder_id: None,
            name: word(),
            format: DocumentFormat::Markdown,
            mime_type: "text/markdown".to_owned(),
            template_id: None,
            owner_user_id: owner.clone(),
            created_by: owner.clone(),
        })
        .await
        .expect("insert document")
        .id;
    let content = hash();
    repos
        .blobs
        .upsert(
            &content,
            10,
            &StoredFileId::new(format!("documents/blobs/{}", content.as_str())),
        )
        .await
        .expect("blob");
    let revision = repos
        .revisions
        .insert(NewRevision {
            id: DocumentRevisionId::generate(),
            document_id: document.clone(),
            parent_revision_id: None,
            content_sha256: content,
            author_user_id: owner.clone(),
            actor_kind: ActorKind::User,
            origin: RevisionOrigin::Api,
            message: None,
            edit_ops: None,
            attribution: RevisionAttribution::default(),
        })
        .await
        .expect("revision")
        .id;
    let mut tx = repos.documents.begin().await.expect("begin");
    let head = HeadMove {
        document: &document,
        expected: None,
        new: &revision,
        lock_holder: None,
    };
    assert!(
        DocumentRepository::move_head(&mut tx, head)
            .await
            .expect("head")
    );
    tx.commit().await.expect("commit");
    repos
        .text_index
        .upsert(&document, &revision, text, "simple")
        .await
        .expect("index");
    document
}

async fn search(repos: &DocumentRepositories, who: &UserId, query: &str) -> Vec<DocumentId> {
    repos
        .text_index
        .search(
            SearchQuery {
                text: query,
                text_config: "simple",
            },
            &SubjectPairs::default(),
            who,
            SearchPage {
                limit: 10,
                offset: 0,
            },
        )
        .await
        .expect("search")
        .into_iter()
        .map(|(document, _)| document.id)
        .collect()
}

#[tokio::test]
async fn hidden_every_term_rows_above_the_cap_do_not_hide_a_visible_strict_match() {
    let repos = DocumentRepositories::new(&test_db_pool().await, core_blob_holders());
    let (owner, stranger) = (UserId::new(word()), UserId::new(word()));
    let (first, second) = (word(), word());
    seed_hidden(&stranger, &format!("{first} {second}")).await;
    let strict = visible(&repos, &owner, &format!("{first} {second} here")).await;
    visible(&repos, &owner, &format!("{first} alone")).await;

    assert_eq!(
        search(&repos, &owner, &format!("{first} {second}")).await,
        vec![strict]
    );
}

#[tokio::test]
async fn hidden_every_term_rows_above_the_cap_do_not_hide_a_visible_any_term_match() {
    let repos = DocumentRepositories::new(&test_db_pool().await, core_blob_holders());
    let (owner, stranger) = (UserId::new(word()), UserId::new(word()));
    let (first, second) = (word(), word());
    seed_hidden(&stranger, &format!("{first} {second}")).await;
    let partial = visible(&repos, &owner, &format!("{first} alone")).await;

    assert_eq!(
        search(&repos, &owner, &format!("{first} {second}")).await,
        vec![partial]
    );
}
