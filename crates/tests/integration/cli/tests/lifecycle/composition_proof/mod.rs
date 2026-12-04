//! The composition proof: the reference composition, linked with every
//! optional facade feature a line of `scripts/build-compositions.txt` enables
//! (`reference`, `slack`, `teams`), resolved in each context a process
//! resolves providers in, through the code paths the binaries run.
//!
//! - The API server: `AppContextBuilder::build` (kernel seeds, kernel
//!   resolution, the host seeds sealed, the after-host-seed provides) and
//!   `setup_api_server` (the route mount).
//! - A CLI command: the same `AppContextBuilder` context a database command
//!   resolves through (`CommandContext::app_context`; its command kernel is a
//!   copy of that context's state), and the command tree the binary builds from
//!   the declared commands (`CommandRegistry::build`, `args::command`).
//! - The MCP host: `HostContext::boot`, the boot a managed MCP server runs from
//!   its child environment, over the composition admitted against the profile
//!   it loads.
//!
//! Each context is resolved with every member admitted and again with each
//! member the kernel allows to be disabled turned off (together with the
//! members that depend on it). The negative proofs in [`negatives`] give one
//! install member per defect class the contexts must refuse.

mod negatives;

use std::collections::BTreeMap;
use std::time::Duration;

use systemprompt::database::Database;
use systemprompt::{CompositionError, reference};
use systemprompt_cli::kernel::{CommandRegistry, kernel_commands};
use systemprompt_extension::Admitted;
use systemprompt_extension::artifact_ui::HostRole;
use systemprompt_extension::contribute::KernelAccess;
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::DisabledExtension;
use systemprompt_mcp_host::{HostBootError, HostContext};
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{ensure_test_bootstrap, host_child_env};
use systemprompt_traits::{BackgroundTasks, BoxedSource};

use super::reference_boot::{admit, context_over, serve_over, with_dependants};

pub(super) async fn boot_mcp_host(
    admit_fn: impl FnOnce(&systemprompt_manifest::Profile) -> Result<Admitted, CompositionError>
    + Send
    + 'static,
) -> Result<HostContext, HostBootError> {
    let env: BTreeMap<String, String> = host_child_env(ensure_test_bootstrap());
    HostContext::boot(
        HostRole::McpServer,
        move |name| env.get(name).cloned(),
        Box::new(move |profile| admit_fn(profile).map_err(|e| -> BoxedSource { Box::new(e) })),
    )
    .await
}

fn with_disabled(
    profile: &systemprompt_manifest::Profile,
    disabled: &[ExtensionId],
) -> systemprompt_manifest::Profile {
    let mut profile = profile.clone();
    profile.extensions.disabled = disabled
        .iter()
        .cloned()
        .map(DisabledExtension::literal)
        .collect();
    profile
}

const RELEASE_TIMEOUT: Duration = Duration::from_secs(5);

async fn release(tasks: &BackgroundTasks, database: &Database) {
    let _outcome = tasks.shutdown_or_abort(RELEASE_TIMEOUT).await;
    for pool in [
        database.pool(),
        database.write_pool(),
        database.session_pool(),
    ] {
        pool.close().await;
    }
}

async fn resolve_every_context(disabled: &[ExtensionId]) -> Result<(), String> {
    let admitted = admit(disabled).map_err(|e| format!("admission: {e}"))?;
    let ctx = context_over(admitted)
        .await
        .map_err(|e| format!("api and cli context: {e:#}"))?;
    let resolved = resolve_over_context(&ctx, disabled).await;
    let kernel = ctx.kernel();
    let database = kernel.database();
    release(
        kernel.tasks(),
        database
            .as_any()
            .downcast_ref::<Database>()
            .expect("the AppContext kernel holds a Database"),
    )
    .await;
    resolved
}

async fn resolve_over_context(ctx: &AppContext, disabled: &[ExtensionId]) -> Result<(), String> {
    serve_over(ctx).map_err(|e| format!("api mount: {e:#}"))?;
    let held = disabled.to_vec();
    let host = boot_mcp_host(move |profile| reference().build(&with_disabled(profile, &held)))
        .await
        .map_err(|e| format!("mcp host: {e:#}"))?;
    release(host.background_tasks(), host.db_pool()).await;
    Ok(())
}

#[test]
fn every_declared_command_registers_in_the_cli_tree() {
    let declared = reference()
        .declare()
        .expect("the reference composition declares");
    let registry = CommandRegistry::build(&declared.commands(), &kernel_commands())
        .expect("the registry accepts every declared command");
    systemprompt_cli::args::command(&registry)
        .expect("every declared command attaches to the tree")
        .debug_assert();
}

#[test]
fn the_slack_and_teams_members_are_in_the_reference_composition() {
    let ids = reference().member_ids();
    for id in ["slack", "teams"] {
        assert!(ids.contains(&id), "{id} is linked: {ids:?}");
    }
}

#[tokio::test]
async fn every_context_resolves_with_every_member_admitted() {
    if let Err(error) = resolve_every_context(&[]).await {
        panic!("the reference composition must resolve in every context: {error}");
    }
}

#[tokio::test]
async fn every_context_resolves_with_each_disableable_member_disabled_in_turn() {
    let mut resolved = 0usize;
    let mut failed = Vec::new();
    for id in reference().member_ids() {
        match with_dependants(id) {
            Err(CompositionError::RequiredDisabled(_)) => {},
            Err(error) => failed.push(format!("{id}: refused at admission: {error}")),
            Ok(disabled) => match resolve_every_context(&disabled).await {
                Ok(()) => resolved += 1,
                Err(error) => failed.push(format!("{id} ({disabled:?} disabled): {error}")),
            },
        }
    }
    assert!(resolved > 0, "at least one optional member is exercised");
    assert!(failed.is_empty(), "{failed:#?}");
}
