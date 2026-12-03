//! [`McpHostExtension`]: the toolset host's member. It opens the
//! [`ToolsetSlot`] with the `brain` toolset, so the built
//! [`Toolsets`](crate::contract::Toolsets) are present, and the hosted
//! toolset ids are checked, whenever this member is admitted. It also
//! provides the account liveness a hosted server's event streams repeat,
//! built over the users repositories.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_traits::DynCallerLiveness;
use systemprompt_users::{SessionRepository, UserRepository};

use crate::contract::ToolsetSlot;
use crate::toolsets::core_toolsets;
use crate::toolsets::liveness::AccountLiveness;

pub(crate) const MCP_HOST_ID: &str = "mcp_host";

#[derive(Debug, Clone, Copy, Default)]
pub struct McpHostExtension;

impl Extension for McpHostExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: MCP_HOST_ID,
            name: "MCP host",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        core_toolsets::contribute(c.slot::<ToolsetSlot>());
        c.provide(|r: &Resolved<'_>| {
            let db = r.get::<DbPool>()?;
            let liveness: DynCallerLiveness = Arc::new(AccountLiveness::new(
                Arc::new(UserRepository::new(&db)),
                SessionRepository::new(&db),
            ));
            Ok(liveness)
        });
        Ok(())
    }
}
