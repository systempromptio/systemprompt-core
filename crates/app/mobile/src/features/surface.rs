//! What every feature surface is built with: admission, the conversion of
//! a machine's phase and faults, change callbacks and actions run on the
//! library's runtime.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::Arc;

#[cfg(feature = "chat")]
use systemprompt_harness::client::core::Fault;
use systemprompt_harness::client::core::{ClientContext, NotAdmitted, StateCell};

use systemprompt_models::bridge::manifest::PhoneFeature;

use crate::app::{App, Feature, SignedIn, compiled_features};
#[cfg(feature = "chat")]
use crate::error::Limit;
use crate::error::MobileError;
use crate::features::slice;
#[cfg(feature = "chat")]
use crate::features::state::status_of;
use crate::features::watch::FeatureWatch;
use crate::runtime;

pub(crate) fn admitted(
    app: &App,
    feature: Feature,
) -> Result<(Arc<SignedIn>, ClientContext), MobileError> {
    if !compiled_features().contains(&feature) {
        return Err(MobileError::FeatureNotAdmitted { feature });
    }
    let signed_in = app.signed_in()?;
    let context = signed_in
        .context()
        .map_err(|_unsynced| MobileError::FeatureNotAdmitted { feature })?;
    context
        .require(phone_feature(feature))
        .map_err(|_not_admitted| MobileError::FeatureNotAdmitted { feature })?;
    Ok((signed_in, context))
}

pub(crate) fn not_admitted(refused: NotAdmitted) -> MobileError {
    let NotAdmitted(feature) = refused;
    slice(feature).map_or_else(
        || MobileError::internal(&refused),
        |feature| MobileError::FeatureNotAdmitted { feature },
    )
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

pub(crate) async fn watch<S, T>(
    cell: StateCell<S>,
    snapshot: fn(&S) -> T,
    deliver: impl Fn(T) + Send + Sync + 'static,
) -> Result<Arc<FeatureWatch>, MobileError>
where
    S: Clone + PartialEq + Send + Sync + 'static,
    T: 'static,
{
    runtime::run(async move {
        let subscription = cell.on_change(move |state| deliver(snapshot(state)));
        Ok(FeatureWatch::hold(subscription))
    })
    .await
}

#[cfg(feature = "chat")]
pub(crate) fn refusal(fault: &Fault) -> MobileError {
    match fault {
        Fault::CredentialRefused => MobileError::NotSignedIn,
        Fault::Forbidden { .. } => MobileError::Forbidden,
        Fault::NotFound { .. } => MobileError::NotFound,
        Fault::Limit(limit) => MobileError::LimitRefused {
            limit: Limit::from(limit.clone()),
        },
        Fault::BelowMinimumVersion => MobileError::VersionTooOld,
        Fault::Network(_) => MobileError::Network,
        Fault::Protocol(failure) => status_of(failure).map_or_else(
            || MobileError::internal(failure),
            |status| MobileError::Refused { status },
        ),
    }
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
