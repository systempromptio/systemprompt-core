//! The knowledge backend over the repository on a real database.
//!
//! Each test returns early when no knowledge database is configured (see
//! `store_fixture`); every name it writes is unique, so the tests share one
//! database and run in any order.

use systemprompt_identifiers::KnowledgeDocumentId;
use systemprompt_knowledge_entry::backend::{
    KnowledgeBackend, KnowledgeFailure, KnowledgeRequestCaller, KnowledgeTarget, KnowledgeUpload,
};
use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeCreate, KnowledgeQuestion, KnowledgeSave, KnowledgeSearchMode,
    KnowledgeSearchQuery, KnowledgeTextOnly, KnowledgeVectorState,
};
use systemprompt_models::knowledge::{
    KnowledgeDocumentMove, KnowledgeGrantChange, KnowledgeInheritChange, KnowledgeLevel,
    KnowledgeSubject, KnowledgeVariantWrite, NewKnowledgeDocument, NewKnowledgeSpace,
    PropertySchema, PropertyValue, RagMode,
};

use crate::store_fixture::{Fixture, open, unique};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\npixels";

fn write(title: &str, body: &str) -> KnowledgeVariantWrite {
    KnowledgeVariantWrite {
        title: title.to_owned(),
        description: String::new(),
        body: body.to_owned(),
        front_matter: serde_json::Map::new(),
        properties: std::collections::BTreeMap::new(),
    }
}

async fn space_with_document(
    fixture: &Fixture,
    owner: &KnowledgeRequestCaller,
    body: &str,
) -> KnowledgeDocumentId {
    let space = fixture
        .backend
        .create_space(
            owner,
            &NewKnowledgeSpace {
                slug: unique("s"),
                name: "Handbook".to_owned(),
                default_lang: "en".to_owned(),
                langs: vec!["en".to_owned(), "es".to_owned()],
                properties: PropertySchema::default(),
            },
        )
        .await
        .expect("a space");
    let created = fixture
        .backend
        .create_document(
            owner,
            &KnowledgeCreate {
                document: NewKnowledgeDocument {
                    space: space.id,
                    parent: None,
                    position: None,
                    slug: unique("d"),
                    icon: None,
                    rag_mode: RagMode::Always,
                },
                lang: "en".to_owned(),
                variant: write("Leave policy", body),
            },
        )
        .await
        .expect("a document");
    assert_eq!(created.level, KnowledgeLevel::Manage);
    assert_eq!(created.variant.revision, 1);
    created.document.id
}

#[tokio::test]
async fn an_owner_writes_and_a_stale_save_is_refused_with_the_current_revision() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let document = space_with_document(&fixture, &owner, "First text.").await;
    let saved = fixture
        .backend
        .save_variant(
            &owner,
            &document,
            "en",
            &KnowledgeSave {
                expected_revision: Some(1),
                variant: write("Leave policy", "Second text."),
            },
        )
        .await
        .expect("a save");
    assert_eq!(saved.revision, 2);
    let stale = fixture
        .backend
        .save_variant(
            &owner,
            &document,
            "en",
            &KnowledgeSave {
                expected_revision: Some(1),
                variant: write("Leave policy", "Lost text."),
            },
        )
        .await;
    match stale {
        Err(KnowledgeFailure::RevisionConflict(conflict)) => {
            assert_eq!((conflict.expected, conflict.current), (1, 2));
        },
        other => panic!("expected a revision conflict, got {other:?}"),
    }
    let fresh = fixture
        .backend
        .save_variant(
            &owner,
            &document,
            "es",
            &KnowledgeSave {
                expected_revision: Some(0),
                variant: write("Vacaciones", "Texto."),
            },
        )
        .await
        .expect("a new language");
    assert_eq!(fresh.revision, 1);
    let read = fixture
        .backend
        .read_document(&owner, &document, Some("es"))
        .await
        .expect("a read");
    assert_eq!(read.variant.title, "Vacaciones");
    assert_eq!(read.variants.len(), 2);
    let revisions = fixture
        .backend
        .list_revisions(&owner, &document, "en")
        .await
        .expect("revisions");
    assert_eq!(revisions.len(), 2);
    let outside = fixture
        .backend
        .save_variant(
            &owner,
            &document,
            "de",
            &KnowledgeSave {
                expected_revision: None,
                variant: write("Urlaub", "Text."),
            },
        )
        .await;
    assert!(
        matches!(outside, Err(KnowledgeFailure::Input(_))),
        "{outside:?}"
    );
}

