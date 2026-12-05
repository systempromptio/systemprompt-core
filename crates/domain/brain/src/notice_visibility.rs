//! [`FactNoticeVisibility`]: who may see a notice about a brain fact, and
//! the cell that lets the notifications slot read it before the brain exists.
//!
//! A notice whose subject is a `brain_fact` reaches a reader only when the
//! reader, acting as themselves, may see that fact through the brain's read
//! visibility (`BrainService::visible_to_readers`). An id that does not parse
//! and a fact that does not exist answer hidden; a failed check answers an
//! error, so the notifications pipeline withholds the notice rather than
//! closing it.
//!
//! The brain is built by its slot, and the notifications slot that collects
//! this visibility may build first, so the member declares
//! [`BrainHandleCell`] as a late cell: the kernel seeds its read half before
//! any member provides and binds it to the built `Arc<BrainHandleSlot>` once
//! the composition has resolved. The core seam the member provides holds
//! that read half and resolves the brain on every check. Once the cell is
//! bound with no brain handle (the profile disables the brain) every notice
//! about a fact is hidden; while the cell is not yet bound the check answers
//! an error, so no notice is closed before the brain could answer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::{LateCell, ResourceVisibility, Visibility, VisibilityError};
use systemprompt_identifiers::{BrainFactId, UserId};
use systemprompt_models::notifications::SubjectRef;
use systemprompt_models::{AlreadyBound, LateBound};

use crate::handle::BrainHandleSlot;
use crate::service::{BrainService, FACT_SUBJECT};

const FACT_KINDS: &[&str] = &[FACT_SUBJECT];

#[derive(Debug, thiserror::Error)]
#[error("the brain handle cell is not bound yet")]
struct CellUnbound;

fn check_failed(source: impl std::error::Error + Send + Sync + 'static) -> VisibilityError {
    VisibilityError::Other {
        kind: FACT_SUBJECT.to_owned(),
        source: Box::new(source),
    }
}

/// The visibility of notices about brain facts over one brain service.
#[derive(Debug, Clone)]
pub struct FactNoticeVisibility {
    service: Arc<BrainService>,
}

impl FactNoticeVisibility {
    #[must_use]
    pub const fn new(service: Arc<BrainService>) -> Self {
        Self { service }
    }
}

#[async_trait]
impl ResourceVisibility for FactNoticeVisibility {
    fn kinds(&self) -> &'static [&'static str] {
        FACT_KINDS
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        let mut verdicts = self
            .visible_many(subject, std::slice::from_ref(reader))
            .await?;
        Ok(verdicts.pop().unwrap_or(Visibility::Hidden))
    }

    async fn visible_many(
        &self,
        subject: &SubjectRef,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        let hidden = || vec![Visibility::Hidden; readers.len()];
        let Ok(id) = BrainFactId::try_new(subject.id.as_str()) else {
            return Ok(hidden());
        };
        match self.service.visible_to_readers(&id, readers).await {
            Ok(verdicts) => Ok(verdicts
                .into_iter()
                .map(|seen| {
                    if seen {
                        Visibility::Visible {
                            excerpt_allowed: true,
                        }
                    } else {
                        Visibility::Hidden
                    }
                })
                .collect()),
            Err(error) => {
                tracing::warn!(
                    fact_id = %id,
                    error = %error,
                    "Brain fact notice visibility check failed; the notice is withheld"
                );
                Err(check_failed(error))
            },
        }
    }
}

/// The read half of the late cell over the built brain handle slot; see the
/// module docs.
#[derive(Clone)]
pub struct BrainHandleCell(LateBound<BrainHandleSlot>);

/// The bind half of [`BrainHandleCell`], held by the kernel alone.
pub struct BrainHandleCellBinder(LateBound<BrainHandleSlot>);

/// What a [`BrainHandleCell`] holds: not yet bound, bound with the brain
/// disabled, or bound to the built brain.
#[derive(Debug, Clone)]
pub enum BrainCellState {
    Unbound,
    Disabled,
    Built(Arc<BrainService>),
}

impl BrainHandleCell {
    #[must_use]
    pub fn state(&self) -> BrainCellState {
        match self.0.get() {
            None => BrainCellState::Unbound,
            Some(slot) => slot.get().map_or(BrainCellState::Disabled, |handle| {
                BrainCellState::Built(Arc::clone(handle.service()))
            }),
        }
    }
}

impl LateCell for BrainHandleCell {
    type Value = BrainHandleSlot;
    type Binder = BrainHandleCellBinder;

    fn unbound() -> (Self, Self::Binder) {
        let cell = LateBound::default();
        (Self(cell.clone()), BrainHandleCellBinder(cell))
    }

    fn bind(binder: Self::Binder, value: Arc<Self::Value>) -> Result<(), AlreadyBound> {
        binder.0.bind(value)
    }
}

impl std::fmt::Debug for BrainHandleCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrainHandleCell")
            .field("bound", &self.0.is_bound())
            .finish()
    }
}

impl std::fmt::Debug for BrainHandleCellBinder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrainHandleCellBinder")
            .field("bound", &self.0.is_bound())
            .finish()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct BoundFactVisibility(pub(crate) BrainHandleCell);

#[async_trait]
impl ResourceVisibility for BoundFactVisibility {
    fn kinds(&self) -> &'static [&'static str] {
        FACT_KINDS
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        let mut verdicts = self
            .visible_many(subject, std::slice::from_ref(reader))
            .await?;
        Ok(verdicts.pop().unwrap_or(Visibility::Hidden))
    }

    async fn visible_many(
        &self,
        subject: &SubjectRef,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        match self.0.state() {
            BrainCellState::Built(service) => {
                FactNoticeVisibility::new(service)
                    .visible_many(subject, readers)
                    .await
            },
            BrainCellState::Disabled => Ok(vec![Visibility::Hidden; readers.len()]),
            BrainCellState::Unbound => Err(check_failed(CellUnbound)),
        }
    }
}
