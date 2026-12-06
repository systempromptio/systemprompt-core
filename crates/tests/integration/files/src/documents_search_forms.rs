use systemprompt_files::documents::models::{
    NewDocument, NewRevision, RevisionAttribution, RevisionOrigin, SubjectPairs,
};
use systemprompt_files::documents::repository::{
    DocumentRepositories, DocumentRepository, HeadMove, SEARCH_QUERY_MAX_CHARS, SearchPage,
    SearchQuery,
};
use systemprompt_identifiers::{ContentHash, DocumentId, DocumentRevisionId, UserId};
use systemprompt_models::documents::{ActorKind, DocumentFormat};
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_traits::StoredFileId;
use uuid::Uuid;

use crate::documents_service_fixture::core_blob_holders;

const SIMPLE: &str = "simple";

async fn repos() -> DocumentRepositories {
    DocumentRepositories::new(&test_db_pool().await, core_blob_holders())
}

fn word() -> String {
    format!("w{}", Uuid::new_v4().simple())
}

fn user() -> UserId {
    UserId::new(format!("search-{}", Uuid::new_v4().simple()))
}

async fn indexed(
    repos: &DocumentRepositories,
    owner: &UserId,
    text: &str,
    config: &str,
) -> DocumentId {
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
    let content = ContentHash::try_new(format!(
        "{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    ))
    .expect("64 hex chars");
    repos
        .blobs
        .upsert(
            &content,
            10,
            &StoredFileId::new(format!("documents/blobs/{}", content.as_str())),
        )
        .await
        .expect("upsert blob");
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
        .expect("insert revision")
        .id;
    let mut tx = repos.documents.begin().await.expect("begin");
    let moved = DocumentRepository::move_head(
        &mut tx,
        HeadMove {
            document: &document,
            expected: None,
            new: &revision,
            lock_holder: None,
        },
    )
    .await
    .expect("move head");
    tx.commit().await.expect("commit");
    assert!(moved, "the indexed revision is the head");
    repos
        .text_index
        .upsert(&document, &revision, text, config)
        .await
        .expect("index");
    document
}

async fn search_page(
    repos: &DocumentRepositories,
    who: &UserId,
    query: &str,
    config: &str,
    limit: i64,
    offset: i64,
) -> Vec<DocumentId> {
    repos
        .text_index
        .search(
            SearchQuery {
                text: query,
                text_config: config,
            },
            &SubjectPairs::default(),
            who,
            SearchPage { limit, offset },
        )
        .await
        .expect("search")
        .into_iter()
        .map(|(document, _)| document.id)
        .collect()
}

async fn search(repos: &DocumentRepositories, who: &UserId, query: &str) -> Vec<DocumentId> {
    search_page(repos, who, query, SIMPLE, 50, 0).await
}

#[tokio::test]
async fn a_sentence_question_finds_its_document_through_the_any_word_form() {
    let repos = repos().await;
    let owner = user();
    let (topic, place) = (word(), word());
    let doc = indexed(
        &repos,
        &owner,
        &format!("the {topic} forecast for {place} next year"),
        SIMPLE,
    )
    .await;

    let hits = search(&repos, &owner, &format!("what does the {topic} plan say")).await;
    assert_eq!(hits, vec![doc]);
}

#[tokio::test]
async fn an_exact_phrase_that_matches_keeps_the_every_term_form() {
    let repos = repos().await;
    let owner = user();
    let (first, second) = (word(), word());
    let together = indexed(
        &repos,
        &owner,
        &format!("{first} {second} together"),
        SIMPLE,
    )
    .await;
    let apart = indexed(&repos, &owner, &format!("{second} then {first}"), SIMPLE).await;

    assert_eq!(
        search(&repos, &owner, &format!("\"{first} {second}\"")).await,
        vec![together.clone()]
    );
    let both = search(&repos, &owner, &format!("{first} {second}")).await;
    assert_eq!(both.len(), 2);
    assert!(both.contains(&together) && both.contains(&apart));
}

#[tokio::test]
async fn an_exclusion_holds_in_both_forms_and_a_query_of_exclusions_finds_nothing() {
    let repos = repos().await;
    let owner = user();
    let (kept, dropped, missing) = (word(), word(), word());
    let clean = indexed(&repos, &owner, &format!("{kept} alone"), SIMPLE).await;
    indexed(&repos, &owner, &format!("{kept} with {dropped}"), SIMPLE).await;

    assert_eq!(
        search(&repos, &owner, &format!("{kept} -{dropped}")).await,
        vec![clean.clone()]
    );
    assert_eq!(
        search(&repos, &owner, &format!("{kept} {missing} -{dropped}")).await,
        vec![clean]
    );
    assert!(
        search(&repos, &owner, &format!("-{dropped}"))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_document_the_caller_cannot_see_neither_appears_nor_decides_the_form() {
    let repos = repos().await;
    let owner = user();
    let stranger = user();
    let (first, second) = (word(), word());
    let hidden = indexed(&repos, &stranger, &format!("{first} {second}"), SIMPLE).await;
    let partial = indexed(&repos, &owner, &format!("only {first} here"), SIMPLE).await;
    let query = format!("{first} {second}");

    assert_eq!(search(&repos, &owner, &query).await, vec![partial]);
    assert_eq!(search(&repos, &stranger, &query).await, vec![hidden]);
}

#[tokio::test]
async fn every_page_of_one_query_uses_the_same_form_and_order() {
    let repos = repos().await;
    let owner = user();
    let (a, b, c, absent) = (word(), word(), word(), word());
    let three = indexed(&repos, &owner, &format!("{a} {b} {c}"), SIMPLE).await;
    let two = indexed(&repos, &owner, &format!("{a} {b} filler"), SIMPLE).await;
    let one = indexed(&repos, &owner, &format!("{c} filler filler"), SIMPLE).await;
    let query = format!("{a} {b} {c} {absent}");

    let whole = search(&repos, &owner, &query).await;
    assert_eq!(whole.len(), 3);
    assert_eq!(whole[0], three);
    let mut paged = Vec::new();
    for offset in 0..4 {
        paged.extend(search_page(&repos, &owner, &query, SIMPLE, 1, offset).await);
    }
    assert_eq!(paged, whole);
    assert!(whole.contains(&two) && whole.contains(&one));

    let strict = format!("{a} {b}");
    let first = search_page(&repos, &owner, &strict, SIMPLE, 1, 0).await;
    let second = search_page(&repos, &owner, &strict, SIMPLE, 1, 1).await;
    let third = search_page(&repos, &owner, &strict, SIMPLE, 1, 2).await;
    let mut strict_pages: Vec<_> = first.into_iter().chain(second).collect();
    strict_pages.sort();
    let mut expected = vec![three, two];
    expected.sort();
    assert_eq!(strict_pages, expected);
    assert!(
        third.is_empty(),
        "the every-term form holds on a later page"
    );
}

#[tokio::test]
async fn rows_built_with_another_configuration_are_searched_once_rebuilt() {
    let repos = repos().await;
    let owner = user();
    let term = word();
    let doc = indexed(&repos, &owner, &format!("{term} written"), "english").await;

    assert!(search(&repos, &owner, &term).await.is_empty());
    assert_eq!(
        search_page(&repos, &owner, &term, "english", 10, 0).await,
        vec![doc.clone()]
    );
    while repos
        .text_index
        .reconfigure_batch(SIMPLE, 500)
        .await
        .expect("reconfigure")
        > 0
    {}
    assert_eq!(search(&repos, &owner, &term).await, vec![doc]);
}

#[tokio::test]
async fn an_exclusion_on_a_hidden_document_changes_nothing_the_caller_sees() {
    let repos = repos().await;
    let owner = user();
    let stranger = user();
    let (kept, dropped) = (word(), word());
    indexed(&repos, &stranger, &format!("{kept} {dropped}"), SIMPLE).await;
    let hidden_clean = indexed(&repos, &stranger, &format!("{kept} only"), SIMPLE).await;
    let mine = indexed(&repos, &owner, &format!("{kept} mine"), SIMPLE).await;

    assert_eq!(
        search(&repos, &owner, &format!("{kept} -{dropped}")).await,
        vec![mine.clone()]
    );
    assert_eq!(search(&repos, &owner, &kept).await, vec![mine]);
    assert!(
        !search(&repos, &owner, &format!("{kept} -{dropped}"))
            .await
            .contains(&hidden_clean)
    );
}

#[tokio::test]
async fn a_long_query_is_cut_and_still_answers() {
    let repos = repos().await;
    let owner = user();
    let term = word();
    let doc = indexed(&repos, &owner, &format!("{term} present"), SIMPLE).await;
    let long = format!("{term} {}", "filler ".repeat(200));
    assert!(long.chars().count() > SEARCH_QUERY_MAX_CHARS);
    assert_eq!(search(&repos, &owner, &long).await, vec![doc]);
}

#[tokio::test]
async fn only_an_installed_text_search_configuration_exists() {
    let repos = repos().await;
    for installed in ["simple", "english", "pg_catalog.simple"] {
        assert!(
            repos
                .text_index
                .text_config_exists(installed)
                .await
                .expect("probe"),
            "{installed}"
        );
    }
    assert!(
        !repos
            .text_index
            .text_config_exists("no_such_text_config")
            .await
            .expect("probe")
    );
}
