//! `infra services cleanup` command clearing stale service state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::commands::shared::app_context;
use crate::kernel::KernelHost;
use anyhow::Result;
use systemprompt_extension::cli::{CommandOutput, require_confirmation};
use systemprompt_loader::subprocess;
use systemprompt_logging::CliService;
use systemprompt_scheduler::{
    OrphanCleanupReport, OrphanDisposition, ServiceManagementService, port_holders,
};

use super::types::CleanupOutput;
use super::{get_api_port, get_api_root};

pub(super) async fn execute(
    yes: bool,
    dry_run: bool,
    host: &dyn KernelHost,
) -> Result<CommandOutput> {
    let config = host.output();
    let quiet = config.is_json_output();
    if !quiet {
        CliService::section("Cleaning Up Services");
    }

    let app = app_context(host).await?;
    let service_mgmt = ServiceManagementService::new(
        app.kernel()
            .state()
            .get::<std::sync::Arc<systemprompt_database::ServiceRepository>>()?
            .as_ref()
            .clone(),
        host.profile()?.server.shutdown,
    );
    let api_port = get_api_port(host.profile()?);

    if !quiet {
        CliService::info("Finding running services...");
    }
    let running_services = service_mgmt.get_running_services_with_pid().await?;
    let api_pid = port_holders(api_port).await?.first().copied();

    if running_services.is_empty() && api_pid.is_none() {
        return Ok(no_services_result(quiet, dry_run));
    }

    if dry_run {
        return Ok(dry_run_result(&running_services, api_pid, api_port, quiet).await);
    }

    let service_count = running_services.len() + usize::from(api_pid.is_some());
    require_confirmation(
        host.prompter(),
        &format!("This will stop {} service(s). Continue?", service_count),
        yes,
        config,
    )?;

    let report = service_mgmt
        .cleanup_all_orphans(api_port, get_api_root(host.profile()?))
        .await?;
    render_cleanup_report(&report, quiet);

    let cleaned = report.services_cleaned();
    let stale_count = usize::try_from(report.stale_entries_removed).unwrap_or(usize::MAX);
    let message = format_cleanup_message(cleaned, quiet);
    let output = CleanupOutput {
        services_cleaned: cleaned,
        stale_entries_removed: stale_count,
        dry_run: false,
        message,
    };
    Ok(CommandOutput::card_value("Service Cleanup", &output))
}

pub fn render_cleanup_report(report: &OrphanCleanupReport, quiet: bool) {
    if quiet {
        return;
    }
    for outcome in &report.outcomes {
        match outcome.disposition {
            OrphanDisposition::StaleEntry => {
                CliService::info(&format!(
                    "Cleaning stale entry: {} (PID {} not running)",
                    outcome.name, outcome.pid
                ));
            },
            OrphanDisposition::Stopped => {
                CliService::info(&format!(
                    "Stopping {} (PID: {}, port: {})...",
                    outcome.name, outcome.pid, outcome.port
                ));
            },
            OrphanDisposition::NotOurs => {
                CliService::warning(&format!(
                    "Left PID {} running: it is not {}'s process; entry cleared",
                    outcome.pid, outcome.name
                ));
            },
        }
    }
    for stop in report.api_stopped() {
        CliService::info(&format!("Stopped API server (PID: {})", stop.pid));
    }
    for stop in report.api_not_ours() {
        CliService::warning(&format!(
            "Left PID {} running on the API port: it is not a verified systemprompt API server",
            stop.pid
        ));
    }
    if report.stale_entries_removed > 0 {
        CliService::info(&format!(
            "Cleaned {} stale database entries",
            report.stale_entries_removed
        ));
    }
}

pub fn no_services_result(quiet: bool, dry_run: bool) -> CommandOutput {
    let message = "No running services found".to_owned();
    if !quiet {
        CliService::info(&message);
    }
    CommandOutput::card_value(
        "Service Cleanup",
        &CleanupOutput {
            services_cleaned: 0,
            stale_entries_removed: 0,
            dry_run,
            message,
        },
    )
}

pub async fn dry_run_result(
    running_services: &[systemprompt_database::ServiceConfig],
    api_pid: Option<u32>,
    api_port: u16,
    quiet: bool,
) -> CommandOutput {
    if !quiet {
        CliService::section("Dry Run - Would clean the following:");
        for service in running_services {
            log_service_state(service).await;
        }
        if let Some(pid) = api_pid {
            CliService::info(&format!(
                "  [running] API server (PID: {}, port: {})",
                pid, api_port
            ));
        }
        CliService::info("Run without --dry-run to execute cleanup");
    }
    let service_count = running_services.len() + usize::from(api_pid.is_some());
    CommandOutput::card_value(
        "Service Cleanup (Dry Run)",
        &CleanupOutput {
            services_cleaned: service_count,
            stale_entries_removed: 0,
            dry_run: true,
            message: format!("Would clean {} service(s)", service_count),
        },
    )
}

pub async fn log_service_state(service: &systemprompt_database::ServiceConfig) {
    let Some(pid) = service.pid else { return };
    let running = match u32::try_from(pid) {
        Ok(pid) => subprocess::is_running(pid).await,
        Err(_) => false,
    };
    if running {
        CliService::info(&format!(
            "  [running] {} (PID: {}, port: {})",
            service.name, pid, service.port
        ));
    } else {
        CliService::info(&format!(
            "  [stale] {} (PID {} not running)",
            service.name, pid
        ));
    }
}

pub fn format_cleanup_message(cleaned: usize, quiet: bool) -> String {
    if cleaned > 0 {
        let msg = format!("Cleaned up {} services", cleaned);
        if !quiet {
            CliService::success(&msg);
        }
        msg
    } else {
        let msg = "No running services found".to_owned();
        if !quiet {
            CliService::info(&msg);
        }
        msg
    }
}
