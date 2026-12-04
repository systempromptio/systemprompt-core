use crate::{create_test_user, setup_test_db};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{ClientId, UserId};
use systemprompt_oauth::repository::{ClientRepository, DeclaredClientWrite};
use uuid::Uuid;

async fn declare(db: &DbPool, id: &ClientId, owner: &UserId, first_party_web: bool) {
    let redirects = vec!["/admin/login".to_owned()];
    let grants = vec!["authorization_code".to_owned(), "refresh_token".to_owned()];
    let pool = db.write_pool();
    let mut tx = pool.begin().await.expect("begin");
    ClientRepository::upsert_declared_on(
        &mut tx,
        &DeclaredClientWrite {
            client_id: id,
            client_name: "Console",
            owner_user_id: owner,
            is_active: true,
            secret_key: None,
            secret_hash: None,
            redirect_uris: &redirects,
            grant_types: &grants,
            scopes: &[],
            person_ui: false,
            source: "identity/console.yaml",
        },
    )
    .await
    .expect("upsert");
    ClientRepository::set_first_party_web_on(&mut tx, id, first_party_web)
        .await
        .expect("mark");
    tx.commit().await.expect("commit");
}

async fn listed(db: &DbPool, id: &ClientId) -> bool {
    let pool = db.write_pool();
    let mut conn = pool.acquire().await.expect("conn");
    ClientRepository::list_first_party_web_on(&mut conn)
        .await
        .expect("list")
        .contains(id)
}

async fn refresh_tokens_of(db: &DbPool, id: &ClientId) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM oauth_refresh_tokens WHERE client_id = $1")
        .bind(id.as_str())
        .fetch_one(db.write_pool().as_ref())
        .await
        .expect("count")
}

async fn seed_refresh_token(db: &DbPool, id: &ClientId, owner: &UserId) {
    sqlx::query(
        "INSERT INTO oauth_refresh_tokens (token_id, client_id, user_id, scope, expires_at, \
         family_id) VALUES ($1, $2, $3, 'user', now() + interval '1 hour', $1)",
    )
    .bind(format!("rt-{}", Uuid::new_v4().simple()))
    .bind(id.as_str())
    .bind(owner.as_str())
    .execute(db.write_pool().as_ref())
    .await
    .expect("seed refresh token");
}

#[tokio::test]
async fn only_a_live_declaration_makes_a_client_first_party_web() {
    let db = setup_test_db().await;
    let repo = ClientRepository::new(&db);
    let id = ClientId::new(format!("console_{}", Uuid::new_v4().simple()));
    let owner = create_test_user(&db).await;

    declare(&db, &id, &owner, false).await;
    assert!(!repo.is_first_party_web(&id).await.expect("lookup"));
    assert!(!listed(&db, &id).await);

    seed_refresh_token(&db, &id, &owner).await;
    declare(&db, &id, &owner, true).await;
    assert!(repo.is_first_party_web(&id).await.expect("lookup"));
    assert!(listed(&db, &id).await);
    assert_eq!(
        refresh_tokens_of(&db, &id).await,
        0,
        "flipping first_party_web revokes"
    );

    seed_refresh_token(&db, &id, &owner).await;
    declare(&db, &id, &owner, true).await;
    assert_eq!(
        refresh_tokens_of(&db, &id).await,
        1,
        "an unchanged mark keeps grants"
    );

    let pool = db.write_pool();
    let mut conn = pool.acquire().await.expect("conn");
    ClientRepository::release_declared_on(&mut conn, &id)
        .await
        .expect("release");
    drop(conn);
    assert!(
        !repo.is_first_party_web(&id).await.expect("lookup"),
        "a released client is never first_party_web, whatever its column says"
    );
}

#[tokio::test]
async fn a_registered_client_is_never_first_party_web() {
    let db = setup_test_db().await;
    let owner = create_test_user(&db).await;
    let client = systemprompt_test_fixtures::seed_oauth_client(&db, &owner)
        .await
        .expect("register");
    assert!(
        !ClientRepository::new(&db)
            .is_first_party_web(&client.client_id)
            .await
            .expect("lookup")
    );
}
