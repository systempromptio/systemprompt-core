//! Every domain failure of the knowledge services maps to the failure the routes and tools answer.

use std::sync::Arc;

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::KnowledgeError;
use systemprompt_knowledge::answer::service::{AnswerError, AnswerFailure};
use systemprompt_knowledge::assets::limits::AssetRefusal;
use systemprompt_knowledge::assets::service::AssetError;
use systemprompt_knowledge::ingest::store::IndexStoreError;
use systemprompt_knowledge::search::service::SearchError;
use systemprompt_knowledge_entry::backend::KnowledgeFailure;
use systemprompt_models::knowledge::{KnowledgeInputError, KnowledgeLevel, PropertyError};

fn key(failure: impl Into<KnowledgeFailure>) -> &'static str {
    failure.into().key()
}

fn store() -> IndexStoreError {
    IndexStoreError(Box::new(std::io::Error::other("down")))
}

#[test]
fn store_errors_map_to_what_the_caller_can_act_on() {
    let doc = KnowledgeDocumentId::new("doc");
    let cases: Vec<(KnowledgeError, &str)> = vec![
        (
            KnowledgeError::Database(sqlx::Error::PoolTimedOut),
            "knowledge_unavailable",
        ),
        (
            KnowledgeError::Database(sqlx::Error::RowNotFound),
            "internal",
        ),
        (
            KnowledgeError::Property(PropertyError::Unknown("x".to_owned())),
            "invalid_property",
        ),
        (
            KnowledgeError::Input(KnowledgeInputError::InvalidName),
            "invalid_input",
        ),
        (
            KnowledgeError::SpaceNotFound(KnowledgeSpaceId::new("s")),
            "knowledge_not_found",
        ),
        (
            KnowledgeError::DocumentNotFound(doc.clone()),
            "knowledge_not_found",
        ),
        (KnowledgeError::Trashed(doc.clone()), "knowledge_not_found"),
        (
            KnowledgeError::LanguageNotInSpace {
                lang: "de".to_owned(),
                space: KnowledgeSpaceId::new("s"),
            },
            "invalid_input",
        ),
        (
            KnowledgeError::MoveIntoOwnSubtree(doc.clone()),
            "invalid_move",
        ),
        (KnowledgeError::MoveAcrossSpaces(doc), "invalid_move"),
        (
            KnowledgeError::SiblingSlugTaken {
                slug: "a".to_owned(),
            },
            "invalid_input",
        ),
        (
            KnowledgeError::SpaceSlugTaken {
                slug: "a".to_owned(),
            },
            "invalid_input",
        ),
        (
            KnowledgeError::Forbidden {
                needed: KnowledgeLevel::Write,
            },
            "knowledge_forbidden",
        ),
        (KnowledgeError::Corrupt("access level"), "internal"),
    ];
    for (error, expected) in cases {
        let shown = error.to_string();
        assert_eq!(key(error), expected, "{shown}");
    }
}

#[test]
fn a_taken_slug_names_the_slug_and_a_foreign_language_names_the_language() {
    let failure = KnowledgeFailure::from(KnowledgeError::SpaceSlugTaken {
        slug: "hr".to_owned(),
    });
    assert!(matches!(
        failure,
        KnowledgeFailure::Input(KnowledgeInputError::InvalidSlug(slug)) if slug == "hr"
    ));
    let failure = KnowledgeFailure::from(KnowledgeError::LanguageNotInSpace {
        lang: "de".to_owned(),
        space: KnowledgeSpaceId::new("s"),
    });
    assert!(matches!(
        failure,
        KnowledgeFailure::Input(KnowledgeInputError::InvalidLanguage(lang)) if lang == "de"
    ));
}

#[test]
fn asset_search_and_answer_errors_map_by_kind() {
    assert_eq!(key(AssetError::NotFound), "knowledge_not_found");
    assert_eq!(key(AssetError::Forbidden), "knowledge_forbidden");
    assert!(matches!(
        KnowledgeFailure::from(AssetError::Refused(AssetRefusal::TooLarge {
            size: 9,
            limit: 4
        })),
        KnowledgeFailure::TooLarge { limit: 4 }
    ));
    for refusal in [
        AssetRefusal::Empty,
        AssetRefusal::NoName,
        AssetRefusal::NameTooLong,
        AssetRefusal::NameHasPath,
    ] {
        assert_eq!(key(AssetError::Refused(refusal)), "asset_refused");
    }
    assert_eq!(key(AssetError::Store(store())), "knowledge_unavailable");
    assert_eq!(key(store()), "knowledge_unavailable");
    assert_eq!(key(SearchError::EmptyQuery), "empty_query");
    assert_eq!(key(SearchError::Store(store())), "search_unavailable");
    assert_eq!(
        key(AnswerError::Search(SearchError::EmptyQuery)),
        "empty_query"
    );
    assert_eq!(
        key(AnswerError::Search(SearchError::Store(store()))),
        "answer_unavailable"
    );
    let cause = Arc::new(std::io::Error::other("no model"));
    assert_eq!(
        key(AnswerError::Model(AnswerFailure::NotConfigured(cause))),
        "answer_unavailable"
    );
}
