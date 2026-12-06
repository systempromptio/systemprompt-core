//! Schedule create, edit and every fire check the agent: an agent the
//! registry does not hold enabled is refused and nothing is stored, an agent
//! whose scopes the owner's permissions do not satisfy is refused, a fire
//! after the owner lost that permission pauses the schedule with
//! `AgentNotPermitted`. A notice about a schedule is visible to its owner only:
//! a stranger, a malformed id and an unknown id are hidden. A schedule's
//! model is trimmed, and a blank or overlong one is refused on create and on
//! edit.

use std::sync::Arc;

use anyhow::Result;
use systemprompt_agent_runs::ScheduleError;
use systemprompt_agent_runs::remote::{ChoiceRefused, MAX_CHOICE_LEN};
use systemprompt_agent_runs::schedules::{
    ScheduleAgents, ScheduleRepository, ScheduleService, ScheduleVisibility,
};
use systemprompt_extension::{ResourceVisibility, Visibility};
use systemprompt_identifiers::{AgentName, ModelId, UserId};
use systemprompt_models::notifications::{SCHEDULE_SUBJECT, SubjectRef};
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleCadence, ScheduleListQuery, SchedulePauseReason, ScheduleState,
    WorkspaceSource,
};
use systemprompt_test_fixtures::seed_user_row_with_roles;
use systemprompt_traits::{AgentInfo, AgentRegistryProvider, RegistryError, ServiceOAuthConfig};
use systemprompt_users::UserRepository;

use super::common::setup_ctx;

pub(crate) struct FixtureAgents;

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

impl AgentRegistryProvider for FixtureAgents {
    fn get_agent(&self, name: &str) -> Result<AgentInfo, RegistryError> {
        match name {
            "open_agent" => Ok(info(name, &["user"])),
            "admin_agent" => Ok(info(name, &["admin"])),
            "test-agent" => Ok(AgentInfo {
                oauth: ServiceOAuthConfig {
                    required: false,
                    ..info(name, &[]).oauth
                },
                ..info(name, &[])
            }),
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
        cadence: Some(ScheduleCadence {
            cron: "0 2 * * *".to_owned(),
            time_zone: None,
        }),
        model: None,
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
    let schedules = checked(&pool);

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

#[tokio::test]
async fn a_schedule_model_is_trimmed_and_a_blank_or_overlong_one_is_refused() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = UserId::new(format!("schedule-model-{}", uuid::Uuid::new_v4()));
    seed_user_row_with_roles(
        &pool,
        &owner,
        &format!("{owner}@example.test"),
        &["user".to_owned()],
    )
    .await?;
    let schedules = checked(&pool);
    let with_model = |model: String| -> Result<CreateScheduleRequest> {
        Ok(CreateScheduleRequest {
            model: Some(ModelId::new(model)),
            ..request("open_agent")?
        })
    };

    let blank = schedules
        .create(&owner, &with_model("   ".to_owned())?)
        .await;
    assert!(
        matches!(blank, Err(ScheduleError::Choice(ChoiceRefused::BlankModel))),
        "{blank:?}"
    );
    let overlong = schedules
        .create(&owner, &with_model("m".repeat(MAX_CHOICE_LEN + 1))?)
        .await;
    assert!(
        matches!(
            overlong,
            Err(ScheduleError::Choice(ChoiceRefused::TooLong { .. }))
        ),
        "{overlong:?}"
    );
    let page = schedules
        .list(&owner, &ScheduleListQuery::default())
        .await?;
    assert!(
        page.schedules.is_empty(),
        "a refused schedule is never stored"
    );

    let created = schedules
        .create(&owner, &with_model(" claude-test ".to_owned())?)
        .await?;
    assert_eq!(created.model, Some(ModelId::new("claude-test")));
    let edited = schedules
        .update(&owner, &created.id, &with_model(String::new())?)
        .await;
    assert!(
        matches!(
            edited,
            Err(ScheduleError::Choice(ChoiceRefused::BlankModel))
        ),
        "an edit is vetted as a create is: {edited:?}"
    );
    assert_eq!(
        schedules.get(&owner, &created.id).await?.model,
        Some(ModelId::new("claude-test"))
    );
    Ok(())
}

fn checked(pool: &systemprompt_database::DbPool) -> ScheduleService {
    ScheduleService::new(
        ScheduleRepository::new(pool),
        None,
        ScheduleAgents::new(Arc::new(FixtureAgents), Arc::new(UserRepository::new(pool))),
    )
}

async fn owner_with(pool: &systemprompt_database::DbPool, roles: &[&str]) -> Result<UserId> {
    let owner = UserId::new(format!("schedule-agents-{}", uuid::Uuid::new_v4()));
    let roles: Vec<String> = roles.iter().map(|r| (*r).to_owned()).collect();
    seed_user_row_with_roles(pool, &owner, &format!("{owner}@example.test"), &roles).await?;
    Ok(owner)
}

#[tokio::test]
async fn a_fire_after_the_owner_lost_the_agents_scope_pauses_the_schedule() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = owner_with(&pool, &["user", "admin"]).await?;
    let schedules = checked(&pool);
    let created = schedules.create(&owner, &request("admin_agent")?).await?;

    sqlx::query("UPDATE users SET roles = ARRAY['user'] WHERE id = $1")
        .bind(owner.as_str())
        .execute(pool.write_pool().as_ref())
        .await?;
    sqlx::query(
        "UPDATE session_schedules SET next_fire_at = NOW() - INTERVAL '1 minute' WHERE id = $1",
    )
    .bind(created.id.as_str())
    .execute(pool.write_pool().as_ref())
    .await?;
    let pass = schedules.fire_due(chrono::Utc::now(), 100).await?;

    assert_eq!(pass.fired, 0, "the refused fire starts nothing");
    assert!(pass.failed >= 1);
    let after = schedules.get(&owner, &created.id).await?;
    assert_eq!(
        after.state,
        ScheduleState::Paused {
            reason: SchedulePauseReason::AgentNotPermitted
        }
    );
    assert!(
        after.next_fire_at.is_none(),
        "a paused schedule does not fire again"
    );
    Ok(())
}

#[tokio::test]
async fn a_schedule_notice_is_visible_to_its_owner_only() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = owner_with(&pool, &["user"]).await?;
    let stranger = owner_with(&pool, &["user"]).await?;
    let created = checked(&pool)
        .create(&owner, &request("open_agent")?)
        .await?;
    let visibility = ScheduleVisibility::new(ScheduleRepository::new(&pool));
    let subject = |id: &str| SubjectRef::new(SCHEDULE_SUBJECT, id);

    assert!(matches!(
        visibility
            .visible(&subject(created.id.as_str()), &owner)
            .await?,
        Visibility::Visible { .. }
    ));
    let unknown = uuid::Uuid::new_v4().to_string();
    for (id, reader) in [
        (created.id.as_str(), &stranger),
        ("not a schedule id", &owner),
        (unknown.as_str(), &owner),
    ] {
        assert!(
            matches!(
                visibility.visible(&subject(id), reader).await?,
                Visibility::Hidden
            ),
            "{id} for {reader}"
        );
    }
    Ok(())
}
