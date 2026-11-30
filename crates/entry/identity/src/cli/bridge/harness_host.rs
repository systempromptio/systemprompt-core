//! `admin bridge enable-harness` and `disable-harness`: turn the harness host
//! on or off for one user.
//!
//! The harness configures itself, so it reaches a user only through that
//! user's own `bridge_user_host_prefs` row; these commands write that row
//! through the repository instead of by hand. The instance still serves the
//! harness only while its `harness` external agent is enabled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use anyhow::{Result, anyhow};
use clap::Args;
use std::sync::Arc;
use systemprompt_extension::cli::{CommandHost, CommandOutput};
use systemprompt_models::bridge::host::{HostKind, InstanceHosts};
use systemprompt_oauth::repository::{HostPrefWrite, OAuthRepositories};

use super::types::HarnessHostOutput;

#[derive(Debug, Args)]
pub struct HarnessHostArgs {
    #[arg(
        long = "user-id",
        value_name = "USER_ID",
        help = "User id, email, or name to change the harness host for"
    )]
    pub user_ref: String,
}

pub(super) async fn execute(
    args: HarnessHostArgs,
    enabled: bool,
    host: &dyn CommandHost,
) -> Result<CommandOutput> {
    let pool = systemprompt_database::pool_from_handle(host.db().await?)?;
    let oauth = host.resolved().await?.get::<Arc<OAuthRepositories>>()?;
    let user_id = super::resolve_user_id(&pool, &args.user_ref).await?;

    // Why: a host that configures itself is enabled only by its own row, so
    // the write never reads the instance's bridge-configured hosts; the
    // last-host guard that needs them applies to those hosts alone.
    let written = oauth
        .bridge_host_prefs
        .set_enabled(
            &user_id,
            HostKind::Harness,
            enabled,
            &InstanceHosts::default(),
        )
        .await?;
    if written == HostPrefWrite::WouldDisableAll {
        return Err(anyhow!(
            "the harness preference for {user_id} was refused as the last enabled host"
        ));
    }

    let state = if enabled { "enabled" } else { "disabled" };
    let output = HarnessHostOutput {
        user_id: user_id.clone(),
        host: HostKind::Harness.as_str().to_owned(),
        enabled,
        message: format!("Harness host {state} for {user_id}"),
    };
    Ok(CommandOutput::card_value("Harness Host", &output))
}
