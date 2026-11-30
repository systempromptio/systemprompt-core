//! Validation of the limits, scope bindings and issued purpose requested for
//! an API key.
//!
//! An administrator may bind a caller purpose only from a closed set of
//! families, `farm:<id>` and `workflow:<id>:write`, the callers that may
//! spend a service account's credential. Any other purpose names a
//! capability (a document upload or download link) that a long-lived key
//! must not carry, so [`validate_issued_purpose`] refuses it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::attribution::ScopeBinding;

use crate::error::{Result, UserError};
use crate::models::ApiKeyLimits;

const MAX_ISSUED_PURPOSE_BYTES: usize = 256;

pub fn validate_issued_purpose(purpose: &str) -> Result<()> {
    if purpose.len() > MAX_ISSUED_PURPOSE_BYTES {
        return Err(UserError::Validation(format!(
            "purpose must be at most {MAX_ISSUED_PURPOSE_BYTES} bytes"
        )));
    }
    if purpose.chars().any(char::is_control) {
        return Err(UserError::Validation(
            "purpose must not contain control characters".into(),
        ));
    }
    if is_issuable_family(purpose) {
        Ok(())
    } else {
        Err(UserError::Validation(
            "purpose must be farm:<id> or workflow:<id>:write".into(),
        ))
    }
}

fn is_issuable_family(purpose: &str) -> bool {
    if let Some(rest) = purpose.strip_prefix("workflow:") {
        return rest
            .strip_suffix(":write")
            .is_some_and(|definition| !definition.is_empty());
    }
    purpose
        .strip_prefix("farm:")
        .is_some_and(|farm| !farm.is_empty())
}

pub(super) fn validate_limits(limits: &ApiKeyLimits) -> Result<()> {
    if limits
        .model_allowlist
        .as_ref()
        .is_some_and(|models| models.is_empty() || models.iter().any(|m| m.trim().is_empty()))
    {
        return Err(UserError::Validation(
            "model_allowlist must name at least one model, or be omitted".into(),
        ));
    }
    if limits.budget_microdollars.is_some_and(|b| b < 0)
        || limits.max_requests.is_some_and(|m| m < 0)
    {
        return Err(UserError::Validation(
            "budget_microdollars and max_requests must not be negative".into(),
        ));
    }
    let ceiling = limits.budget_microdollars.is_some() || limits.max_requests.is_some();
    if ceiling && limits.request_window_seconds.is_none_or(|w| w <= 0) {
        return Err(UserError::Validation(
            "budget_microdollars and max_requests need a positive request_window_seconds".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate_scopes(scopes: &[ScopeBinding]) -> Result<()> {
    for (index, scope) in scopes.iter().enumerate() {
        if scope.value.trim().is_empty() {
            return Err(UserError::Validation(format!(
                "scope {} must bind a non-empty value",
                scope.dimension
            )));
        }
        if scopes[..index]
            .iter()
            .any(|s| s.dimension == scope.dimension)
        {
            return Err(UserError::Validation(format!(
                "scope {} is bound more than once",
                scope.dimension
            )));
        }
    }
    Ok(())
}
