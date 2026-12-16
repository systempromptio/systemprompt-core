//! CLI runtime entry point and bootstrap helpers.
//!
//! Owns argument parsing (`args`), profile/secrets bootstrap (`bootstrap`),
//! and cloud routing ([`routing`], [`profile_routing`]). [`run`] is the
//! process entry point.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod args;
mod bootstrap;
pub mod confirmation;
mod db_url;
pub mod interrupt;
pub mod profile_routing;
pub mod routing;
pub mod routing_decision;
mod structured_output;
mod tls;

use anyhow::{Context, Result, bail};
use clap::{CommandFactory, FromArgMatches, Parser};
use systemprompt_cloud::CloudCredentials;
use systemprompt_loader::subprocess::{self, ApiServerStamp, ForegroundChildren};
use systemprompt_logging::OutputState;
use systemprompt_models::BuildIdentity;
use systemprompt_runtime::DatabaseContext;

use crate::cli_settings::{CliConfig, OutputFormat};
use crate::commands::{admin, analytics, cloud, core, infrastructure, plugins, web};
use crate::context::CommandContext;
use crate::descriptor::{CommandDescriptor, DescribeCommand};
use crate::env_overrides::EnvOverrides;

pub async fn run() -> Result<()> {
    Box::pin(run_with(BuildIdentity::core())).await
}

pub async fn run_with(build: BuildIdentity) -> Result<()> {
    tls::install_crypto_provider();
    let output = OutputState::new();
    let matches = args::Cli::command().get_matches();
    let cli = args::Cli::from_arg_matches(&matches).map_err(|e| e.exit())?;
    let confirm = confirmation::ConfirmationRequest::from_matches(
        &matches,
        &args::reconstruct_args(),
        cli.profile_opts.profile.clone(),
    );
    let env = EnvOverrides::from_process_env();
    let confirm = confirm.routed_by_gateway(env.is_remote_cli);
    let shield = interrupt::InterruptShield::default();
    let children = ForegroundChildren::default();
    let guards = RunGuards {
        shield: shield.clone(),
        children: children.clone(),
        build,
    };
    let outcome = if cli.command.as_ref().is_some_and(args::Commands::serves_api) {
        Box::pin(run_inner(&output, cli, confirm, guards, env)).await
    } else {
        let command = Box::pin(run_inner(&output, cli, confirm, guards, env));
        interrupt::run_interruptible(shield, children, command).await
    };
    structured_output::finalize(&output, &outcome);
    outcome
}

async fn run_inner(
    output: &OutputState,
    cli: args::Cli,
    confirm: confirmation::ConfirmationRequest,
    guards: RunGuards,
    env: EnvOverrides,
) -> Result<()> {
    let cli_config = configure_output(output, &cli, &env);

    let desc = cli
        .command
        .as_ref()
        .map_or(CommandDescriptor::FULL, DescribeCommand::descriptor);

    let database_url_override = cli.database.database_url.clone();
    if let Some(database_url) = direct_database_url(&cli)? {
        let direct = confirmation::ConfirmationRequest {
            target: Some("the --database-url database".to_owned()),
            ..confirm.clone()
        };
        confirmation::gate(&desc, &direct, &cli_config)?;
        systemprompt_logging::init_deferred_console_logging(output.clone());
        return Box::pin(run_with_database_url(
            cli.command,
            cli_config,
            env,
            DirectDatabase {
                url: &database_url,
                credentials: None,
            },
            guards,
        ))
        .await;
    }

    if desc.database() {
        systemprompt_logging::init_deferred_console_logging(output.clone());
    } else {
        let effective_level = resolve_log_level(&cli_config, &env);
        systemprompt_logging::init_console_logging_with_level(effective_level.as_deref(), output);
    }

    let mut credentials = None;
    let mut services = None;
    let mut profile = None;
    let mut boot = None;
    if desc.profile() {
        let booted =
            profile_routing::bootstrap_profile(&cli, &desc, &cli_config, &env, &confirm).await?;
        let loaded = booted.credentials;
        services = booted.services;
        profile = booted.profile;
        boot = booted.boot;
        match booted.outcome {
            profile_routing::BootstrapOutcome::RemoteExecuted => return Ok(()),
            profile_routing::BootstrapOutcome::ExternalDbUrl(external_db_url) => {
                return Box::pin(run_with_database_url(
                    cli.command,
                    cli_config,
                    env,
                    DirectDatabase {
                        url: &external_db_url,
                        credentials: loaded,
                    },
                    guards,
                ))
                .await;
            },
            profile_routing::BootstrapOutcome::ContinueLocal => credentials = loaded,
        }
    }

    stamp_api_server_identity(&cli, profile.as_deref())?;

    if !desc.profile() {
        confirmation::gate(&desc, &confirm, &cli_config)?;
    }

    let ctx = guards
        .apply(CommandContext::new(cli_config, env))
        .with_cloud_credentials(credentials)
        .with_database_url_override(database_url_override)
        .with_services(services)
        .with_profile(profile)
        .with_boot(boot);
    Box::pin(dispatch_command(cli.command, &ctx)).await
}

