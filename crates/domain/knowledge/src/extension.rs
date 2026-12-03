//! [`KnowledgeExtension`]: contributes the knowledge tables, the vector routine
//! and the `knowledge_index` job.
//!
//! The job reads the `Indexer` the `knowledge-http` member provides from the
//! job dependencies; without one it reports that it is idle.
//!
//! The tables reference `users`, so the member declares that cross table.
//! It declares no migration yet: the declarative files are the baseline a
//! fresh database installs, and the first change to an established table
//! becomes `schema/migrations/001_<name>.sql` of this crate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

use crate::ingest::job::KnowledgeIndexJob;
use crate::schema::{KNOWLEDGE_ROUTINES, KNOWLEDGE_SCHEMAS};

/// The knowledge base member.
#[derive(Debug, Clone, Copy, Default)]
pub struct KnowledgeExtension;

impl Extension for KnowledgeExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "knowledge",
            name: "Knowledge",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        for (table, sql, columns) in KNOWLEDGE_SCHEMAS {
            c.schema(
                SchemaDefinition::new(*table, *sql)
                    .with_required_columns(columns.iter().map(|c| (*c).into()).collect()),
            );
        }
        for sql in KNOWLEDGE_ROUTINES {
            c.schema(SchemaDefinition::sql_only(*sql));
        }
        c.cross_table("users").job(KnowledgeIndexJob);
        Ok(())
    }
}
