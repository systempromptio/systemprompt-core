//! Where a run starts: the executors members contribute, keyed by kind.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value};
use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::RunExecutorKind;

use super::error::DeviceSlotError;
use super::resolved::DeviceResolved;
use super::slot::{DeviceSlot, DeviceSlotEntry, SlotOrder, keyed};

/// A run to start: the context it runs in, the prompt, and the executor's
/// own parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    pub context: ContextId,
    pub prompt: String,
    // JSON: parameters the executor defines for itself.
    pub parameters: Map<String, Value>,
}

/// A started run: its context and the executor that runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHandle {
    pub context: ContextId,
    pub executor: RunExecutorKind,
}

/// Why an executor did not start a run.
#[derive(Debug, thiserror::Error)]
pub enum RunExecutorError {
    #[error("executor {kind} refused the run")]
    Refused { kind: RunExecutorKind },
    #[error("executor {kind} failed to start the run")]
    Failed {
        kind: RunExecutorKind,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

/// Starts runs of one kind.
///
/// Held as `dyn RunExecutor` in [`RunExecutors`], which is why the trait uses
/// `async_trait`.
#[async_trait]
pub trait RunExecutor: Send + Sync {
    fn kind(&self) -> &RunExecutorKind;

    async fn start(&self, request: RunRequest) -> Result<RunHandle, RunExecutorError>;
}

/// The executors the admitted members contributed, one per kind.
#[derive(Default)]
pub struct RunExecutors(BTreeMap<RunExecutorKind, Arc<dyn RunExecutor>>);

impl RunExecutors {
    #[must_use]
    pub fn get(&self, kind: &RunExecutorKind) -> Option<&Arc<dyn RunExecutor>> {
        self.0.get(kind)
    }

    pub fn kinds(&self) -> impl Iterator<Item = &RunExecutorKind> {
        self.0.keys()
    }
}

impl std::fmt::Debug for RunExecutors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()
    }
}

/// A member's executors.
#[derive(Default)]
pub struct RunExecutorsBuilder(Vec<(RunExecutorKind, Arc<dyn RunExecutor>)>);

impl RunExecutorsBuilder {
    pub fn executor(&mut self, kind: RunExecutorKind, executor: Arc<dyn RunExecutor>) -> &mut Self {
        self.0.push((kind, executor));
        self
    }
}

impl std::fmt::Debug for RunExecutorsBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(kind, _)| kind))
            .finish()
    }
}

/// The run executors slot: a kind contributed twice is refused.
#[derive(Debug, Clone, Copy)]
pub struct RunExecutorsSlot;

impl DeviceSlot for RunExecutorsSlot {
    type Builder = RunExecutorsBuilder;
    type Built = RunExecutors;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        _r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError> {
        let items = entries.into_iter().flat_map(|entry| {
            let owner = entry.owner;
            entry
                .builder
                .0
                .into_iter()
                .map(move |(kind, executor)| (owner.clone(), kind, executor))
        });
        let map = keyed("run executor", items)?;
        Ok(RunExecutors(
            map.into_iter()
                .map(|(kind, (_, executor))| (kind, executor))
                .collect(),
        ))
    }
}
