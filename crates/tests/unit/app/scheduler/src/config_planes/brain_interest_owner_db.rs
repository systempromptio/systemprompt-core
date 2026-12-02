//! `admin config apply` writes a brain interest through the plane context
//! the composed reconcile service builds. That context withholds the sealed
//! user directory, so the interest's owner resolves through the
//! `UserLookup` the service registers: an interest owned by an email applies
//! and stores the user's id.

use systemprompt_brain::plane::{BrainPlane, DeclaredBrain};
use systemprompt_identifiers::UserId;
use systemprompt_provider_contracts::{
    ChangeSource, ConfigPlane, PlaneContext, PlaneTx, ResolvedEntities, ResolvedEntity,
};
use systemprompt_scheduler::repository::ConfigReconcileRepository;
use systemprompt_scheduler::services::ConfigReconcileService;
use systemprompt_test_fixtures::{AppContextSeeds as _, test_database_url};
use systemprompt_traits::UserLookup;

const SOURCE: &str = "brain/interests/test.yaml";

fn declared(owner: &str) -> DeclaredBrain {
    DeclaredBrain {
        kinds: Vec::new(),
        topics: Vec::new(),
        interests: vec![
            serde_json::from_value(serde_json::json!({
                "id": "renewals-apply",
                "name": "Renewals",
                "owner": owner,
                "question": "which prices changed?",
            }))
            .expect("interest"),
        ],
        workflows: Vec::new(),
        filters: None,
        importance: None,
        retrieval: None,
        synonyms: None,
    }
}

fn resolved(brain: &DeclaredBrain) -> ResolvedEntities {
    brain
        .entity_list()
        .expect("entities encode")
        .into_iter()
        .map(|(key, value)| {
            (
                key,
                ResolvedEntity {
                    value: Some(value),
                    source: ChangeSource::Code(SOURCE.to_owned()),
                },
            )
        })
        .collect()
}

#[tokio::test]
async fn config_apply_resolves_an_interest_owned_by_an_email() {
    let (app, _schedule) = crate::test_extension::scheduled_app(&test_database_url()).await;
    let pool = app.db_pool().write_pool();
    let owner = UserId::generate();
    let email = format!("interest-owner-{}@test.invalid", owner.as_str());
    sqlx::query("INSERT INTO users (id, name, email, roles) VALUES ($1, $2, $3, $4)")
        .bind(owner.as_str())
        .bind(format!("interest-owner-{}", owner.as_str()))
        .bind(&email)
        .bind(Vec::<String>::new())
        .execute(pool.as_ref())
        .await
        .expect("insert user");

    let service = ConfigReconcileService::from_app_context(
        &app,
        ConfigReconcileRepository::new(app.db_pool()),
    )
    .expect("plane service");
    assert!(
        service.plane_dependencies().find::<UserLookup>().is_some(),
        "the plane context carries the user lookup"
    );

    let root = std::env::temp_dir();
    let ctx = PlaneContext::new(&root, service.plane_dependencies());
    let mut tx = pool.begin().await.expect("begin");
    BrainPlane
        .write(
            &ctx,
            &mut PlaneTx::new(&mut tx),
            &resolved(&declared(&email.to_uppercase())),
        )
        .await
        .expect("an email-owned interest applies");
    let stored: Option<String> =
        sqlx::query_scalar("SELECT owner_user_id FROM brain_interests WHERE id = $1")
            .bind("renewals-apply")
            .fetch_one(&mut *tx)
            .await
            .expect("interest row");
    assert_eq!(stored.as_deref(), Some(owner.as_str()));
    tx.rollback().await.expect("rollback");
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner.as_str())
        .execute(pool.as_ref())
        .await
        .expect("delete user");
}
