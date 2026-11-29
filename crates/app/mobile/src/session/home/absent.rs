//! Home in a build with no home machine: the admitted features only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::core::{ClientContext, StateCell};

use crate::error::MobileError;
use crate::features::{self, FeaturePhase, FeatureWatch};
use crate::runtime;
use crate::session::home::{HomeListener, HomeSnapshot};

/// Home for one signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Home {
    cell: StateCell<HomeSnapshot>,
}

impl Home {
    pub(crate) fn open(context: &ClientContext) -> Arc<Self> {
        let admission = context.admission();
        Arc::new(Self {
            cell: StateCell::new(HomeSnapshot {
                phase: FeaturePhase::Empty,
                admitted: features::built(admission.features()),
                disabled: features::built(admission.disabled()),
            }),
        })
    }
}

#[uniffi::export]
impl Home {
    #[must_use]
    pub fn state(&self) -> HomeSnapshot {
        self.cell.get()
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn HomeListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.cell.clone(), Clone::clone, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        runtime::run(async { Ok(()) }).await
    }
}
