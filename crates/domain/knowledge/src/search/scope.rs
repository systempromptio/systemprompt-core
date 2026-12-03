//! What a reader may see, fixed before any ranking.
//!
//! The knowledge access rules resolve a reader to the spaces they may read and
//! the documents they were granted outside those spaces. Both arms of the
//! search take this scope inside their SQL, so a chunk the reader may not read
//! is never a candidate and never moves another result's rank. An empty scope
//! reads nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};

/// The spaces and documents one reader may read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReaderScope {
    pub spaces: BTreeSet<KnowledgeSpaceId>,
    pub documents: BTreeSet<KnowledgeDocumentId>,
}

impl ReaderScope {
    pub fn is_empty(&self) -> bool {
        self.spaces.is_empty() && self.documents.is_empty()
    }

    pub fn admits(&self, space: &KnowledgeSpaceId, document: &KnowledgeDocumentId) -> bool {
        self.spaces.contains(space) || self.documents.contains(document)
    }

    #[must_use]
    pub fn narrowed(&self, spaces: &[KnowledgeSpaceId]) -> Self {
        if spaces.is_empty() {
            return self.clone();
        }
        Self {
            spaces: self
                .spaces
                .iter()
                .filter(|space| spaces.contains(space))
                .cloned()
                .collect(),
            documents: BTreeSet::new(),
        }
    }
}
