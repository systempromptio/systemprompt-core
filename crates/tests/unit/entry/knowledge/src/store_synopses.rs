//! Synopses on a real database: a headingless chunk gets one, bound to its
//! text.
//!
//! The test returns early when no knowledge database is configured.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::UserId;
use systemprompt_knowledge::answer::service::AnswerFailure;
use systemprompt_knowledge::answer::synopsis::{
    ContextStrategy, Summarizer, Summarizers, SynopsisPrompt,
};
use systemprompt_knowledge::ingest::indexer::Indexer;
use systemprompt_knowledge_entry::backend::KnowledgeBackend;
use systemprompt_models::knowledge::exchange::KnowledgeCreate;
use systemprompt_models::knowledge::{
    KnowledgeVariantWrite, NewKnowledgeDocument, NewKnowledgeSpace, PropertySchema, RagMode,
};

use crate::store_fixture::{open, unique};

struct Situating;

#[async_trait]
impl Summarizer for Situating {
    async fn summarize(&self, prompt: &SynopsisPrompt) -> Result<String, AnswerFailure> {
        let language = if prompt.system.contains("Spanish (es)") {
            "es"
        } else {
            "other"
        };
        Ok(format!("\"Situated in {language}\""))
    }
}

struct Anyone;

impl Summarizers for Anyone {
    fn summarizer_for(&self, _owner: &UserId) -> Option<Arc<dyn Summarizer>> {
        Some(Arc::new(Situating))
    }
}

#[tokio::test]
async fn a_headingless_chunk_gets_a_synopsis_in_its_variant_language() {
    let Some(fixture) = open().await else { return };
    let owner = fixture.person("owner", &[]).await;
    let space = fixture
        .backend
        .create_space(
            &owner,
            &NewKnowledgeSpace {
                slug: unique("s"),
                name: "Synopses".to_owned(),
                default_lang: "es".to_owned(),
                langs: vec!["es".to_owned()],
                properties: PropertySchema::default(),
            },
        )
        .await
        .expect("a space");
    let read = fixture
        .backend
        .create_document(
            &owner,
            &KnowledgeCreate {
                document: NewKnowledgeDocument {
                    space: space.id,
                    parent: None,
                    position: None,
                    slug: unique("d"),
                    icon: None,
                    rag_mode: RagMode::Always,
                },
                lang: "es".to_owned(),
                variant: KnowledgeVariantWrite {
                    title: "Facturas".to_owned(),
                    description: String::new(),
                    body: "Las facturas se guardan seis años.".to_owned(),
                    front_matter: serde_json::Map::new(),
                    properties: std::collections::BTreeMap::new(),
                },
            },
        )
        .await
        .expect("a document");
    let document = read.document.id;
    fixture.indexed_document(&document).await;
    let indexer = Indexer::new(Arc::new(fixture.repo.clone()), None)
        .with_synopses(Arc::new(Anyone), ContextStrategy::Auto);
    let mut stored: Option<(Option<String>, bool)> = None;
    for _ in 0..50 {
        indexer.run_as(&owner.user_id).await.expect("the run");
        stored = sqlx::query_as(
            "SELECT synopsis, COALESCE(synopsis_hash = content_hash, false) FROM knowledge_chunks WHERE document_id = $1",
        )
        .bind(document.as_str())
        .fetch_optional(&fixture.pool)
        .await
        .expect("the chunk");
        if stored
            .as_ref()
            .is_some_and(|(synopsis, _)| synopsis.is_some())
        {
            break;
        }
    }
    assert_eq!(stored, Some((Some("Situated in es".to_owned()), true)));
}
