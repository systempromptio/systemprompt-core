//! `UserProvider` implementation over `UserService`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::str::FromStr;

use async_trait::async_trait;
use chrono::Utc;
use systemprompt_identifiers::{ApiKeyId, UserId};
use systemprompt_traits::auth::{
    AuthProviderError, AuthResult, AuthUser, FederatedIdentityClaims, FederatedResolution,
    LinkPolicy, RoleProvider, UserProvider,
};

use super::UserService;
use crate::error::UserError;
use crate::models::{User, UserRole};
use crate::services::api_key_service::{extract_prefix, presents_device_key};

impl From<User> for AuthUser {
    fn from(user: User) -> Self {
        let is_active = user.is_active();
        let is_service_account = user.is_service_account();
        Self {
            id: user.id,
            name: user.name,
            email: user.email,
            roles: user.roles,
            is_active,
            is_service_account,
        }
    }
}

#[async_trait]
impl UserProvider for UserService {
    async fn find_by_id(&self, id: &UserId) -> AuthResult<Option<AuthUser>> {
        self.find_by_id(id)
            .await
            .map(|opt| opt.map(AuthUser::from))
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn device_key_stands(&self, key: &ApiKeyId) -> AuthResult<bool> {
        let issued_after = self.api_key_lifetime.issued_after(Utc::now());
        self.repository
            .is_device_key_active(key, issued_after)
            .await
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn device_key_presented(&self, key: &ApiKeyId, presented: &str) -> AuthResult<bool> {
        let Some(prefix) = extract_prefix(presented) else {
            return Ok(false);
        };
        let record = self
            .repository
            .find_active_api_key_by_prefix(&prefix)
            .await
            .map_err(|e| AuthProviderError::Internal(e.into()))?;
        let now = Utc::now();
        Ok(record.is_some_and(|record| {
            presents_device_key(&record, key, presented, now)
                && self.api_key_lifetime.admits(record.created_at, now)
        }))
    }

    async fn find_by_email(&self, email: &str) -> AuthResult<Option<AuthUser>> {
        Self::find_by_email(self, email)
            .await
            .map(|opt| opt.map(AuthUser::from))
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn find_by_name(&self, name: &str) -> AuthResult<Option<AuthUser>> {
        Self::find_by_name(self, name)
            .await
            .map(|opt| opt.map(AuthUser::from))
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn create_user(
        &self,
        name: &str,
        email: &str,
        full_name: Option<&str>,
    ) -> AuthResult<AuthUser> {
        Self::create(self, name, email, full_name, full_name)
            .await
            .map(AuthUser::from)
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn create_anonymous(&self, fingerprint: &str) -> AuthResult<AuthUser> {
        Self::create_anonymous(self, fingerprint)
            .await
            .map(AuthUser::from)
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn assign_roles(&self, user_id: &UserId, roles: &[String]) -> AuthResult<()> {
        Self::assign_roles(self, user_id, roles)
            .await
            .map(|_| ())
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn resolve_federated(
        &self,
        issuer: &str,
        external_sub: &str,
        claims: &FederatedIdentityClaims,
        policy: &LinkPolicy,
    ) -> AuthResult<FederatedResolution> {
        match Self::resolve_federated(self, issuer, external_sub, claims, policy).await {
            Ok((user, link)) => Ok(FederatedResolution {
                user_id: user.id,
                link,
            }),
            Err(UserError::FederatedRefused(refusal)) => Err(AuthProviderError::from(refusal)),
            Err(e) => Err(AuthProviderError::Internal(e.into())),
        }
    }

    async fn promote_anonymous(&self, source: &UserId, target: &UserId) -> AuthResult<u64> {
        Self::promote_anonymous(self, source, target)
            .await
            .map(|result| result.total_rows)
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }
}

impl RoleProvider for UserService {
    async fn get_roles(&self, user_id: &UserId) -> AuthResult<Vec<String>> {
        match Self::find_by_id(self, user_id).await {
            Ok(Some(user)) => Ok(user.roles),
            Ok(None) => Err(AuthProviderError::UserNotFound),
            Err(e) => Err(AuthProviderError::Internal(e.into())),
        }
    }

    async fn assign_role(&self, user_id: &UserId, role: &str) -> AuthResult<()> {
        let user = match Self::find_by_id(self, user_id).await {
            Ok(Some(u)) => u,
            Ok(None) => return Err(AuthProviderError::UserNotFound),
            Err(e) => return Err(AuthProviderError::Internal(e.into())),
        };

        let mut roles = user.roles;
        let role_str = role.to_owned();
        if !roles.contains(&role_str) {
            roles.push(role_str);
        }

        Self::assign_roles(self, user_id, &roles)
            .await
            .map(|_| ())
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn revoke_role(&self, user_id: &UserId, role: &str) -> AuthResult<()> {
        let user = match Self::find_by_id(self, user_id).await {
            Ok(Some(u)) => u,
            Ok(None) => return Err(AuthProviderError::UserNotFound),
            Err(e) => return Err(AuthProviderError::Internal(e.into())),
        };

        let roles: Vec<String> = user.roles.into_iter().filter(|r| r != role).collect();

        Self::assign_roles(self, user_id, &roles)
            .await
            .map(|_| ())
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }

    async fn list_users_by_role(&self, role: &str) -> AuthResult<Vec<AuthUser>> {
        let Ok(user_role) = UserRole::from_str(role) else {
            return Ok(vec![]);
        };

        Self::list_by_role(self, user_role)
            .await
            .map(|users| users.into_iter().map(AuthUser::from).collect())
            .map_err(|e| AuthProviderError::Internal(e.into()))
    }
}
