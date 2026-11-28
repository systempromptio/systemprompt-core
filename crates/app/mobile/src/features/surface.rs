//! What every feature surface is built with: admission, the conversion of
//! a machine's phase and faults, change callbacks and actions run on the
//! library's runtime.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use systemprompt_client::ProtocolFailure;
use systemprompt_harness::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

use crate::app::{App, Feature, SignedIn};
use crate::error::{Limit, MobileError};
use crate::features::state::{FeatureFault, FeaturePhase};
use crate::features::watch::FeatureWatch;
use crate::features::{compiled, phone_feature, slice};
use crate::runtime;

pub(crate) fn admitted(
    app: &App,
    feature: Feature,
) -> Result<(Arc<SignedIn>, ClientContext), MobileError> {
    if !compiled(feature) {
        return Err(MobileError::FeatureNotAdmitted { feature });
    }
    let signed_in = app.signed_in()?;
    let context = signed_in.context()?;
    context
        .require(phone_feature(feature))
        .map_err(not_admitted)?;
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
        Ok(Arc::new(FeatureWatch {
            subscription: Mutex::new(Some(subscription)),
        }))
    })
    .await
}

pub(crate) fn fault(fault: &Fault) -> FeatureFault {
    match fault {
        Fault::CredentialRefused => FeatureFault::CredentialRefused,
        Fault::Forbidden { error_key } => FeatureFault::Forbidden {
            error_key: error_key.clone(),
        },
        Fault::NotFound { error_key } => FeatureFault::NotFound {
            error_key: error_key.clone(),
        },
        Fault::Limit(limit) => FeatureFault::Limit {
            limit: Limit::from(limit.clone()),
        },
        Fault::BelowMinimumVersion => FeatureFault::BelowMinimumVersion,
        Fault::Network(failure) => FeatureFault::Network { failure: *failure },
        Fault::Protocol(failure) => FeatureFault::Protocol {
            status: status_of(failure),
        },
    }
}

pub(crate) fn phase(phase: &Phase) -> FeaturePhase {
    match phase {
        Phase::Loading => FeaturePhase::Loading,
        Phase::Empty => FeaturePhase::Empty,
        Phase::Content => FeaturePhase::Content,
        Phase::Stale { since } => FeaturePhase::Stale {
            since: SystemTime::from(*since),
        },
        Phase::Waiting => FeaturePhase::Waiting,
        Phase::Error(failure) => FeaturePhase::Error {
            fault: fault(failure),
        },
    }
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

const fn status_of(failure: &ProtocolFailure) -> Option<u16> {
    match failure {
        ProtocolFailure::UnexpectedStatus(refusal) => Some(refusal.status),
        _ => None,
    }
}
