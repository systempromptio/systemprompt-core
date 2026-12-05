//! The device binding of a refresh that descends from a device link.
//!
//! Such a refresh token names the device key the link issued. It is rotated
//! only while that key stands: once the key is revoked or expired, the whole
//! family is revoked and the refresh refused. It is also rotated only for a
//! caller that presents that key's secret beside it (the `device_pat` form
//! field), so a refresh token taken off the device is refused on its own. A
//! refused presentation consumes nothing, leaves the family standing and
//! answers exactly what an unknown refresh token answers; the reason is logged
//! only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ApiKeyId, RefreshTokenId};

use super::TokenIssuanceOrchestrator;
use crate::{IssuanceError, IssuanceResult};

impl TokenIssuanceOrchestrator<'_> {
    pub(super) async fn require_device_link(
        &self,
        device_key: &ApiKeyId,
        refresh_token: &RefreshTokenId,
    ) -> IssuanceResult<()> {
        let stands = self
            .state
            .user_provider()
            .device_key_stands(device_key)
            .await
            .map_err(|error| IssuanceError::server("Device link lookup failed", error))?;
        if stands {
            return Ok(());
        }
        let revoked = self
            .repo()
            .revoke_refresh_token_family_of(refresh_token)
            .await?;
        tracing::info!(
            device_key_id = %device_key,
            revoked,
            "Refresh refused: the device link the session was issued with no longer stands"
        );
        Err(IssuanceError::InvalidRefreshToken {
            reason: "The device link this session was issued with was revoked".to_owned(),
        })
    }

    pub(super) async fn require_device_possession(
        &self,
        device_key: &ApiKeyId,
        presented: Option<&str>,
    ) -> IssuanceResult<()> {
        let held = match presented.filter(|secret| !secret.is_empty()) {
            Some(secret) => self
                .state
                .user_provider()
                .device_key_presented(device_key, secret)
                .await
                .map_err(|error| IssuanceError::server("Device key lookup failed", error))?,
            None => false,
        };
        if held {
            return Ok(());
        }
        tracing::warn!(
            event = "device_bound_refresh_without_key",
            device_key_id = %device_key,
            presented = presented.is_some(),
            "Refresh refused: the device key this session is bound to was not presented"
        );
        Err(IssuanceError::InvalidRefreshToken {
            reason: "Invalid refresh token".to_owned(),
        })
    }
}
