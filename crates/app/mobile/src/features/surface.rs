//! What every feature surface is built with: admission, the conversion of
//! a machine's phase and faults, change callbacks and actions run on the
//! library's runtime.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::Arc;

#[cfg(any(feature = "chat", feature = "documents"))]
use systemprompt_client::PhoneResult;
use systemprompt_harness::client::core::{ClientContext, NotAdmitted};

use systemprompt_models::bridge::manifest::PhoneFeature;

use crate::app::{App, Feature, SignedIn, compiled_features};
use crate::error::MobileError;
use crate::features::slice;
use crate::runtime;

pub(crate) fn admitted(
    app: &App,
    feature: Feature,
) -> Result<(Arc<SignedIn>, ClientContext), MobileError> {
    if !compiled_features().contains(&feature) {
        return Err(MobileError::FeatureNotAdmitted { feature });
    }
    let signed_in = app.signed_in()?;
    let context = live(&signed_in.context()?)?.clone();
    context
        .require(phone_feature(feature))
        .map_err(|_not_admitted| MobileError::FeatureNotAdmitted { feature })?;
    Ok((signed_in, context))
}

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

pub(crate) fn not_admitted(refused: NotAdmitted) -> MobileError {
    let NotAdmitted(feature) = refused;
    slice(feature).map_or_else(
        || MobileError::internal(&refused),
        |feature| MobileError::FeatureNotAdmitted { feature },
    )
}

pub(crate) const fn phone_feature(feature: Feature) -> PhoneFeature {
    match feature {
        Feature::Chat => PhoneFeature::Chat,
        Feature::Runs => PhoneFeature::Runs,
        Feature::Approvals => PhoneFeature::Approvals,
        Feature::Inbox => PhoneFeature::Inbox,
        Feature::Documents => PhoneFeature::Documents,
        Feature::Preferences => PhoneFeature::Preferences,
    }
}
