//! The install entry points: over the admitted composition, which knows every
//! member the binary compiles, or over a set of schema members, with or
//! without the ids of the members the binary compiles. Without them an orphan
//! table takeover whose table is recorded is refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::{BuiltState, LoaderError};
use systemprompt_identifiers::ExtensionId;

use super::super::report::SchemaInstallReport;
use super::{ExtensionSet, install_members};
use crate::lifecycle::migrations::MigrationConfig;
use crate::lifecycle::schema_member::schema_members;
use crate::lifecycle::schema_name::SchemaName;
use crate::services::DatabaseProvider;

pub async fn install_admitted_schemas(
    built: &BuiltState,
    db: &dyn DatabaseProvider,
    target: &SchemaName,
    migration_config: MigrationConfig,
) -> Result<SchemaInstallReport, LoaderError> {
    let compiled: Vec<ExtensionId> = built
        .members()
        .map(|member| member.owner.clone())
        .chain(built.unadmitted().iter().cloned())
        .collect();
    let members = schema_members(built);
    install_members(
        &members,
        Some(compiled.as_slice()),
        db,
        target,
        migration_config,
    )
    .await
}

pub async fn install_schema_members(
    schema_extensions: &ExtensionSet,
    db: &dyn DatabaseProvider,
    target: &SchemaName,
    migration_config: MigrationConfig,
) -> Result<SchemaInstallReport, LoaderError> {
    install_members(schema_extensions, None, db, target, migration_config).await
}

pub async fn install_schema_members_compiled(
    schema_extensions: &ExtensionSet,
    compiled: &[ExtensionId],
    db: &dyn DatabaseProvider,
    target: &SchemaName,
    migration_config: MigrationConfig,
) -> Result<SchemaInstallReport, LoaderError> {
    install_members(
        schema_extensions,
        Some(compiled),
        db,
        target,
        migration_config,
    )
    .await
}
