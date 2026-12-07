//! Orphan table takeovers: a member drops a table recorded to a member the
//! binary no longer compiles, with that member's records of it.
//!
//! A record outranks every member while its owner is held back or absent,
//! and only its owner releases it (`ownership`), so a table whose member's
//! code is gone would stay recorded forever. A member declares an
//! [`OrphanTableTakeover`] to end that. Under the bootstrap lock, after the
//! table ownership is validated and before the records are read for the
//! recorded-owner check and the migration ownership rule, each declaration of
//! each judged member is taken in order (a held-back member's are not taken):
//!
//! - the table must be a plain identifier and neither a kernel ledger
//!   ([`KERNEL_LEDGERS`]) nor a security table
//!   ([`MERGE_EXCLUDED_SECURITY_TABLES`]);
//! - a table with no record is left alone, whether or not it exists, so the
//!   declaration is a no-op once applied and on a fresh database;
//! - the record must name exactly the declared former owner;
//! - the install must know every member the binary compiles, and the former
//!   owner must be none of them: a disabled, withheld, removed or held-back
//!   member still has its code and keeps its data;
//! - an install member never takes a record of core standing;
//! - no member of the composition, the declaring one included, may name the
//!   table in its declarative schema, its migrations or its cross-member
//!   tables.
//!
//! Any other case is [`LoaderError::OrphanTakeoverRefused`]. When every
//! condition holds, one transaction runs `DROP TABLE IF EXISTS` (no
//! `CASCADE`: an object of another member that depends on the table fails the
//! drop and the install), deletes the table's record, the former owner's
//! records of the table's indexes, sequences and triggers, and the former
//! owner's purge declarations over the table, and the takeover is reported as
//! a structured `warn` event naming the member, the table and the former
//! owner.
//!
//! "Compiled" means compiled into this binary: a takeover assumes this binary
//! is the only installer of the database. Another binary that still compiles
//! the former owner and installs against the same database would lose the
//! table.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::{
    LoaderError, OrphanTableTakeover, OrphanTakeoverRefusal, StandingTag, created_table_names,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_traits::{MERGE_EXCLUDED_SECURITY_TABLES, is_plain_identifier};
use tracing::warn;

use super::super::migration_owners::{KERNEL_LEDGERS, MigrationMembers};
use super::super::undeclared::qualify;
use super::ownership::{TableOwners, present, recorded_table_owners};
use crate::error::RepositoryError;
use crate::lifecycle::schema_member::SchemaMember;
use crate::models::DatabaseTransaction;
use crate::quoting::quote_identifier;
use crate::services::DatabaseProvider;

const OBJECT_OWNERS_PRESENT_SQL: &str =
    "SELECT to_regclass('schema_object_owners') IS NOT NULL AS present";

const PURGE_RECORDS_PRESENT_SQL: &str =
    "SELECT to_regclass('schema_purge_records') IS NOT NULL AS present";

const DEPENDENT_RELATIONS_SQL: &str = "SELECT n.nspname || '.' || c.relname AS name \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE c.oid IN (SELECT i.indexrelid FROM pg_index i WHERE i.indrelid = to_regclass($1) \
     UNION SELECT d.objid FROM pg_depend d WHERE d.classid = 'pg_class'::regclass \
     AND d.refobjid = to_regclass($1) AND d.deptype IN ('a', 'i'))";

const DELETE_TABLE_RECORD_SQL: &str = "DELETE FROM schema_table_owners \
     WHERE extension_id = $2 AND (table_name = $1 OR 'public.' || table_name = $1)";

const DELETE_OBJECT_RECORDS_SQL: &str = "DELETE FROM schema_object_owners \
     WHERE extension_id = $1 \
     AND ((object_kind = 'trigger' AND right(object_name, length($2::text)) = $2::text) \
     OR (object_kind IN ('index', 'object') AND object_name = ANY($3::text[])))";

const DELETE_PURGE_DECLARATIONS_SQL: &str = "UPDATE schema_purge_records \
     SET declarations = COALESCE((SELECT jsonb_agg(d.value ORDER BY d.ord) \
     FROM jsonb_array_elements(declarations) WITH ORDINALITY AS d(value, ord) \
     WHERE (d.value ->> 'table') IS DISTINCT FROM $2::text \
     AND (d.value ->> 'table') IS DISTINCT FROM $3::text), '[]'::jsonb), \
     recorded_at = CURRENT_TIMESTAMP \
     WHERE extension_id = $1";

struct Takeover {
    member: ExtensionId,
    table: &'static str,
    qualified: String,
    former_owner: ExtensionId,
}

pub(super) async fn take_over_orphan_tables(
    db: &dyn DatabaseProvider,
    members: MigrationMembers<'_>,
) -> Result<(), LoaderError> {
    for member in members.judged() {
        for declared in member.orphan_takeovers() {
            let owners = recorded_table_owners(db).await?;
            if let Some(takeover) = judge(member.as_ref(), declared, &owners, members)? {
                drop_orphan(db, &takeover).await?;
                warn!(
                    member = %takeover.member,
                    table = %takeover.qualified,
                    former_owner = %takeover.former_owner,
                    "Orphan table taken over: dropped with its former owner's records"
                );
            }
        }
    }
    Ok(())
}

