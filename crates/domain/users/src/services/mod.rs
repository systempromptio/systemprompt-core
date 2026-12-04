//! Service layer for the users domain.
//!
//! Wraps the repositories behind cohesive services: [`UserService`] for
//! account lifecycle and sessions, [`UserAdminService`] for promote/demote
//! workflows, [`ApiKeyService`] for API-key issuance (an administrator's
//! through [`AdminIssuance`]), and [`DeviceCertService`]
//! for device-certificate enrollment. [`UserService`] itself implements the
//! cross-crate `UserProvider` trait (see `user::provider`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod admin_service;
mod api_key_admin;
mod api_key_lifetime;
mod api_key_service;
mod api_key_validation;
mod device_cert_service;
mod sso_events;
mod user;

pub use crate::repository::UpdateUserParams;
pub use admin_service::{DemoteResult, PromoteResult, UserAdminService};
pub use api_key_admin::AdminIssuance;
pub use api_key_lifetime::ApiKeyLifetime;
pub use api_key_service::{API_KEY_PREFIX, ApiKeyService, EnsuredApiKey, IssueApiKeyParams};
pub use device_cert_service::{
    DEVICE_FINGERPRINT_FOREIGN_USER, DeviceCertService,
    EnrollParams as EnrollDeviceCertServiceParams,
};
pub use sso_events::{OUTCOME_REFUSED, OUTCOME_SUCCESS, PostgresAuthEventSink};
pub use user::UserService;