#[tokio::test]
async fn access_follows_grants_roles_and_the_inheritance_cut() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let reader = fixture.person("reader", &[]).await;
    let role = unique("role");
    let member = fixture.person("member", &[role.as_str()]).await;
    let document = space_with_document(&fixture, &owner, "Body.").await;
    assert!(matches!(
        fixture
            .backend
            .read_document(&reader, &document, None)
            .await,
        Err(KnowledgeFailure::NotFound)
    ));
    let target = KnowledgeTarget::Document(document.clone());
    let panel = fixture
        .backend
        .set_grants(
            &owner,
            &target,
            &[
                KnowledgeGrantChange {
                    subject: KnowledgeSubject::user(&reader.user_id),
                    level: KnowledgeLevel::Read,
                },
                KnowledgeGrantChange {
                    subject: KnowledgeSubject::role(&role),
                    level: KnowledgeLevel::Write,
                },
            ],
        )
        .await
        .expect("grants");
    assert_eq!(panel.own.len(), 2);
    let read = fixture
        .backend
        .read_document(&reader, &document, None)
        .await
        .expect("granted read");
    assert_eq!(read.level, KnowledgeLevel::Read);
    let refused = fixture
        .backend
        .save_variant(
            &reader,
            &document,
            "en",
            &KnowledgeSave {
                expected_revision: None,
                variant: write("T", "x"),
            },
        )
        .await;
    assert!(matches!(refused, Err(KnowledgeFailure::Forbidden)));
    assert!(matches!(
        fixture.backend.set_grants(&reader, &target, &[]).await,
        Err(KnowledgeFailure::Forbidden)
    ));
    fixture
        .backend
        .save_variant(
            &member,
            &document,
            "en",
            &KnowledgeSave {
                expected_revision: None,
                variant: write("T", "by role"),
            },
        )
        .await
        .expect("a role writes");
    let tree = fixture.backend.tree(&reader, None).await.expect("a tree");
    assert!(tree.spaces.iter().any(|space| {
        space
            .documents
            .iter()
            .any(|entry| entry.document.id == document)
    }));
    fixture
        .backend
        .set_inherit(
            &owner,
            &document,
            KnowledgeInheritChange {
                inherit: false,
                copy_inherited: false,
            },
        )
        .await
        .expect("inheritance off");
    let still = fixture
        .backend
        .read_document(&reader, &document, None)
        .await;
    assert!(still.is_ok(), "an own grant survives the cut: {still:?}");
}

#[tokio::test]
async fn a_move_trash_and_restore_keep_the_tree_and_the_reader_honest() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let parent = space_with_document(&fixture, &owner, "Parent.").await;
    let read = fixture
        .backend
        .read_document(&owner, &parent, None)
        .await
        .expect("the parent");
    let child = fixture
        .backend
        .create_document(
            &owner,
            &KnowledgeCreate {
                document: NewKnowledgeDocument {
                    space: read.document.space.clone(),
                    parent: None,
                    position: None,
                    slug: unique("c"),
                    icon: None,
                    rag_mode: RagMode::Default,
                },
                lang: "en".to_owned(),
                variant: write("Child", "Child."),
            },
        )
        .await
        .expect("a child")
        .document
        .id;
    let moved = fixture
        .backend
        .move_document(
            &owner,
            &child,
            &KnowledgeDocumentMove {
                parent: Some(parent.clone()),
                position: None,
            },
        )
        .await
        .expect("a move");
    assert_eq!(moved.parent.as_ref(), Some(&parent));
    let loop_move = fixture
        .backend
        .move_document(
            &owner,
            &parent,
            &KnowledgeDocumentMove {
                parent: Some(child.clone()),
                position: None,
            },
        )
        .await;
    assert!(matches!(loop_move, Err(KnowledgeFailure::InvalidMove)));
    let trashed = fixture
        .backend
        .trash_document(&owner, &parent)
        .await
        .expect("trash");
    assert!(trashed.trashed_at.is_some());
    let tree = fixture.backend.tree(&owner, None).await.expect("a tree");
    let space = tree
        .spaces
        .iter()
        .find(|space| space.space.id == read.document.space)
        .expect("the owner's space");
    assert!(space.documents.is_empty(), "the trashed subtree is hidden");
    let restored = fixture
        .backend
        .restore_document(&owner, &parent)
        .await
        .expect("restore");
    assert!(restored.trashed_at.is_none());
    let tree = fixture.backend.tree(&owner, None).await.expect("a tree");
    let space = tree
        .spaces
        .iter()
        .find(|space| space.space.id == read.document.space)
        .expect("the owner's space");
    let order: Vec<_> = space
        .documents
        .iter()
        .map(|e| e.document.id.clone())
        .collect();
    assert_eq!(order, vec![parent, child], "parents come first");
}

