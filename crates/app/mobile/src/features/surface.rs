//! What every surface is built with: the live context check and actions
//! run on the library's runtime.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;

use systemprompt_harness::client::core::ClientContext;

use crate::error::MobileError;
use crate::runtime;

pub(crate) async fn perform<F>(work: F) -> Result<(), MobileError>
where
    F: Future<Output = ()> + Send + 'static,
{
    runtime::run(async move {
        work.await;
        Ok(())
    })
    .await
}

pub(crate) fn live(context: &ClientContext) -> Result<&ClientContext, MobileError> {
    if context.is_revoked() {
        return Err(MobileError::NotSignedIn);
    }
    Ok(context)
}
