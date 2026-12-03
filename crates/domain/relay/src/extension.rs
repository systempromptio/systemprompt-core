//! [`RelayExtension`]: contributes the relay tables.
//!
//! The tables reference `users`, so the member declares that cross table. It
//! declares no migration yet: the declarative files are the baseline a fresh
//! database installs. The routes, the sockets, the sweeper and the hint
//! listener are the `relay-http` member's, in `systemprompt-relay-entry`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

use crate::schema::RELAY_SCHEMAS;

/// The relay's domain member.
#[derive(Debug, Clone, Copy, Default)]
pub struct RelayExtension;

impl Extension for RelayExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "relay",
            name: "Relay",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        for (table, sql, columns) in RELAY_SCHEMAS {
            c.schema(
                SchemaDefinition::new(*table, *sql)
                    .with_required_columns(columns.iter().map(|c| (*c).into()).collect()),
            );
        }
        c.cross_table("users");
        Ok(())
    }
}