#[tokio::test]
async fn search_and_answers_read_only_what_the_caller_may_read() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let stranger = fixture.person("stranger", &[]).await;
    let word = unique("zebracorn").replace('-', "");
    let document = space_with_document(
        &fixture,
        &owner,
        &format!("# Leave\n\nEvery employee may take {word} days off."),
    )
    .await;
    fixture.indexed_document(&document).await;
    let query = KnowledgeSearchQuery {
        query: word.clone(),
        ..KnowledgeSearchQuery::default()
    };
    let found = fixture
        .backend
        .search(&owner, &query)
        .await
        .expect("search");
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.hits[0].document, document);
    assert_eq!(found.hits[0].heading_path, vec!["Leave".to_owned()]);
    assert_eq!(
        found.mode,
        KnowledgeSearchMode::TextOnly {
            why: KnowledgeTextOnly::NoEmbedder
        }
    );
    let hidden = fixture
        .backend
        .search(&stranger, &query)
        .await
        .expect("search");
    assert!(hidden.hits.is_empty());
    let undeclared = KnowledgeSearchQuery {
        query: word.clone(),
        properties: [("team".to_owned(), PropertyValue::Text("hr".to_owned()))].into(),
        ..KnowledgeSearchQuery::default()
    };
    assert!(matches!(
        fixture.backend.search(&owner, &undeclared).await,
        Err(KnowledgeFailure::Property(_))
    ));
    assert!(matches!(
        fixture
            .backend
            .search(&owner, &KnowledgeSearchQuery::default())
            .await,
        Err(KnowledgeFailure::EmptyQuery)
    ));
    let question = KnowledgeQuestion {
        question: word.clone(),
        ..KnowledgeQuestion::default()
    };
    match fixture.backend.answer(&owner, &question).await {
        Ok(KnowledgeAnswer::Answered { citations, .. }) => {
            assert_eq!(citations[0].hit.document, document);
        },
        other => panic!("expected an answer, got {other:?}"),
    }
    assert!(matches!(
        fixture.backend.answer(&stranger, &question).await,
        Ok(KnowledgeAnswer::NotFound { .. })
    ));
    assert!(matches!(
        fixture.bare.answer(&owner, &question).await,
        Err(KnowledgeFailure::AnswerUnavailable(_))
    ));
}

#[tokio::test]
async fn files_are_attached_once_read_whole_and_hidden_from_strangers() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let stranger = fixture.person("stranger", &[]).await;
    let document = space_with_document(&fixture, &owner, "Body.").await;
    // Why: the database outlives each run's in-memory storage, so the bytes
    // are made unique and never match a file a past run stored.
    let bytes = [PNG, unique("x").as_bytes()].concat();
    let upload = || KnowledgeUpload {
        name: "chart.png".to_owned(),
        bytes: bytes.clone(),
    };
    let first = fixture
        .backend
        .upload_asset(&owner, &document, upload())
        .await
        .expect("an upload");
    assert_eq!(first.asset.mimetype, "image/png");
    assert!(first.asset.inline && !first.deduplicated);
    let again = fixture
        .backend
        .upload_asset(&owner, &document, upload())
        .await
        .expect("the same bytes");
    assert!(again.deduplicated);
    assert_eq!(again.asset.id, first.asset.id);
    let listed = fixture
        .backend
        .list_assets(&owner, &document)
        .await
        .expect("a list");
    assert_eq!(listed.assets.len(), 1);
    let opened = fixture
        .backend
        .open_asset(&owner, &first.asset.id)
        .await
        .expect("an open");
    assert_eq!(opened.bytes, bytes);
    assert!(matches!(
        fixture.backend.open_asset(&stranger, &first.asset.id).await,
        Err(KnowledgeFailure::NotFound)
    ));
    assert!(matches!(
        fixture
            .backend
            .upload_asset(&stranger, &document, upload())
            .await,
        Err(KnowledgeFailure::NotFound)
    ));
    let big = KnowledgeUpload {
        name: "big.txt".to_owned(),
        bytes: vec![b'a'; 2048],
    };
    assert!(matches!(
        fixture.backend.upload_asset(&owner, &document, big).await,
        Err(KnowledgeFailure::TooLarge { limit: 1024 })
    ));
}

#[tokio::test]
async fn the_console_and_the_reindex_answer_administrators_and_people_are_found() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let admin = fixture.person("admin", &["admin"]).await;
    space_with_document(&fixture, &owner, "Body.").await;
    assert!(matches!(
        fixture.backend.console(&owner).await,
        Err(KnowledgeFailure::Forbidden)
    ));
    let console = fixture.backend.console(&admin).await.expect("a console");
    assert!(console.spaces >= 1 && console.variants >= 1);
    assert_eq!(console.vectors, KnowledgeVectorState::NoEmbedder);
    assert!(matches!(
        fixture.backend.reindex(&owner).await,
        Err(KnowledgeFailure::Forbidden)
    ));
    let queued = fixture.backend.reindex(&admin).await.expect("a reindex");
    assert!(queued.queued >= 1);
    fixture.indexed().await;
    let found = fixture
        .backend
        .people(&owner, owner.user_id.as_str(), Some(5))
        .await
        .expect("people");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, owner.user_id);
}

#[tokio::test]
async fn a_second_space_with_a_taken_slug_is_refused_as_slug_taken() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let slug = unique("dup");
    let space = |slug: &str| NewKnowledgeSpace {
        slug: slug.to_owned(),
        name: "Handbook".to_owned(),
        default_lang: "en".to_owned(),
        langs: vec!["en".to_owned()],
        properties: PropertySchema::default(),
    };
    fixture
        .backend
        .create_space(&owner, &space(&slug))
        .await
        .expect("the first space");
    let taken = fixture.backend.create_space(&owner, &space(&slug)).await;
    assert!(matches!(taken, Err(KnowledgeFailure::SlugTaken { slug: ref s }) if *s == slug));
}
