//! Integration tests for OAuth authorization codes and refresh tokens

use crate::{cleanup_test_user, create_test_user, setup_test_db};
use chrono::Utc;
use systemprompt_identifiers::{
    AuthorizationCode, ClientId, RefreshTokenFamilyId, RefreshTokenId, SessionId,
};
use systemprompt_oauth::repository::{
    AuthCodeParams, AuthCodeRedemption, ClientRepository, CreateClientParams, RefreshTokenLineage,
    RefreshTokenParams,
};
use uuid::Uuid;

fn test_code() -> AuthorizationCode {
    AuthorizationCode::new(&format!("code_{}", Uuid::new_v4()))
}

fn test_client_id() -> ClientId {
    ClientId::new(&format!("test_client_{}", Uuid::new_v4()))
}

fn pkce_pair() -> (String, String) {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    let verifier = format!(
        "verifier_{}_{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn test_token_id() -> RefreshTokenId {
    RefreshTokenId::new(&format!("token_{}", Uuid::new_v4()))
}

async fn create_test_client(db: &systemprompt_database::DbPool, client_id: &ClientId) -> ClientId {
    let repo = ClientRepository::new(db);
    let params = CreateClientParams {
        client_id: client_id.clone(),
        owner_user_id: create_test_user(db).await,
        client_secret_hash: Some("test_hash".to_string()),
        registration_token_hash: None,
        client_name: "Test Client".to_string(),
        redirect_uris: vec!["http://localhost:3000/callback".to_string()],
        grant_types: None,
        response_types: None,
        scopes: vec!["openid".to_string()],
        token_endpoint_auth_method: None,
        application_type: "web".to_owned(),
        client_uri: None,
        logo_uri: None,
        contacts: None,
    };
    repo.create(params)
        .await
        .expect("Failed to create test client");
    client_id.clone()
}

async fn cleanup_test_client(db: &systemprompt_database::DbPool, client_id: &ClientId) {
    let repo = ClientRepository::new(db);
    let _ = repo.delete(client_id).await;
}

#[tokio::test]
async fn test_authorization_code_lifecycle() {
    let db = setup_test_db().await;
    let client_id = test_client_id();
    create_test_client(&db, &client_id).await;
    let user_id = create_test_user(&db).await;

    let repo = systemprompt_test_fixtures::oauth_fixture_repository(&db);

    let code = test_code();
    let redirect_uri = "http://localhost:3000/callback";
    let scopes = "openid profile";
    let (verifier, challenge) = pkce_pair();

    let params = AuthCodeParams {
        code: &code,
        client_id: &client_id,
        user_id: &user_id,
        redirect_uri,
        scope: scopes,
        code_challenge: &challenge,
        resource: None,
        authenticated_at: chrono::Utc::now(),
    };
    repo.store_authorization_code(params)
        .await
        .expect("Failed to store authorization code");

    let stored_client_id = repo
        .find_client_id_from_auth_code(&code)
        .await
        .expect("Failed to get client_id from code")
        .expect("Code not found");

    assert_eq!(stored_client_id.as_str(), client_id.as_str());

    let validation = repo
        .validate_authorization_code(AuthCodeRedemption {
            code: &code,
            client_id: &client_id,
            redirect_uri,
            code_verifier: &verifier,
            refresh_token_id: &systemprompt_identifiers::RefreshTokenId::new(format!(
                "rt-{}",
                uuid::Uuid::new_v4()
            )),
        })
        .await
        .expect("Failed to validate authorization code");

    assert_eq!(validation.user_id.as_str(), user_id.as_str());
    assert_eq!(validation.scope, scopes);

    let validation_again = repo
        .validate_authorization_code(AuthCodeRedemption {
            code: &code,
            client_id: &client_id,
            redirect_uri,
            code_verifier: &verifier,
            refresh_token_id: &systemprompt_identifiers::RefreshTokenId::new(format!(
                "rt-{}",
                uuid::Uuid::new_v4()
            )),
        })
        .await;

    let err = validation_again.expect_err("Should not be able to use code twice");
    assert!(
        err.to_string().contains("Invalid authorization code"),
        "Expected 'Invalid authorization code' error, got: {}",
        err
    );

    cleanup_test_client(&db, &client_id).await;
    cleanup_test_user(&db, &user_id).await;
}

#[tokio::test]
async fn test_authorization_code_pkce() {
    let db = setup_test_db().await;
    let client_id = test_client_id();
    create_test_client(&db, &client_id).await;
    let user_id = create_test_user(&db).await;

    let repo = systemprompt_test_fixtures::oauth_fixture_repository(&db);

    let code = test_code();
    let redirect_uri = "http://localhost:3000/callback";

    let (verifier, challenge) = pkce_pair();

    let params = AuthCodeParams {
        code: &code,
        client_id: &client_id,
        user_id: &user_id,
        redirect_uri,
        scope: "openid",
        code_challenge: &challenge,
        resource: None,
        authenticated_at: chrono::Utc::now(),
    };
    repo.store_authorization_code(params)
        .await
        .expect("Failed to store PKCE code");

    let validation = repo
        .validate_authorization_code(AuthCodeRedemption {
            code: &code,
            client_id: &client_id,
            redirect_uri,
            code_verifier: &verifier,
            refresh_token_id: &systemprompt_identifiers::RefreshTokenId::new(format!(
                "rt-{}",
                uuid::Uuid::new_v4()
            )),
        })
        .await
        .expect("Failed to validate PKCE code");

    assert_eq!(validation.user_id.as_str(), user_id.as_str());

    cleanup_test_client(&db, &client_id).await;
    cleanup_test_user(&db, &user_id).await;
}

#[tokio::test]
async fn test_authorization_code_pkce_invalid_verifier() {
    let db = setup_test_db().await;
    let client_id = test_client_id();
    create_test_client(&db, &client_id).await;
    let user_id = create_test_user(&db).await;

    let repo = systemprompt_test_fixtures::oauth_fixture_repository(&db);

    let code = test_code();
    let redirect_uri = "http://localhost:3000/callback";

    let (_verifier, challenge) = pkce_pair();

    let params = AuthCodeParams {
        code: &code,
        client_id: &client_id,
        user_id: &user_id,
        redirect_uri,
        scope: "openid",
        code_challenge: &challenge,
        resource: None,
        authenticated_at: chrono::Utc::now(),
    };
    repo.store_authorization_code(params)
        .await
        .expect("Failed to store PKCE code");

    let invalid_verifier_result = repo
        .validate_authorization_code(AuthCodeRedemption {
            code: &code,
            client_id: &client_id,
            redirect_uri,
            code_verifier: "wrong_verifier",
            refresh_token_id: &systemprompt_identifiers::RefreshTokenId::new(format!(
                "rt-{}",
                uuid::Uuid::new_v4()
            )),
        })
        .await;

    let err = invalid_verifier_result.expect_err("Invalid verifier should fail");
    assert!(
        err.to_string().contains("Invalid authorization code"),
        "Expected 'Invalid authorization code' error, got: {}",
        err
    );

    cleanup_test_client(&db, &client_id).await;
    cleanup_test_user(&db, &user_id).await;
}

#[tokio::test]
async fn test_refresh_token_lifecycle() {
    let db = setup_test_db().await;
    let client_id = test_client_id();
    create_test_client(&db, &client_id).await;
    let user_id = create_test_user(&db).await;

    let repo = systemprompt_test_fixtures::oauth_fixture_repository(&db);

    let token_id = test_token_id();
    let scopes = "openid profile";
    let expires_at = Utc::now().timestamp() + 7 * 24 * 60 * 60;

    let params = RefreshTokenParams {
        token_id: &token_id,
        client_id: &client_id,
        user_id: &user_id,
        scope: scopes,
        expires_at,
        resource: None,
        authenticated_at: chrono::Utc::now(),
        session_started_at: chrono::Utc::now(),
        lineage: RefreshTokenLineage::Family(&RefreshTokenFamilyId::new(format!(
            "fam-{}",
            uuid::Uuid::new_v4()
        ))),
        session_id: &SessionId::generate(),
    };
    repo.store_refresh_token(params)
        .await
        .expect("Failed to store refresh token");

    let consumed = repo
        .consume_refresh_token(&token_id, &client_id)
        .await
        .expect("Failed to consume refresh token");

    assert_eq!(consumed.user_id.as_str(), user_id.as_str());
    assert_eq!(consumed.scope, scopes);

    let replay = repo.consume_refresh_token(&token_id, &client_id).await;

    let err = replay.expect_err("Consumed token should not be consumed again");
    assert!(
        err.to_string().contains("Invalid refresh token"),
        "Expected 'Invalid refresh token' error, got: {}",
        err
    );

    cleanup_test_client(&db, &client_id).await;
    cleanup_test_user(&db, &user_id).await;
}

#[tokio::test]
async fn test_refresh_token_expiration() {
    let db = setup_test_db().await;
    let client_id = test_client_id();
    create_test_client(&db, &client_id).await;
    let user_id = create_test_user(&db).await;

    let repo = systemprompt_test_fixtures::oauth_fixture_repository(&db);

    let token_id = test_token_id();
    let scopes = "openid";
    let expires_at = Utc::now().timestamp() - 1;

    let params = RefreshTokenParams {
        token_id: &token_id,
        client_id: &client_id,
        user_id: &user_id,
        scope: scopes,
        expires_at,
        resource: None,
        authenticated_at: chrono::Utc::now(),
        session_started_at: chrono::Utc::now(),
        lineage: RefreshTokenLineage::Family(&RefreshTokenFamilyId::new(format!(
            "fam-{}",
            uuid::Uuid::new_v4()
        ))),
        session_id: &SessionId::generate(),
    };
    repo.store_refresh_token(params)
        .await
        .expect("Failed to store expired token");

    let validation = repo.consume_refresh_token(&token_id, &client_id).await;

    let err = validation.expect_err("Expired token should not be consumed");
    assert!(
        err.to_string().contains("expired") || err.to_string().contains("Invalid refresh token"),
        "Expected expiration-related error, got: {}",
        err
    );

    cleanup_test_client(&db, &client_id).await;
    cleanup_test_user(&db, &user_id).await;
}

#[tokio::test]
async fn test_refresh_token_revocation() {
    let db = setup_test_db().await;
    let client_id = test_client_id();
    create_test_client(&db, &client_id).await;
    let user_id = create_test_user(&db).await;

    let repo = systemprompt_test_fixtures::oauth_fixture_repository(&db);

    let token_id = test_token_id();
    let scopes = "openid";
    let expires_at = Utc::now().timestamp() + 7 * 24 * 60 * 60;

    let params = RefreshTokenParams {
        token_id: &token_id,
        client_id: &client_id,
        user_id: &user_id,
        scope: scopes,
        expires_at,
        resource: None,
        authenticated_at: chrono::Utc::now(),
        session_started_at: chrono::Utc::now(),
        lineage: RefreshTokenLineage::Family(&RefreshTokenFamilyId::new(format!(
            "fam-{}",
            uuid::Uuid::new_v4()
        ))),
        session_id: &SessionId::generate(),
    };
    repo.store_refresh_token(params)
        .await
        .expect("Failed to store token");

    let revoked = repo
        .revoke_refresh_token(&token_id)
        .await
        .expect("Failed to revoke token");

    assert!(revoked, "Token should have been revoked");

    let validation = repo.consume_refresh_token(&token_id, &client_id).await;

    let err = validation.expect_err("Revoked token should not be consumed");
    assert!(
        err.to_string().contains("Invalid refresh token"),
        "Expected 'Invalid refresh token' error, got: {}",
        err
    );

    cleanup_test_client(&db, &client_id).await;
    cleanup_test_user(&db, &user_id).await;
}
