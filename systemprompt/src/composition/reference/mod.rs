//! The reference composition: every core member of this build.
//!
//! Members come in a topological order of their declared dependency edges,
//! each with the terms the conferral table grants it, and the composition
//! hands the kernel the reservation table.
//!
//! [`CORE_MEMBER_IDS`] is the one list of every core member id the kernel
//! knows, whatever features this build links: the reference members' ids, the
//! id of every core member that holds reservation rows and the kernel's.
//! [`Composition::declare`] refuses an install member that takes one of them,
//! linked or not, enabled or not, and a core member whose id the list lacks,
//! so the list cannot fall behind the reference.
//!
//! [`reservations`] is the table of every row a core member holds — reserved
//! paths, privileged shapes, reserved CLI paths, the holders of the built-in
//! gateway prefixes, sealed conferrals, the one provider of each core-only
//! type and the providers of the install conferrals — beside the kernel's own
//! rows. It is
//! the same in every build: a member that is not linked, not composed or
//! disabled keeps its paths, so no install claims them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{KERNEL_OWNER, ReservationParts, Reservations};

use super::{Composition, CoreTerms, Member};

pub(crate) use self::core_id::CoreId;

mod agent_shapes;
mod cli;
mod conferrals;
mod core_id;
mod core_only;
mod documents_shapes;
mod files_shapes;
mod gateway_claims;
mod gateway_shapes;
mod identity_shapes;
mod joined;
mod mcp_shapes;
mod messaging_shapes;
mod parts;
mod paths;
mod relay_shapes;
mod scheduler_shapes;
mod shapes;

pub const CORE_MEMBER_IDS: &[&str] = &[
    "database",
    "events",
    "users",
    "logging",
    "authz",
    "oauth",
    "identity",
    "mcp",
    "mcp_host",
    "ai",
    "agent",
    "analytics",
    "content",
    CoreId::Documents.id(),
    "files",
    "brain",
    "relay",
    "notifications",
    "managed_resources",
    "gateway",
    "agent_runs",
    "generator",
    CoreId::Scheduler.id(),
    "remote_runtime",
    "live_page_tools",
    CoreId::ContentHttp.id(),
    CoreId::AnalyticsHttp.id(),
    CoreId::NotificationsHttp.id(),
    CoreId::AgentRunsApi.id(),
    CoreId::Cloud.id(),
    CoreId::MarketplaceHttp.id(),
    CoreId::FilesHttp.id(),
    CoreId::McpHttp.id(),
    CoreId::AgentHttp.id(),
    CoreId::BrainHttp.id(),
    CoreId::GatewayHttp.id(),
    CoreId::IdentityHttp.id(),
    CoreId::Issues.id(),
    CoreId::RelayHttp.id(),
    CoreId::Slack.id(),
    CoreId::Teams.id(),
    KERNEL_OWNER,
];

#[must_use]
pub const fn reservations() -> Reservations {
    Reservations::__from_facade(ReservationParts {
        paths: paths::MEMBER_PATHS,
        shapes: joined::MEMBER_SHAPES,
        cli: cli::MEMBER_CLI_PATHS,
        gateway_prefixes: gateway_claims::MEMBER_GATEWAY_PREFIXES,
        conferrals: conferrals::CONFERRALS,
        core_only: core_only::CORE_ONLY_TYPES,
        install_providers: conferrals::INSTALL_PROVIDERS,
        core_ids: CORE_MEMBER_IDS,
        condition_rows: conferrals::CONDITION_ROWS,
    })
}

#[must_use]
pub(super) fn is_core_member_id(id: &str) -> bool {
    CORE_MEMBER_IDS.contains(&id)
}

#[must_use]
pub fn reference() -> Composition {
    let mut members = kernel_members();
    members.extend(domain_members());
    members.extend(entry_members());
    #[cfg(feature = "remote-runtime")]
    members.push(Member::core::<crate::remote::RemoteRuntimeExtension>(
        CoreTerms::OPTIONAL,
    ));
    #[cfg(feature = "live-pages")]
    members.push(Member::core::<super::live_pages::LivePageToolsExtension>(
        CoreTerms::OPTIONAL,
    ));
    Composition {
        members,
        removed: Vec::new(),
        #[cfg(feature = "config")]
        secrets: Vec::new(),
    }
}

fn kernel_members() -> Vec<Member> {
    vec![
        #[cfg(feature = "database")]
        Member::core::<systemprompt_database::DatabaseExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "events")]
        Member::core::<systemprompt_events::EventsExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "api")]
        Member::core::<systemprompt_users::UsersExtension>(CoreTerms::REQUIRED),
        #[cfg(feature = "logging")]
        Member::core::<systemprompt_logging::LoggingExtension>(CoreTerms::REQUIRED),
        #[cfg(feature = "security")]
        Member::core::<systemprompt_governance::authz::AuthzExtension>(CoreTerms::REQUIRED),
        #[cfg(feature = "api")]
        Member::core::<systemprompt_oauth::OauthExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "api")]
        Member::core::<systemprompt_oauth_issuance::IdentityExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "mcp-servers")]
        Member::core::<systemprompt_mcp::McpExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "api")]
        Member::core::<systemprompt_mcp_host::McpHostExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "ai")]
        Member::core::<systemprompt_ai::AiExtension>(CoreTerms::OPTIONAL),
    ]
}

