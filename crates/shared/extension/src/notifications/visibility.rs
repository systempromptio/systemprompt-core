//! [`VisibilitySlot`]: the core resource-visibility seams, one per subject
//! kind, that decide whether a reader may see what a notice is about.
//!
//! A core member contributes the visibility of the subject kinds it owns with
//! `c.slot::<VisibilitySlot>().seam(kinds, factory)`; the method stores the
//! declared kinds and the factory and runs nothing. The notifications member
//! opens the slot before its own slot, whose build reads the built
//! [`VisibilitySeams`], so no seam is named by its owner or its kind outside
//! the member that contributes it.
//!
//! Exactly one seam answers for a subject kind, and only a core member
//! contributes one. The composition refuses an install's entry and a kind two
//! entries declare before any member's code runs; the build refuses both
//! again before any factory runs, and refuses a seam whose `kinds` are not
//! the kinds it declared. [`VisibilitySeams::joined`] adds, after the core
//! seams, the seams an install contributes to the notifications slot for its
//! own kinds and refuses one that names a kind another seam answers. It reads
//! each seam's `kinds` once, and the joined seam answers those kinds for
//! good, so a seam whose `kinds` change later is never routed a kind it did
//! not report at the join. A kind no seam names has none, so the pipeline
//! withholds it; a disabled owner leaves its kinds without a seam, never
//! with a default.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_identifiers::{ExtensionId, UserId};
use systemprompt_models::notifications::SubjectRef;

use super::{ResourceVisibility, Visibility, VisibilityError};
use crate::contribute::{
    Factory, Resolved, Slot, SlotEntry, SlotError, SlotOrder, StandingTag, build_factories,
};

const SLOT: &str = "visibility";

type DynVisibility = Arc<dyn ResourceVisibility>;

/// The core resource-visibility contribution point the notifications slot
/// reads.
#[derive(Debug, Clone, Copy)]
pub struct VisibilitySlot;

/// One member's declared visibility seams, stored until the slot is built.
#[derive(Default)]
pub struct VisibilitySlotBuilder {
    kinds: Vec<&'static [&'static str]>,
    factories: Vec<Box<dyn Factory<DynVisibility>>>,
}

impl VisibilitySlotBuilder {
    pub fn seam<F: Factory<DynVisibility>>(
        &mut self,
        kinds: &'static [&'static str],
        f: F,
    ) -> &mut Self {
        self.kinds.push(kinds);
        self.factories.push(Box::new(f));
        self
    }

    pub fn kinds(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.kinds.iter().flat_map(|kinds| kinds.iter().copied())
    }
}

/// Every built core visibility seam with the member that contributed it, in
/// composition order.
#[derive(Clone, Default)]
pub struct VisibilitySeams {
    seams: Vec<(ExtensionId, DynVisibility)>,
}

impl VisibilitySeams {
    pub fn joined(
        &self,
        contributed: Vec<(ExtensionId, DynVisibility)>,
    ) -> Result<Vec<DynVisibility>, SlotError> {
        let mut answered = KindOwners::default();
        let mut joined = Vec::with_capacity(contributed.len() + self.seams.len());
        for (owner, seam) in self.seams.iter().cloned().chain(contributed) {
            let kinds = seam.kinds();
            answered.claim(kinds, &owner)?;
            let captured: DynVisibility = Arc::new(Captured { kinds, seam });
            joined.push(captured);
        }
        Ok(joined)
    }

    pub fn kinds(&self) -> impl Iterator<Item = (&ExtensionId, &'static str)> + '_ {
        self.seams
            .iter()
            .flat_map(|(owner, seam)| seam.kinds().iter().map(move |kind| (owner, *kind)))
    }
}

struct Captured {
    kinds: &'static [&'static str],
    seam: DynVisibility,
}

#[async_trait::async_trait]
impl ResourceVisibility for Captured {
    fn kinds(&self) -> &'static [&'static str] {
        self.kinds
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        self.seam.visible(subject, reader).await
    }

    async fn visible_many(
        &self,
        subject: &SubjectRef,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        self.seam.visible_many(subject, readers).await
    }
}

#[derive(Default)]
struct KindOwners(Vec<(&'static str, ExtensionId)>);

impl KindOwners {
    fn claim(
        &mut self,
        kinds: &'static [&'static str],
        owner: &ExtensionId,
    ) -> Result<(), SlotError> {
        for &kind in kinds {
            if let Some((_, first)) = self.0.iter().find(|(answered, _)| *answered == kind) {
                return Err(SlotError::SharedVisibilityKind {
                    kind,
                    first: first.clone(),
                    second: owner.clone(),
                });
            }
            self.0.push((kind, owner.clone()));
        }
        Ok(())
    }
}

fn declares_exactly(declared: &[&str], built: &[&str]) -> bool {
    declared.len() == built.len() && declared.iter().all(|kind| built.contains(kind))
}

impl Slot for VisibilitySlot {
    type Builder = VisibilitySlotBuilder;
    type Built = VisibilitySeams;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<SlotEntry<Self::Builder>>,
        r: &Resolved<'_>,
    ) -> Result<Self::Built, SlotError> {
        let mut answered = KindOwners::default();
        for entry in &entries {
            if entry.standing() != StandingTag::Core {
                return Err(SlotError::InstallVisibility {
                    owner: entry.owner.clone(),
                });
            }
            for kinds in entry.builder.kinds.iter().copied() {
                answered.claim(kinds, &entry.owner)?;
            }
        }
        let mut seams = Vec::new();
        for entry in entries {
            let built = build_factories(SLOT, &entry.scope(), &entry.builder.factories, r)?;
            for (declared, seam) in entry.builder.kinds.iter().copied().zip(built) {
                if !declares_exactly(declared, seam.kinds()) {
                    return Err(SlotError::UndeclaredVisibilityKinds {
                        owner: entry.owner,
                        declared,
                    });
                }
                seams.push((entry.owner.clone(), seam));
            }
        }
        Ok(VisibilitySeams { seams })
    }
}

impl fmt::Debug for VisibilitySlotBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VisibilitySlotBuilder")
            .field("kinds", &self.kinds)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for VisibilitySeams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.kinds()).finish()
    }
}
