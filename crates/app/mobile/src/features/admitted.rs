//! Admission of a feature slice: a slice's surface is built only when the
//! build compiled it in and the signed-in instance's policy admits it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::core::{ClientContext, NotAdmitted};
use systemprompt_identifiers::PhoneFeatureId;

use crate::app::{App, SignedIn, compiled_features};
use crate::error::MobileError;
use crate::features::live;

pub(crate) fn admitted(
    app: &App,
    key: &str,
) -> Result<(Arc<SignedIn>, ClientContext), MobileError> {
    let feature = PhoneFeatureId::new(key);
    if !compiled_features().contains(&feature) {
        return Err(MobileError::FeatureNotAdmitted { feature });
    }
    let signed_in = app.signed_in()?;
    let context = live(&signed_in.context()?)?.clone();
    if let Err(NotAdmitted(feature)) = context.require(&feature) {
        return Err(MobileError::FeatureNotAdmitted { feature });
    }
    Ok((signed_in, context))
}

pub(crate) fn not_admitted(refused: NotAdmitted) -> MobileError {
    let NotAdmitted(feature) = refused;
    MobileError::FeatureNotAdmitted { feature }
}
