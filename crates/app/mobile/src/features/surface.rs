//! What every surface is built with: the live context check and actions
//! run on the library's runtime.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;

#[cfg(any(feature = "chat", feature = "documents"))]
use systemprompt_client::PhoneResult;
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

#[cfg(any(feature = "chat", feature = "documents"))]
pub(crate) async fn call<T, F, Fut>(context: ClientContext, work: F) -> Result<T, MobileError>
where
    T: Send + 'static,
    F: FnOnce(ClientContext) -> Fut + Send + 'static,
    Fut: Future<Output = PhoneResult<T>> + Send,
{
    live(&context)?;
    runtime::run(async move {
        let reporter = context.clone();
        work(context).await.map_err(|error| MobileError::Faulted {
            fault: crate::features::fault(&reporter.fault(&error)),
        })
    })
    .await
}

pub(crate) fn live(context: &ClientContext) -> Result<&ClientContext, MobileError> {
    if context.is_revoked() {
        return Err(MobileError::NotSignedIn);
    }
    Ok(context)
}
