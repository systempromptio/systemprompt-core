//! Home in a build with no home machine: the admitted features only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::core::{ClientContext, StateCell};

use crate::app::{ClientPhase, Subscription, admitted};
use crate::error::MobileError;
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
                phase: ClientPhase::Empty,
                admitted: admitted(&admission.features()),
                disabled: admitted(&admission.disabled()),
                active_runs: None,
                pending_approvals: None,
                agents: None,
                unread: None,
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

    pub fn watch(&self, listener: Arc<dyn HomeListener>) -> Arc<Subscription> {
        Subscription::hold(
            self.cell
                .on_change(move |state| listener.changed(state.clone())),
        )
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        runtime::run(async { Ok(()) }).await
    }
}
