//! Language codes, the content hash, the input checks, the move rule and the
//! extension's schema.

use systemprompt_extension::Extension;
use systemprompt_knowledge::KnowledgeExtension;
use systemprompt_knowledge::language::{fts_config, is_language_code};
use systemprompt_knowledge::model::{
    KnowledgeInputError, KnowledgeVariantWrite, NewKnowledgeSpace, PropertySchema, RagMode,
    content_hash, is_document_slug, is_space_slug,
};
use systemprompt_knowledge::schema::{KNOWLEDGE_ROUTINES, KNOWLEDGE_SCHEMAS};

#[test]
fn language_codes_are_a_base_and_an_optional_region() {
    for code in ["es", "en", "ast", "es_ES", "pt-BR", "zh_Hant"] {
        assert!(is_language_code(code), "{code}");
    }
    for code in ["", "e", "ES", "spanish", "es_", "es_E", "es ES", "es_ES_x"] {
        assert!(!is_language_code(code), "{code}");
    }
}

#[test]
fn the_text_search_configuration_follows_the_base_language() {
    let cases = [
        ("es", "spanish"),
        ("es_ES", "spanish"),
        ("en-GB", "english"),
        ("nl", "dutch"),
        ("fr", "french"),
        ("de", "german"),
        ("pt_BR", "portuguese"),
        ("it", "italian"),
        ("ca", "simple"),
        ("", "simple"),
    ];
    for (code, config) in cases {
        assert_eq!(fts_config(code), config, "{code}");
    }
}

#[test]
fn the_content_hash_covers_title_description_and_body() {
    let base = content_hash("Title", "Description", "Body");
    assert_eq!(base.as_str().len(), 64);
    assert_eq!(base, content_hash("Title", "Description", "Body"));
    assert_ne!(base, content_hash("Title", "Description", "Body!"));
    assert_ne!(base, content_hash("Other", "Description", "Body"));
    assert_ne!(
        content_hash("ab", "", ""),
        content_hash("a", "b", ""),
        "moving text between fields changes the hash"
    );
}

fn new_space(slug: &str, langs: &[&str], default_lang: &str) -> NewKnowledgeSpace {
    NewKnowledgeSpace {
        slug: slug.to_owned(),
        name: "Handbook".to_owned(),
        default_lang: default_lang.to_owned(),
        langs: langs.iter().map(|lang| (*lang).to_owned()).collect(),
        properties: PropertySchema::default(),
    }
}

#[test]
fn a_new_space_needs_a_slug_languages_and_a_default_among_them() {
    new_space("handbook", &["en", "es"], "en")
        .check()
        .expect("valid");
    assert_eq!(
        new_space("Handbook", &["en"], "en").check(),
        Err(KnowledgeInputError::InvalidSlug("Handbook".to_owned()))
    );
    assert_eq!(
        new_space("handbook", &["english"], "english").check(),
        Err(KnowledgeInputError::InvalidLanguage("english".to_owned()))
    );
    assert_eq!(
        new_space("handbook", &["en"], "es").check(),
        Err(KnowledgeInputError::DefaultLanguageMissing("es".to_owned()))
    );
}

#[test]
fn slugs_are_lowercase_words_joined_by_dashes() {
    assert!(is_space_slug("team-handbook-2"));
    assert!(!is_space_slug(&"a".repeat(65)));
    assert!(is_document_slug(&"a".repeat(128)));
    assert!(!is_document_slug("-leading"));
    assert!(!is_document_slug("with space"));
}

#[test]
fn a_variant_needs_a_title() {
    let write = |title: &str| KnowledgeVariantWrite {
        title: title.to_owned(),
        description: String::new(),
        body: String::new(),
        front_matter: serde_json::Map::new(),
        properties: std::collections::BTreeMap::new(),
    };
    assert!(write("Onboarding").check().is_ok());
    assert_eq!(write("  ").check(), Err(KnowledgeInputError::InvalidTitle));
    assert_eq!(
        write(&"t".repeat(501)).check(),
        Err(KnowledgeInputError::InvalidTitle)
    );
}

#[test]
fn retrieval_modes_round_trip() {
    for mode in [RagMode::Default, RagMode::Always, RagMode::Never] {
        assert_eq!(mode.as_str().parse::<RagMode>(), Ok(mode));
    }
    assert!("sometimes".parse::<RagMode>().is_err());
}

#[test]
fn the_extension_owns_the_knowledge_tables_and_guards_pgvector() {
    assert_eq!(KnowledgeExtension.metadata().id, "knowledge");
    let tables: Vec<&str> = KNOWLEDGE_SCHEMAS
        .iter()
        .map(|(table, _, _)| *table)
        .collect();
    for table in [
        "knowledge_spaces",
        "knowledge_documents",
        "knowledge_variants",
        "knowledge_revisions",
        "knowledge_grants",
        "knowledge_access",
        "knowledge_chunks",
        "knowledge_rag_rules",
        "knowledge_index_jobs",
        "knowledge_query_cache",
        "knowledge_uploads",
        "knowledge_assets",
    ] {
        assert!(tables.contains(&table), "{table}");
    }
    for (table, sql, _) in KNOWLEDGE_SCHEMAS {
        assert!(
            sql.contains(&format!("CREATE TABLE IF NOT EXISTS {table} (")),
            "{table}"
        );
        assert!(!sql.contains("VECTOR("), "{table} needs no pgvector type");
        assert!(!sql.contains("CREATE EXTENSION"), "{table}");
        assert!(
            !sql.contains("BYTEA"),
            "{table}: the bytes live in file storage"
        );
    }
    let routine = KNOWLEDGE_ROUTINES.concat();
    assert!(routine.contains("pg_available_extensions"));
    assert!(routine.contains("insufficient_privilege"));
    assert!(routine.contains("vector(1536)"));
}
