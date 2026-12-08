//! The model-generation poll the engine runs for its lifetime: every two
//! seconds it asks the live engine to check whether the model list moved.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Weak;
use std::time::Duration;

use systemprompt_traits::CancellationToken;

use crate::run::inner::Inner;

const GENERATION_POLL: Duration = Duration::from_secs(2);

pub(crate) async fn poll_generation(engine: Weak<Inner>, cancel: CancellationToken) {
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            () = tokio::time::sleep(GENERATION_POLL) => {}
        }
        let Some(inner) = engine.upgrade() else { break };
        inner.check_generation().await;
    }
}
