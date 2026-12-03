//! The knowledge index configuration and the link key derivation.

use systemprompt_identifiers::{ModelId, ProviderId};
use systemprompt_knowledge::answer::synopsis::ContextStrategy;
use systemprompt_knowledge_entry::ai::{
    EMBEDDING_MODEL, EMBEDDING_PROVIDER, KnowledgeConfigError, KnowledgeIndexConfig,
};

#[test]
fn no_file_and_an_empty_file_take_dynbrains_model_under_auto() {
    let missing = KnowledgeIndexConfig::load(std::path::Path::new("/nonexistent/services"))
        .expect("an absent file is the default");
    assert_eq!(missing, KnowledgeIndexConfig::default());
    assert_eq!(
        missing.embedding.provider,
        ProviderId::new(EMBEDDING_PROVIDER)
    );
    assert_eq!(missing.embedding.model, ModelId::new(EMBEDDING_MODEL));
    assert_eq!(missing.context, ContextStrategy::Auto);
    assert_eq!(KnowledgeIndexConfig::parse("").expect("empty"), missing);
}

#[test]
fn the_file_names_the_embedding_model_and_the_context_strategy() {
    let config = KnowledgeIndexConfig::parse(
        "embedding:\n  provider: gemini\n  model: gemini-embedding-001\ncontext: heading_llm\n",
    )
    .expect("parses");
    assert_eq!(config.embedding.provider, ProviderId::new("gemini"));
    assert_eq!(config.embedding.model, ModelId::new("gemini-embedding-001"));
    assert_eq!(config.context, ContextStrategy::HeadingLlm);
}

#[test]
fn a_typo_refuses_the_build_rather_than_reembedding_silently() {
    assert!(matches!(
        KnowledgeIndexConfig::parse("embeding:\n  model: x\n"),
        Err(KnowledgeConfigError::Yaml(_))
    ));
    assert!(matches!(
        KnowledgeIndexConfig::parse("context: smart\n"),
        Err(KnowledgeConfigError::Context(name)) if name == "smart"
    ));
}
