//! `admin documents` command tree: operator commands over the document store.
//!
//! [`DocumentsCommands`] holds the commands an operator with shell access to
//! the installation runs against documents and folders. The `files-http`
//! member contributes the group under the kernel's `admin` group; every
//! command reads the document store from the `DocumentsHandlesSlot` the
//! `documents` member provides, and the user lookups from the kernel's
//! database pool.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod grant;

pub use grant::GrantArgs;

use std::sync::Arc;

use anyhow::Result;
use clap::Subcommand;
use systemprompt_database::DbPool;
use systemprompt_extension::cli::{
    CliCommandGroup, CommandDescriptor, CommandError, CommandHost, CommandOutput, DataImpact,
    DescribeCommand,
};
use systemprompt_files::documents::{DocumentsHandlesSlot, bound};
use systemprompt_users::UserRepository;

#[derive(Debug, Subcommand)]
pub enum DocumentsCommands {
    #[command(
        about = "Grant a user access to a document or folder: one grant from flags, or many from a TSV file"
    )]
    Grant(GrantArgs),
}

pub async fn execute(cmd: DocumentsCommands, host: &dyn CommandHost) -> Result<CommandOutput> {
    let (handles, users) = {
        let resolved = host.resolved().await?;
        let slot = resolved.get::<DocumentsHandlesSlot>()?;
        let handles = Arc::clone(bound(&slot)?);
        let users = UserRepository::new(&resolved.get::<DbPool>()?);
        (handles, users)
    };
    match cmd {
        DocumentsCommands::Grant(args) => grant::execute(&args, &handles, &users).await,
    }
}

impl DocumentsCommands {
    pub const fn data_impact(&self) -> DataImpact {
        match self {
            Self::Grant(_) => DataImpact::Preserving,
        }
    }
}

impl DescribeCommand for DocumentsCommands {
    fn descriptor(&self) -> CommandDescriptor {
        CommandDescriptor::FULL.with_data_impact(self.data_impact())
    }
}

impl CliCommandGroup for DocumentsCommands {
    const NAME: &'static str = "documents";
    const ABOUT: &'static str = "Operator access to documents and folders";

    async fn run(self, host: &dyn CommandHost) -> Result<CommandOutput, CommandError> {
        execute(self, host)
            .await
            .map_err(|error| match error.downcast::<CommandError>() {
                Ok(failed) => failed,
                Err(error) => CommandError::new(error),
            })
    }
}