fn configure_output(output: &OutputState, cli: &args::Cli, env: &EnvOverrides) -> CliConfig {
    output.set_startup_mode(cli.command.is_none());
    let cli_config = args::build_cli_config(cli, env);
    output.set_structured_output(cli_config.output_format() != OutputFormat::Table);
    if cli.display.no_color || !cli_config.should_use_color() {
        console::set_colors_enabled(false);
    }
    cli_config
}

fn direct_database_url(cli: &args::Cli) -> Result<Option<String>> {
    let Some(database_url) = cli.database.database_url.clone() else {
        return Ok(None);
    };
    match cli.command.as_ref().map(args::Commands::db_url_routing) {
        Some(db_url::DbUrlRouting::Direct) => Ok(Some(database_url)),
        Some(db_url::DbUrlRouting::Unsupported) => bail!(
            "This command cannot run with --database-url; it requires full profile \
             initialization. Remove --database-url."
        ),
        Some(db_url::DbUrlRouting::ProfileDriven) | None => Ok(None),
    }
}

fn resolve_log_level(cli_config: &CliConfig, env: &EnvOverrides) -> Option<String> {
    if env.rust_log.is_some() {
        return None;
    }

    if let Some(level) = cli_config.verbosity.as_tracing_filter() {
        return Some(level.to_owned());
    }

    if let Ok(resolved) = bootstrap::resolve_profile(cli_config.profile_override.as_deref(), env)
        && let Some(log_level) = bootstrap::try_load_log_level(&resolved.path)
    {
        return Some(log_level.as_tracing_filter().to_owned());
    }

    Some("warn".to_owned())
}

async fn dispatch_command(command: Option<args::Commands>, ctx: &CommandContext) -> Result<()> {
    if ctx.is_database_scoped() {
        match &command {
            Some(
                args::Commands::Core(_)
                | args::Commands::Infra(_)
                | args::Commands::Admin(_)
                | args::Commands::Analytics(_),
            ) => {},
            Some(_) => bail!(
                "This command requires full profile initialization. Remove --database-url flag."
            ),
            None => bail!("No subcommand provided. Use --help to see available commands."),
        }
    }

    match command {
        Some(args::Commands::Core(cmd)) => Box::pin(core::execute(cmd, ctx)).await?,
        Some(args::Commands::Infra(cmd)) => infrastructure::execute(cmd, ctx).await?,
        Some(args::Commands::Admin(cmd)) => Box::pin(admin::execute(cmd, ctx)).await?,
        Some(args::Commands::Cloud(cmd)) => cloud::execute(cmd, ctx).await?,
        Some(args::Commands::Analytics(cmd)) => analytics::execute(cmd, ctx).await?,
        Some(args::Commands::Web(cmd)) => web::execute(cmd, ctx)?,
        Some(args::Commands::Plugins(cmd)) => Box::pin(plugins::execute(cmd, ctx)).await?,
        Some(args::Commands::Build(cmd)) => {
            crate::commands::build::execute(cmd, ctx)?;
        },
        None => {
            args::Cli::parse_from(["systemprompt", "--help"]);
        },
    }

    Ok(())
}

struct RunGuards {
    shield: interrupt::InterruptShield,
    children: ForegroundChildren,
    build: BuildIdentity,
}

impl RunGuards {
    fn apply(self, ctx: CommandContext) -> CommandContext {
        ctx.with_interrupt_shield(self.shield)
            .with_foreground_children(self.children)
            .with_build_identity(self.build)
    }
}

struct DirectDatabase<'a> {
    url: &'a str,
    credentials: Option<CloudCredentials>,
}

async fn run_with_database_url(
    command: Option<args::Commands>,
    cli_config: CliConfig,
    env: EnvOverrides,
    database: DirectDatabase<'_>,
    guards: RunGuards,
) -> Result<()> {
    let DirectDatabase {
        url: database_url,
        credentials,
    } = database;
    let db_ctx = DatabaseContext::from_url(database_url)
        .await
        .context("Failed to connect to database")?;

    systemprompt_logging::init_logging(&db_ctx.db_pool_arc(), None);

    let ctx = guards
        .apply(CommandContext::with_database(
            cli_config,
            env,
            db_ctx,
            database_url.to_owned(),
        ))
        .with_cloud_credentials(credentials);
    Box::pin(dispatch_command(command, &ctx)).await
}

fn stamp_api_server_identity(
    cli: &args::Cli,
    profile: Option<&systemprompt_config::LoadedProfile>,
) -> Result<()> {
    let Some(profile) = profile.map(systemprompt_config::LoadedProfile::profile) else {
        return Ok(());
    };
    if !cli.command.as_ref().is_some_and(args::Commands::serves_api) {
        return Ok(());
    }
    match subprocess::stamp_api_server(std::path::Path::new(&profile.paths.system))
        .context("Failed to re-execute the API server with its identity marker")?
    {
        ApiServerStamp::Stamped | ApiServerStamp::Unverifiable => Ok(()),
    }
}
