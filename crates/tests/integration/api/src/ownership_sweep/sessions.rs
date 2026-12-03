use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_test_fixtures::seed_admin_credential;

use super::engine::{Fixture, get, sweep};
use super::table::Family;
use crate::common::setup_ctx;
use crate::routes_sessions::{
    Sessions as SessionRoutes, hold_call, mount, nightly_schedule, remote_session,
};

struct Sessions {
    state: SessionRoutes,
    owner: UserId,
    stranger: UserId,
    id: String,
}

impl Fixture for Sessions {
    fn owner(&self) -> Router {
        self.state.sessions_as(&self.owner)
    }

    fn stranger(&self) -> Router {
        self.state.sessions_as(&self.stranger)
    }

    fn resource(&self) -> &str {
        &self.id
    }

    fn absent(&self) -> String {
        ContextId::generate().as_str().to_owned()
    }

    fn owner_view(&self) -> Request<Body> {
        get(&format!("/{}", self.id))
    }
}

struct Schedules {
    state: SessionRoutes,
    owner: UserId,
    stranger: UserId,
    id: String,
}

impl Fixture for Schedules {
    fn owner(&self) -> Router {
        self.state.sessions_as(&self.owner)
    }

    fn stranger(&self) -> Router {
        self.state.sessions_as(&self.stranger)
    }

    fn resource(&self) -> &str {
        &self.id
    }

    fn owner_view(&self) -> Request<Body> {
        get(&format!("/schedules/{}", self.id))
    }
}

struct Approvals {
    state: SessionRoutes,
    owner: UserId,
    stranger: UserId,
    id: String,
}

impl Fixture for Approvals {
    fn owner(&self) -> Router {
        self.state.approvals_as(&self.owner)
    }

    fn stranger(&self) -> Router {
        self.state.approvals_as(&self.stranger)
    }

    fn resource(&self) -> &str {
        &self.id
    }

    fn owner_view(&self) -> Request<Body> {
        get(&format!("/{}", self.id))
    }

    fn extra_views(&self) -> Vec<Request<Body>> {
        vec![get("/")]
    }
}

async fn users(pool: &systemprompt_database::DbPool, label: &str) -> Result<(UserId, UserId)> {
    let owner = seed_admin_credential(pool, &format!("sweep-{label}-owner"))
        .await?
        .user_id;
    let stranger = seed_admin_credential(pool, &format!("sweep-{label}-stranger"))
        .await?
        .user_id;
    Ok((owner, stranger))
}

#[tokio::test]
async fn a_second_user_is_refused_every_owned_session_route() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let (owner, stranger) = users(&pool, "session").await?;
    let state = mount(&pool)?;
    let id = remote_session(&state, &owner).await?.as_str().to_owned();
    sweep(
        &Sessions {
            state,
            owner,
            stranger,
            id,
        },
        Family::Sessions,
    )
    .await
}

#[tokio::test]
async fn a_second_user_is_refused_every_owned_schedule_route() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let (owner, stranger) = users(&pool, "schedule").await?;
    let state = mount(&pool)?;
    let id = nightly_schedule(&state, &owner).await?.as_str().to_owned();
    sweep(
        &Schedules {
            state,
            owner,
            stranger,
            id,
        },
        Family::Schedules,
    )
    .await
}

#[tokio::test]
async fn a_second_user_is_refused_every_owned_approval_route() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let (owner, stranger) = users(&pool, "approval").await?;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let id = hold_call(&state, &owner, &context_id, 900)
        .await?
        .as_str()
        .to_owned();
    sweep(
        &Approvals {
            state,
            owner,
            stranger,
            id,
        },
        Family::Approvals,
    )
    .await
}