fn judge(
    member: &dyn SchemaMember,
    declared: OrphanTableTakeover,
    owners: &TableOwners,
    members: MigrationMembers<'_>,
) -> Result<Option<Takeover>, LoaderError> {
    let takeover = Takeover {
        member: ExtensionId::new(member.id()),
        table: declared.table,
        qualified: qualify(declared.table),
        former_owner: ExtensionId::new(declared.former_owner),
    };
    let refuse = |recorded_owner: &ExtensionId, reason| LoaderError::OrphanTakeoverRefused {
        member: takeover.member.clone(),
        table: takeover.table.to_owned(),
        recorded_owner: recorded_owner.clone(),
        reason,
    };
    let declared_owner = &takeover.former_owner;
    if !is_plain_identifier(takeover.table) {
        return Err(refuse(declared_owner, OrphanTakeoverRefusal::InvalidName));
    }
    if KERNEL_LEDGERS.contains(&takeover.qualified.as_str()) {
        return Err(refuse(declared_owner, OrphanTakeoverRefusal::KernelLedger));
    }
    if MERGE_EXCLUDED_SECURITY_TABLES.contains(&takeover.table) {
        return Err(refuse(declared_owner, OrphanTakeoverRefusal::SecurityTable));
    }
    let Some(recorded) = owners.record_of(takeover.table) else {
        return Ok(None);
    };
    if recorded.id != takeover.former_owner {
        return Err(refuse(&recorded.id, OrphanTakeoverRefusal::OwnerMismatch));
    }
    let Some(compiled) = members.compiled() else {
        return Err(refuse(&recorded.id, OrphanTakeoverRefusal::RegistryUnknown));
    };
    let in_composition = members
        .all()
        .any(|candidate| candidate.id() == recorded.id.as_str());
    if in_composition || compiled.contains(&recorded.id) {
        return Err(refuse(&recorded.id, OrphanTakeoverRefusal::OwnerCompiled));
    }
    if recorded.standing == StandingTag::Core && member.standing() == StandingTag::Install {
        return Err(refuse(&recorded.id, OrphanTakeoverRefusal::CoreRecord));
    }
    for candidate in members.all() {
        let id = ExtensionId::new(candidate.id());
        let reason = match declares(candidate.as_ref(), &takeover.qualified) {
            Ok(false) => continue,
            Ok(true) => OrphanTakeoverRefusal::DeclaredBy(id),
            Err(_) => OrphanTakeoverRefusal::Unreadable(id),
        };
        return Err(refuse(&recorded.id, reason));
    }
    Ok(Some(takeover))
}

fn declares(member: &dyn SchemaMember, qualified: &str) -> Result<bool, pg_query::Error> {
    let schemas = member.schemas();
    let crossed = member
        .cross_extension_tables()
        .into_iter()
        .any(|table| qualify(table) == qualified);
    let named = schemas
        .iter()
        .filter_map(|schema| schema.table.as_deref())
        .any(|table| qualify(table) == qualified);
    if crossed || named {
        return Ok(true);
    }
    for schema in &schemas {
        if created_table_names(&schema.sql)?
            .iter()
            .any(|table| qualify(table) == qualified)
        {
            return Ok(true);
        }
    }
    for migration in member.migrations().into_iter().filter(|m| !m.tombstone) {
        if created_table_names(migration.sql)?
            .iter()
            .any(|table| qualify(table) == qualified)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn failed(takeover: &Takeover, context: &str, source: RepositoryError) -> LoaderError {
    LoaderError::SchemaInstallationStepFailed {
        extension: takeover.member.clone(),
        context: format!("orphan takeover of '{}': {context}", takeover.qualified),
        source: Box::new(source),
    }
}

async fn drop_orphan(db: &dyn DatabaseProvider, takeover: &Takeover) -> Result<(), LoaderError> {
    let objects = present(db, OBJECT_OWNERS_PRESENT_SQL, "object").await?;
    let purges = present(db, PURGE_RECORDS_PRESENT_SQL, "user purge").await?;
    let mut tx = db
        .begin_transaction()
        .await
        .map_err(|e| failed(takeover, "Failed to begin transaction", e))?;
    match drop_in(tx.as_mut(), takeover, objects, purges).await {
        Ok(()) => tx
            .commit()
            .await
            .map_err(|e| failed(takeover, "Failed to commit transaction", e)),
        Err(error) => {
            if let Err(rollback) = tx.rollback().await {
                warn!(
                    table = %takeover.qualified,
                    error = %rollback,
                    "Orphan takeover rollback failed"
                );
            }
            Err(error)
        },
    }
}

async fn drop_in(
    tx: &mut dyn DatabaseTransaction,
    takeover: &Takeover,
    objects: bool,
    purges: bool,
) -> Result<(), LoaderError> {
    let former = takeover.former_owner.as_str();
    let dependents: Vec<String> = tx
        .fetch_all(&DEPENDENT_RELATIONS_SQL, &[&takeover.qualified.as_str()])
        .await
        .map_err(|e| failed(takeover, "Failed to read the table's indexes", e))?
        .iter()
        .filter_map(|row| row.get("name")?.as_str().map(str::to_owned))
        .collect();
    let statement = format!(
        "DROP TABLE IF EXISTS {}.{}",
        quote_identifier("public"),
        quote_identifier(takeover.table)
    );
    tx.execute(&statement.as_str(), &[])
        .await
        .map_err(|e| failed(takeover, "Failed to drop the table", e))?;
    tx.execute(
        &DELETE_TABLE_RECORD_SQL,
        &[&takeover.qualified.as_str(), &former],
    )
    .await
    .map_err(|e| failed(takeover, "Failed to delete the table record", e))?;
    if objects {
        let triggers = format!(" ON {}", takeover.qualified);
        tx.execute(
            &DELETE_OBJECT_RECORDS_SQL,
            &[&former, &triggers.as_str(), &dependents],
        )
        .await
        .map_err(|e| failed(takeover, "Failed to delete the object records", e))?;
    }
    if purges {
        tx.execute(
            &DELETE_PURGE_DECLARATIONS_SQL,
            &[&former, &takeover.table, &takeover.qualified.as_str()],
        )
        .await
        .map_err(|e| failed(takeover, "Failed to delete the purge records", e))?;
    }
    Ok(())
}
