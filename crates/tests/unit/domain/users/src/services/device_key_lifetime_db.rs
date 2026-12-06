//! A device key keeps a person's session standing and renewing only while the
//! deployment's API-key lifetime ceiling admits it, as on the API routes.

use std::sync::Arc;

use chrono::{Duration, Utc};
use systemprompt_identifiers::{ApiKeyId, UserId};
use systemprompt_test_fixtures::{ensure_test_bootstrap, seed_user_row, test_db_pool};
use systemprompt_users::{
    ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, IssueApiKeyParams, UserProvider,
    UserRepository, UserService,
};
use uuid::Uuid;

struct Device {
    pool: systemprompt_database::DbPool,
    key: ApiKeyId,
    secret: String,
}

async fn device_key_aged(days: i64) -> Device {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let user_id = UserId::new(Uuid::new_v4().to_string());
    let email = format!("aged-{}@key.invalid", Uuid::new_v4().simple());
    seed_user_row(&pool, &user_id, &email).await.expect("user");
    let issued = ApiKeyService::new(
        Arc::new(UserRepository::new(&pool)),
        ApiKeyLifetime::unbounded(),
    )
    .issue(IssueApiKeyParams {
        user_id: &user_id,
        name: "linked phone",
        expires_at: None,
        limits: &ApiKeyLimits::default(),
        scopes: &[],
        purpose: None,
        kind: ApiKeyKind::Device,
    })
    .await
    .expect("issue device key");
    sqlx::query("UPDATE user_api_keys SET created_at = $1 WHERE id = $2")
        .bind(Utc::now() - Duration::days(days))
        .bind(issued.record.id.as_str())
        .execute(pool.write_pool().as_ref())
        .await
        .expect("backdate the key");
    Device {
        pool,
        key: issued.record.id,
        secret: issued.secret,
    }
}

fn users(device: &Device, max_days: u32) -> UserService {
    UserService::new(Arc::new(UserRepository::new(&device.pool)))
        .with_api_key_lifetime(ApiKeyLifetime::from_max_days(Some(max_days)))
}

#[tokio::test]
async fn a_device_key_older_than_the_ceiling_neither_stands_nor_renews() {
    let device = device_key_aged(10).await;
    let users = users(&device, 5);

    assert!(
        !UserProvider::device_key_stands(&users, &device.key)
            .await
            .expect("stands")
    );
    assert!(
        !UserProvider::device_key_presented(&users, &device.key, &device.secret)
            .await
            .expect("presented")
    );
}

#[tokio::test]
async fn a_device_key_inside_the_ceiling_stands_and_renews() {
    let device = device_key_aged(2).await;
    let users = users(&device, 5);

    assert!(
        UserProvider::device_key_stands(&users, &device.key)
            .await
            .expect("stands")
    );
    assert!(
        UserProvider::device_key_presented(&users, &device.key, &device.secret)
            .await
            .expect("presented")
    );
}
