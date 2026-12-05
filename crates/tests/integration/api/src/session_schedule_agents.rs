//! Schedule create and edit check the agent at the door: an agent the
//! registry does not hold enabled is refused with 400 and nothing is stored,
//! and an agent whose user-role scope the owner's roles do not grant is
//! refused with 403.

use std::sync::Arc;

use anyhow::Result;
use systemprompt_agent_runs::ScheduleError;
use systemprompt_agent_runs::schedules::{ScheduleAgents, ScheduleRepository, ScheduleService};
use systemprompt_identifiers::{AgentName, UserId};
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleCadence, ScheduleListQuery, WorkspaceSource,
};
use systemprompt_test_fixtures::seed_user_row_with_roles;
use systemprompt_traits::{AgentInfo, AgentRegistryProvider, RegistryError, ServiceOAuthConfig};
use systemprompt_users::UserRepository;

use super::common::setup_ctx;

struct TwoAgents;

fn info(name: &str, scopes: &[&str]) -> AgentInfo {
    AgentInfo {
        name: name.to_owned(),
        port: 9001,
        enabled: true,
        oauth: ServiceOAuthConfig {
            required: true,
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            audience: "a2a".to_owned(),
            ema: false,
        },
    }
}

impl AgentRegistryProvider for TwoAgents {
    fn get_agent(&self, name: &str) -> Result<AgentInfo, RegistryError> {
        match name {
            "open_agent" => Ok(info(name, &["user"])),
            "admin_agent" => Ok(info(name, &["admin"])),
            _ => Err(RegistryError::NotFound {
                service: systemprompt_identifiers::ServiceName::new(name),
            }),
        }
    }

    fn list_enabled_agents(&self) -> Result<Vec<AgentInfo>, RegistryError> {
        Ok(vec![
            info("open_agent", &["user"]),
            info("admin_agent", &["admin"]),
        ])
    }

    fn get_default_agent(&self) -> Result<AgentInfo, RegistryError> {
        Ok(info("open_agent", &["user"]))
    }
}

fn request(agent: &str) -> Result<CreateScheduleRequest> {
    Ok(CreateScheduleRequest {
        name: "Nightly triage".to_owned(),
        agent: AgentName::try_new(agent)?,
        prompt: "Triage the inbox".to_owned(),
        workspace: WorkspaceSource::None,
        cadence: ScheduleCadence {
            cron: "0 2 * * *".to_owned(),
        },
    })
}

#[tokio::test]
async fn a_schedule_names_only_an_agent_its_owner_may_run() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = UserId::new(format!("schedule-agents-{}", uuid::Uuid::new_v4()));
    seed_user_row_with_roles(
        &pool,
        &owner,
        &format!("{owner}@example.test"),
        &["user".to_owned()],
    )
    .await?;
    let schedules = ScheduleService::new(ScheduleRepository::new(&pool), None).checking_agents(
        ScheduleAgents::new(Arc::new(TwoAgents), Arc::new(UserRepository::new(&pool))),
    );

    let unknown = schedules.create(&owner, &request("no_such_agent")?).await;
    assert!(
        matches!(unknown, Err(ScheduleError::UnknownAgent(_))),
        "{unknown:?}"
    );
    let forbidden = schedules.create(&owner, &request("admin_agent")?).await;
    assert!(
        matches!(forbidden, Err(ScheduleError::AgentNotPermitted(_))),
        "{forbidden:?}"
    );
    let page = schedules
        .list(&owner, &ScheduleListQuery::default())
        .await?;
    assert!(
        page.schedules.is_empty(),
        "a refused schedule is never stored"
    );

    let created = schedules.create(&owner, &request("open_agent")?).await?;
    let edited = schedules
        .update(&owner, &created.id, &request("no_such_agent")?)
        .await;
    assert!(
        matches!(edited, Err(ScheduleError::UnknownAgent(_))),
        "an edit is checked as a create is: {edited:?}"
    );
    assert_eq!(
        schedules.get(&owner, &created.id).await?.agent.as_str(),
        "open_agent"
    );
    Ok(())
}
