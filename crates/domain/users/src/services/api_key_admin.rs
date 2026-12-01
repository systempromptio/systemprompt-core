//! API-key issuance on an administrator's request.
//!
//! [`ApiKeyService::issue_for_admin`] and [`ApiKeyService::ensure_for_admin`]
//! record the issuer on the key and admit a caller purpose only when the
//! operator's [`IssuablePurposes`] lists it, the target is a service account
//! and the issuer is known. The refusal comes before anything is written.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;
use systemprompt_models::auth::IssuablePurposes;

use super::api_key_service::{ApiKeyService, EnsuredApiKey, IssueApiKeyParams};
use crate::error::{Result, UserError};
use crate::models::NewApiKey;

/// An administrator's part of an issuance request: who asks, the caller
/// purpose they ask for, and the purposes the operator lets them bind.
#[derive(Debug, Clone, Copy)]
pub struct AdminIssuance<'a> {
    pub issued_by: Option<&'a UserId>,
    pub purpose: Option<&'a str>,
    pub issuable: &'a IssuablePurposes,
}

impl ApiKeyService {
    pub async fn issue_for_admin(
        &self,
        params: IssueApiKeyParams<'_>,
        admin: AdminIssuance<'_>,
    ) -> Result<NewApiKey> {
        let params = self.admitted(params, admin).await?;
        self.issue_recording(params, admin.issued_by).await
    }

    pub async fn ensure_for_admin(
        &self,
        params: IssueApiKeyParams<'_>,
        admin: AdminIssuance<'_>,
        renew_before: chrono::TimeDelta,
    ) -> Result<EnsuredApiKey> {
        let params = self.admitted(params, admin).await?;
        self.ensure_recording(params, admin.issued_by, renew_before)
            .await
    }

    async fn admitted<'a>(
        &self,
        params: IssueApiKeyParams<'a>,
        admin: AdminIssuance<'a>,
    ) -> Result<IssueApiKeyParams<'a>> {
        let Some(purpose) = admin.purpose else {
            return Ok(IssueApiKeyParams {
                purpose: None,
                ..params
            });
        };
        if !admin.issuable.admits(purpose) {
            return Err(UserError::Validation(
                "purpose is not one security.api_keys.issuable_purposes lists".into(),
            ));
        }
        if admin.issued_by.is_none() {
            return Err(UserError::Validation(
                "a key bound to a purpose records its issuer, and none is known".into(),
            ));
        }
        let target = self
            .repository
            .find_by_id(params.user_id)
            .await?
            .ok_or_else(|| UserError::NotFound(params.user_id.clone()))?;
        if !target.is_service_account() {
            return Err(UserError::Validation(
                "a purpose can only be bound to a service account's key".into(),
            ));
        }
        Ok(IssueApiKeyParams {
            purpose: Some(purpose),
            ..params
        })
    }
}
