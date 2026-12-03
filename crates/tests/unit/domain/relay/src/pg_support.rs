//! The Postgres suites' database: the pool, people to own devices, and a
//! store over both.
//!
//! The suites need `DATABASE_URL` naming a database migrated with the users
//! table and the relay schema. Without it each test returns early and says
//! why, so a run with no database is visible in the output.

use std::sync::Arc;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use systemprompt_identifiers::UserId;
use systemprompt_relay::PgRelayStore;
use systemprompt_relay::ids::RelayDeviceId;

pub(crate) const NO_DATABASE: &str = "skipped: DATABASE_URL is not set; the relay Postgres suites need a \
     database with the users table and the relay schema";

pub(crate) async fn database() -> Option<Arc<PgPool>> {
    let Some(url) = std::env::var("DATABASE_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
    else {
        eprintln!("{NO_DATABASE}");
        return None;
    };
    let pool = PgPoolOptions::new()
        .max_connections(6)
        .connect(&url)
        .await
        .expect("DATABASE_URL is set but the database refuses the connection");
    Some(Arc::new(pool))
}

pub(crate) async fn person(pool: &PgPool) -> UserId {
    let id = format!("relay-test-{}", RelayDeviceId::generate());
    sqlx::query("INSERT INTO users (id, name, email) VALUES ($1, $1, $1 || '@example.test')")
        .bind(&id)
        .execute(pool)
        .await
        .expect("insert a person");
    UserId::new(id)
}

pub(crate) async fn store() -> Option<(Arc<PgPool>, PgRelayStore)> {
    let pool = database().await?;
    let store = PgRelayStore::new(Arc::clone(&pool));
    Some((pool, store))
}
