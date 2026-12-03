//! `infra services stop` command for API, agents, and MCP servers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::commands::shared::app_context;
use crate::kernel::KernelHost;
use anyhow::Result;
use std::sync::Arc;
use systemprompt_extension::cli::{CliConfig, CommandOutput};
use systemprompt_identifiers::{McpServerId, ServiceName};
use systemprompt_loader::subprocess::StopOutcome;
use systemprompt_logging::CliService;
use systemprompt_manifest::Profile;
use systemprompt_manifest::services::ServiceModule;
use systemprompt_runtime::AppContext;
use systemprompt_scheduler::ServiceManagementService;
use systemprompt_traits::{ServiceProcessKind, StopMode};

use super::start::ServiceTarget;
use super::types::{StopIndividualOutput, StopServiceOutput};
use super::{get_api_port, get_api_root, lifecycle};

pub(super) async fn execute(
    target: ServiceTarget,
    force: bool,
    host: &dyn KernelHost,
) -> Result<CommandOutput> {
    let config = host.output();
    let app = app_context(host).await?;
    let service_mgmt = ServiceManagementService::new(
        app.kernel()
            .state()
            .get::<Arc<systemprompt_database::ServiceRepository>>()?
            .as_ref()
            .clone(),
        host.profile()?.server.shutdown,
    );

    let mcp_stopped = if target.mcp {
        if !config.is_json_output() {
            CliService::section("Stopping MCP Servers");
        }
        stop_mcp_servers(&service_mgmt, force, config.is_json_output()).await?
    } else {
        0
    };

    let agents_stopped = if target.agents {
        if !config.is_json_output() {
            CliService::section("Stopping Agents");
        }
        stop_agents(&service_mgmt, force, config.is_json_output()).await?
    } else {
        0
    };

    let api_stopped = if target.api {
        if !config.is_json_output() {
            CliService::section("Stopping API Server");
        }
        stop_api(host.profile()?, force, config.is_json_output()).await?
    } else {
        false
    };

    let message = "All requested services stopped".to_owned();
    if !config.is_json_output() {
        CliService::success(&message);
    }

    let output = StopServiceOutput {
        api_stopped,
        agents_stopped,
        mcp_stopped,
        message,
    };

    Ok(CommandOutput::card_value("Stop Services", &output))
}

async fn stop_api(profile: &Profile, force: bool, quiet: bool) -> Result<bool> {
    let port = get_api_port(profile);

    let stops = ServiceManagementService::stop_api_by_port(
        port,
        get_api_root(profile),
        &profile.server.shutdown,
        force,
    )
    .await?;
    let mut stopped = false;
    for stop in &stops {
        match stop.outcome {
            StopOutcome::Stopped(_) => {
                stopped = true;
                if !quiet {
                    CliService::info(&format!("Stopped API server (PID: {})", stop.pid));
                }
            },
            StopOutcome::NotOurs => {
                CliService::warning(&format!(
                    "Left PID {} running on port {port}: it is not this installation's \
                     systemprompt API server, so it was not signalled.",
                    stop.pid
                ));
            },
            StopOutcome::NotRunning => {},
        }
    }

    if !quiet {
        if stopped {
            CliService::success("API server stopped");
        } else {
            CliService::info("API server not running");
        }
    }
    Ok(stopped)
}

async fn stop_agents(
    service_mgmt: &ServiceManagementService,
    force: bool,
    quiet: bool,
) -> Result<usize> {
    let agents = service_mgmt
        .get_services_by_type(ServiceModule::Agent)
        .await?;

    if agents.is_empty() {
        if !quiet {
            CliService::info("No agents running");
        }
        return Ok(0);
    }

    let mut stopped = 0usize;
    for agent in &agents {
        if !quiet {
            CliService::info(&format!("Stopping {}...", agent.name));
        }
        if record_stop(
            &agent.name,
            service_mgmt.stop_service(agent, force).await?,
            quiet,
        ) {
            stopped += 1;
        }
    }

    if !quiet {
        CliService::success(&format!("Stopped {} agents", stopped));
    }
    Ok(stopped)
}

async fn stop_mcp_servers(
    service_mgmt: &ServiceManagementService,
    force: bool,
    quiet: bool,
) -> Result<usize> {
    let servers = service_mgmt
        .get_services_by_type(ServiceModule::Mcp)
        .await?;

    if servers.is_empty() {
        if !quiet {
            CliService::info("No MCP servers running");
        }
        return Ok(0);
    }

    let mut stopped = 0usize;
    for server in &servers {
        if !quiet {
            CliService::info(&format!("Stopping {}...", server.name));
        }
        if record_stop(
            &server.name,
            service_mgmt.stop_service(server, force).await?,
            quiet,
        ) {
            stopped += 1;
        }
    }

    if !quiet {
        CliService::success(&format!("Stopped {} MCP servers", stopped));
    }
    Ok(stopped)
}

fn record_stop(name: &ServiceName, outcome: StopOutcome, quiet: bool) -> bool {
    match outcome {
        StopOutcome::Stopped(_) | StopOutcome::NotRunning => true,
        StopOutcome::NotOurs => {
            if !quiet {
                CliService::warning(&format!(
                    "{name}: the recorded process is not this service's child; left it running"
                ));
            }
            false
        },
    }
}

pub(super) async fn execute_individual_agent(
    ctx: &Arc<AppContext>,
    agent: &str,
    force: bool,
    config: &CliConfig,
) -> Result<CommandOutput> {
    if !config.is_json_output() {
        CliService::section(&format!("Stopping Agent: {}", agent));
    }

    let name = ServiceName::new(agent);
    let mode = if force {
        StopMode::Remove
    } else {
        StopMode::Disable
    };
    lifecycle::process_set(ctx, ServiceProcessKind::Agent)?
        .stop(Some(&name), mode)
        .await?;

    let message = format!("Agent {} stopped successfully", agent);
    if !config.is_json_output() {
        CliService::success(&message);
    }

    let output = StopIndividualOutput {
        service_type: "agent".to_owned(),
        service_name: name,
        stopped: true,
        message,
    };

    Ok(CommandOutput::card_value("Stop Agent", &output))
}

pub(super) async fn execute_individual_mcp(
    ctx: &Arc<AppContext>,
    server_name: &McpServerId,
    _force: bool,
    config: &CliConfig,
) -> Result<CommandOutput> {
    if !config.is_json_output() {
        CliService::section(&format!("Stopping MCP Server: {}", server_name));
    }

    lifecycle::process_set(ctx, ServiceProcessKind::McpServer)?
        .stop(
            Some(&ServiceName::new(server_name.as_str())),
            StopMode::Disable,
        )
        .await?;

    let message = format!("MCP server {} stopped successfully", server_name);
    if !config.is_json_output() {
        CliService::success(&message);
    }

    let output = StopIndividualOutput {
        service_type: "mcp".to_owned(),
        service_name: ServiceName::new(server_name.as_str()),
        stopped: true,
        message,
    };

    Ok(CommandOutput::card_value("Stop MCP Server", &output))
}
