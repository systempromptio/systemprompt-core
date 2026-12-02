//! Typed properties: a space's schema and the check of a variant's values.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_models::knowledge::{
    PropertyDefinition, PropertyError, PropertyOption, PropertySchema, PropertyType, PropertyValue,
    PropertyValues,
};

use crate::error::KnowledgeError;
use crate::model::{KnowledgeSpace, KnowledgeVariantWrite};

pub fn check_variant(
    space: &KnowledgeSpace,
    lang: &str,
    write: &KnowledgeVariantWrite,
) -> Result<(), KnowledgeError> {
    write.check()?;
    if !space.langs.iter().any(|known| known == lang) {
        return Err(KnowledgeError::LanguageNotInSpace {
            lang: lang.to_owned(),
            space: space.id.clone(),
        });
    }
    space.properties.validate(&write.properties)?;
    Ok(())
}
