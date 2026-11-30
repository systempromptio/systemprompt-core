//! `admin bridge` subcommand: operator tools for the bridge helper.
//!
//! Exposes [`BridgeCommands`] for enrolling device-certificate fingerprints,
//! issuing one-shot session exchange codes, turning the harness host on or off
//! for a user, listing active bridge sessions,
//! rotating the ed25519 manifest signing seed, and printing its fingerprint.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod enroll_cert;
mod harness_host;
mod issue_code;
mod list;
mod rotate_signing_key;
pub mod signing_key_fingerprint;
mod types;

use anyhow::{Result, anyhow};
use clap::Subcommand;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_extension::cli::{
    CliCommandGroup, CommandDescriptor, CommandError, CommandHost, CommandOutput, DataImpact,
    DescribeCommand,
};
use systemprompt_identifiers::UserId;
use systemprompt_users::{UserAdminService, UserRepository, UserService};

pub(super) async fn resolve_user_id(pool: &DbPool, user_ref: &str) -> Result<UserId> {
    let reference = user_ref.trim();
    if reference.is_empty() {
        return Err(anyhow!("user_id cannot be empty"));
    }

    let admin_service =
        UserAdminService::new(UserService::new(Arc::new(UserRepository::new(pool))));
    admin_service
        .find_user(reference)
        .await?
        .map(|user| user.id)
        .ok_or_else(|| anyhow!("no user with id, email, or name '{reference}'"))
}

#[derive(Debug, Subcommand)]
pub enum BridgeCommands {
    #[command(about = "Enroll a device certificate fingerprint for a user")]
    EnrollCert(enroll_cert::EnrollCertArgs),

    #[command(about = "Issue a one-shot session exchange code for the bridge helper")]
    IssueCode(issue_code::IssueCodeArgs),

    #[command(about = "Enable the harness host for a user, so their harness can sign in")]
    EnableHarness(harness_host::HarnessHostArgs),

    #[command(about = "Disable the harness host for a user")]
    DisableHarness(harness_host::HarnessHostArgs),

    #[command(about = "List active bridge sessions (recent heartbeats)")]
    List(list::ListArgs),

    #[command(
        about = "Generate a fresh ed25519 manifest signing seed and persist it to the secrets file"
    )]
    RotateSigningKey(rotate_signing_key::RotateSigningKeyArgs),

    #[command(
        about = "Print the manifest signing key's pubkey and the fingerprint the bridge shows \
                 before trusting it"
    )]
    SigningKeyFingerprint(signing_key_fingerprint::SigningKeyFingerprintArgs),
}

pub async fn execute(cmd: BridgeCommands, host: &dyn CommandHost) -> Result<CommandOutput> {
    match cmd {
        BridgeCommands::EnrollCert(args) => {
            let result = enroll_cert::execute(args, host).await?;
            Ok(result)
        },
        BridgeCommands::IssueCode(args) => {
            let result = issue_code::execute(args, host).await?;
            Ok(result)
        },
        BridgeCommands::EnableHarness(args) => harness_host::execute(args, true, host).await,
        BridgeCommands::DisableHarness(args) => harness_host::execute(args, false, host).await,
        BridgeCommands::List(args) => {
            let result = list::execute(args, host).await?;
            Ok(result)
        },
        BridgeCommands::RotateSigningKey(args) => {
            let result = rotate_signing_key::execute(args, host)?;
            Ok(result)
        },
        BridgeCommands::SigningKeyFingerprint(args) => {
            let result = signing_key_fingerprint::execute(args, host)?;
            Ok(result)
        },
    }
}

impl BridgeCommands {
    pub const fn data_impact(&self) -> DataImpact {
        match self {
            Self::RotateSigningKey(_) => DataImpact::Irreversible,
            Self::EnrollCert(_)
            | Self::IssueCode(_)
            | Self::EnableHarness(_)
            | Self::DisableHarness(_)
            | Self::List(_)
            | Self::SigningKeyFingerprint(_) => DataImpact::Preserving,
        }
    }
}

impl DescribeCommand for BridgeCommands {
    fn descriptor(&self) -> CommandDescriptor {
        let descriptor = match self {
            Self::SigningKeyFingerprint(_) => CommandDescriptor::PROFILE_AND_SECRETS,
            Self::EnrollCert(_)
            | Self::IssueCode(_)
            | Self::EnableHarness(_)
            | Self::DisableHarness(_)
            | Self::List(_)
            | Self::RotateSigningKey(_) => CommandDescriptor::FULL,
        };
        descriptor.with_data_impact(self.data_impact())
    }
}

impl CliCommandGroup for BridgeCommands {
    const NAME: &'static str = "bridge";
    const ABOUT: &'static str = "Bridge helper enrollment (device certs, exchange codes)";

    async fn run(self, host: &dyn CommandHost) -> Result<CommandOutput, CommandError> {
        execute(self, host).await.map_err(crate::cli::command_error)
    }
}
