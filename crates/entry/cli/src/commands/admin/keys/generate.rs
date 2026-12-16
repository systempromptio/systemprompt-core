//! `admin keys generate` command minting an API key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use systemprompt_logging::CliService;
use systemprompt_security::keys::TokenSigningKey;

#[derive(Debug, Args)]
pub struct GenerateArgs {
    #[arg(long, default_value = "signing_key.pem")]
    output: PathBuf,

    #[arg(long)]
    force: bool,
}

pub(super) fn execute(args: &GenerateArgs) -> Result<()> {
    if args.output.exists() && !args.force {
        anyhow::bail!(
            "Refusing to overwrite existing key at {} (pass --force to replace)",
            args.output.display()
        );
    }

    let key = TokenSigningKey::generate_ed25519().context("Ed25519 key generation failed")?;
    key.write_pem_file(&args.output)
        .with_context(|| format!("writing PEM to {}", args.output.display()))?;

    CliService::output(&format!(
        "Wrote Ed25519 PKCS#8 PEM to {}",
        args.output.display()
    ));
    CliService::output(&format!("kid: {}", key.kid()));
    Ok(())
}
