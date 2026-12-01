//! [`ConsumerDeviceCredentials`]: the check of an enrolled device's
//! `sp_device_` credential the gateway verifier reads, provided sealed.
//!
//! A credential no active device holds is `Ok(None)`; a storage failure is a
//! `RepositoryError`, so the verifier answers it as unavailable, not as a
//! refused credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::router::DeviceCredentials;
use systemprompt_models::feedback::receipts::AuthenticatedConsumerDevice;
use systemprompt_traits::RepositoryError;

use crate::managed::{ManagedError, ManagedRepository};

#[derive(Debug, Clone)]
pub struct ConsumerDeviceCredentials {
    repository: ManagedRepository,
}

impl ConsumerDeviceCredentials {
    #[must_use]
    pub const fn new(repository: ManagedRepository) -> Self {
        Self { repository }
    }
}

#[async_trait::async_trait]
impl DeviceCredentials for ConsumerDeviceCredentials {
    async fn verify_device(
        &self,
        credential: &str,
    ) -> Result<Option<AuthenticatedConsumerDevice>, RepositoryError> {
        match self
            .repository
            .authenticate_consumer_device(credential)
            .await
        {
            Ok(device) => Ok(Some(device)),
            Err(ManagedError::Unavailable) => Ok(None),
            Err(ManagedError::Repository(error)) => Err(error),
            Err(other) => Err(RepositoryError::database(other)),
        }
    }
}
