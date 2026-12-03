//! [`KnowledgeIndexConfig`]: the embedding model and context strategy the index is built with.
//!
//! Read from `<services>/knowledge/config.yaml`. `embedding` names the
//! provider and the catalog model every chunk is embedded with, the way
//! `ai.default_image_model` names a catalog model; `context` is how a chunk
//! is situated before it is embedded (`auto`, `heading`, `llm`,
//! `heading_llm`, `document` or `off`). An instance without the file, or a
//! file without a key, gets dynbrain's choice: `text-embedding-3-large` on
//! `openai` under `auto`. A file that does not parse refuses the build, so a
//! typo never re-embeds the whole index with another model silently.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use serde::Deserialize;
use systemprompt_identifiers::{ModelId, ProviderId};
use systemprompt_knowledge::answer::synopsis::ContextStrategy;

use super::{EMBEDDING_MODEL, EMBEDDING_PROVIDER};

pub const CONFIG_DIR: &str = "knowledge";
pub const CONFIG_FILE: &str = "config.yaml";

/// The provider and catalog model every chunk is embedded with.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeEmbeddingModel {
    pub provider: ProviderId,
    pub model: ModelId,
}

impl Default for KnowledgeEmbeddingModel {
    fn default() -> Self {
        Self {
            provider: ProviderId::new(EMBEDDING_PROVIDER),
            model: ModelId::new(EMBEDDING_MODEL),
        }
    }
}

/// The knowledge index's configuration; see the module docs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnowledgeIndexConfig {
    pub embedding: KnowledgeEmbeddingModel,
    pub context: ContextStrategy,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    #[serde(default)]
    embedding: Option<KnowledgeEmbeddingModel>,
    #[serde(default)]
    context: Option<String>,
}

/// Why the knowledge index configuration could not be read.
#[derive(Debug, thiserror::Error)]
pub enum KnowledgeConfigError {
    #[error("the knowledge config could not be read")]
    Read(#[source] std::io::Error),
    #[error("the knowledge config is not valid YAML of the expected shape")]
    Yaml(#[from] serde_yaml::Error),
    #[error("`context` is one of auto, heading, llm, heading_llm, document or off, not `{0}`")]
    Context(String),
}

impl KnowledgeIndexConfig {
    pub fn parse(text: &str) -> Result<Self, KnowledgeConfigError> {
        let file: Option<ConfigFile> = serde_yaml::from_str(text)?;
        let file = file.unwrap_or_default();
        let context = match file.context {
            None => ContextStrategy::default(),
            Some(name) => {
                ContextStrategy::parse(&name).ok_or(KnowledgeConfigError::Context(name))?
            },
        };
        Ok(Self {
            embedding: file.embedding.unwrap_or_default(),
            context,
        })
    }

    pub fn load(services_root: &Path) -> Result<Self, KnowledgeConfigError> {
        let path = services_root.join(CONFIG_DIR).join(CONFIG_FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(KnowledgeConfigError::Read(error)),
        }
    }
}