fn domain_members() -> Vec<Member> {
    vec![
        #[cfg(feature = "marketplace")]
        Member::core::<systemprompt_marketplace::ManagedResourcesExtension>(CoreTerms::REQUIRED),
        #[cfg(feature = "agents")]
        Member::core::<systemprompt_agent::AgentExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "analytics")]
        Member::core::<systemprompt_analytics::AnalyticsExtension>(CoreTerms::REQUIRED),
        #[cfg(all(feature = "api", feature = "files"))]
        Member::core::<systemprompt_documents::extension::DocumentsExtension>(CoreTerms {
            required: true,
            core: Some(CoreId::Documents),
            substitutable: &[],
        }),
        #[cfg(all(feature = "api", feature = "files"))]
        Member::core::<systemprompt_files::FilesExtension>(CoreTerms::REQUIRED),
        #[cfg(feature = "content")]
        Member::core::<systemprompt_content::ContentExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "files")]
        Member::core::<systemprompt_issues::extension::IssuesExtension>(CoreTerms::conferred(
            CoreId::Issues,
        )),
        #[cfg(feature = "brain")]
        Member::core::<systemprompt_brain::BrainExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "relay")]
        Member::core::<systemprompt_relay::RelayExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "notifications")]
        Member::core::<systemprompt_notifications::NotificationsExtension>(CoreTerms::OPTIONAL),
        #[cfg(all(feature = "api", feature = "ai"))]
        Member::core::<systemprompt_gateway::extension::GatewayExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "agent-runs")]
        Member::core::<systemprompt_agent_runs::AgentRunsExtension>(CoreTerms::OPTIONAL),
        #[cfg(feature = "content")]
        Member::core::<systemprompt_generator::GeneratorExtension>(CoreTerms::OPTIONAL),
    ]
}

fn entry_members() -> Vec<Member> {
    vec![
        #[cfg(feature = "api")]
        Member::core::<systemprompt_scheduler::SchedulerExtension>(CoreTerms::required_core(
            CoreId::Scheduler,
        )),
        #[cfg(feature = "content")]
        Member::core::<systemprompt_content_entry::extension::ContentHttpExtension>(
            CoreTerms::conferred(CoreId::ContentHttp),
        ),
        #[cfg(all(feature = "api", feature = "files"))]
        Member::core::<systemprompt_files_entry::extension::FilesHttpExtension>(
            CoreTerms::conferred(CoreId::FilesHttp),
        ),
        #[cfg(feature = "analytics")]
        Member::core::<systemprompt_analytics_entry::extension::AnalyticsHttpExtension>(
            CoreTerms::conferred(CoreId::AnalyticsHttp),
        ),
        #[cfg(feature = "notifications")]
        Member::core::<systemprompt_notifications_entry::extension::NotificationsHttpExtension>(
            CoreTerms::conferred(CoreId::NotificationsHttp),
        ),
        #[cfg(feature = "marketplace")]
        Member::core::<systemprompt_marketplace_entry::extension::MarketplaceHttpExtension>(
            CoreTerms::conferred(CoreId::MarketplaceHttp),
        ),
        #[cfg(all(feature = "agent-runs", feature = "api"))]
        Member::core::<systemprompt_agent_runs_entry::extension::AgentRunsApiExtension>(
            CoreTerms::conferred(CoreId::AgentRunsApi),
        ),
        #[cfg(feature = "mcp-servers")]
        Member::core::<systemprompt_mcp_entry::extension::McpHttpExtension>(CoreTerms::conferred(
            CoreId::McpHttp,
        )),
        #[cfg(feature = "agents")]
        Member::core::<systemprompt_agent_entry::extension::AgentHttpExtension>(
            CoreTerms::conferred(CoreId::AgentHttp),
        ),
        #[cfg(all(feature = "api", feature = "ai"))]
        Member::core::<systemprompt_gateway_entry::extension::GatewayHttpExtension>(
            CoreTerms::conferred(CoreId::GatewayHttp),
        ),
        #[cfg(feature = "identity")]
        Member::core::<systemprompt_identity_entry::extension::IdentityHttpExtension>(
            CoreTerms::conferred(CoreId::IdentityHttp),
        ),
        #[cfg(feature = "brain")]
        Member::core::<systemprompt_brain_entry::extension::BrainHttpExtension>(
            CoreTerms::conferred(CoreId::BrainHttp),
        ),
        #[cfg(feature = "relay")]
        Member::core::<systemprompt_relay_entry::RelayHttpExtension>(CoreTerms::conferred(
            CoreId::RelayHttp,
        )),
        #[cfg(feature = "cloud")]
        Member::core::<systemprompt_cloud_entry::CloudCliExtension>(CoreTerms::conferred(
            CoreId::Cloud,
        )),
        #[cfg(feature = "slack")]
        Member::core::<systemprompt_slack_entry::SlackExtension>(CoreTerms::conferred(
            CoreId::Slack,
        )),
        #[cfg(feature = "teams")]
        Member::core::<systemprompt_teams_entry::TeamsExtension>(CoreTerms::conferred(
            CoreId::Teams,
        )),
    ]
}
