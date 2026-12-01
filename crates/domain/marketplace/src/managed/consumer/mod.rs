//! Device-authenticated consumer evidence: credentials, installation plans,
//! receipts and session bindings.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod device_credentials;
mod plan;
mod receipts;
mod repository;
mod sessions;

pub use device_credentials::ConsumerDeviceCredentials;
pub use receipts::verify_readback;
pub use sessions::ConsumerSessionBinding;

use systemprompt_models::feedback::EvaluatorClient;
use systemprompt_models::origin::ClientKind;

pub fn host_key(host: EvaluatorClient) -> &'static str {
    ClientKind::from(host).as_str()
}
