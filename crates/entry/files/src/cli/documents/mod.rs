//! `admin documents` command tree: operator commands over the document store.
//!
//! [`DocumentsCommands`] holds the commands an operator runs against
//! documents and folders. The `files-http` member contributes the group under
//! the kernel's `admin` group; every command reads the document store from
//! the `DocumentsHandlesSlot` the `documents` member provides and the user
//! lookups from the kernel's database pool.
//!
//! A command runs only for an administrator: the kernel grants this path the
//! caller's CLI session, and a session whose caller is not an administrator is
//! refused before anything is read. A grant changes privilege, so `grant` is
//! classified destructive: it refuses a cloud profile that arrived implicitly
//! and never falls back from a failed remote route to direct database access.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod apply;
mod batch;
mod error;
mod grant;

pub use error::GrantFailure;
pub use grant::{GrantArgs, GrantLevel, Grantee, execute as grant};

use std::sync::Arc;

use anyhow::{Result, bail};
use clap::Subcommand;
use systemprompt_database::DbPool;
use systemprompt_extension::cli::{
    CliCommandGroup, CommandDescriptor, CommandError, CommandHost, CommandOutput, DataImpact,
    DescribeCommand,
};
use systemprompt_files::documents::{DocumentsHandlesSlot, bound};
use systemprompt_models::auth::UserType;
use systemprompt_users::UserRepository;

#[derive(Debug, Subcommand)]
pub enum DocumentsCommands {
    #[command(
        about = "Grant a user access to a document or folder: one grant from flags, or many from a TSV file"
    )]
    Grant(GrantArgs),
}

pub async fn execute(cmd: DocumentsCommands, host: &dyn CommandHost) -> Result<CommandOutput> {
    let session = host.caller_session().await?;
    if !matches!(session.user_type(), UserType::Admin) {
        bail!(
            "admin documents runs only for an administrator's CLI session, not a {:?} session",
            session.user_type()
        );
    }
    let (handles, users) = {
        let resolved = host.resolved().await?;
        let slot = resolved.get::<DocumentsHandlesSlot>()?;
        let handles = Arc::clone(bound(&slot)?);
        let users = UserRepository::new(&resolved.get::<DbPool>()?);
        (handles, users)
    };
    match cmd {
        DocumentsCommands::Grant(args) => {
            grant::execute(&args, session.user_id(), &handles, &users).await
        },
    }
}

impl DocumentsCommands {
    pub const fn data_impact(&self) -> DataImpact {
        match self {
            Self::Grant(_) => DataImpact::Destructive,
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
