//! The session-classifier contribution point.
//!
//! A member contributes a [`SessionClassifier`] with
//! `c.slot::<SessionClassifierSlot>().classifier(factory)`; the builder only
//! stores. The kernel builds every contributed classifier against the
//! member-scoped resolution, in composition order, and inserts
//! [`SessionClassifiers`], each classifier paired with the member that
//! contributed it. The users member's `session_classifiers` job runs them
//! and stamps each verdict through `SessionRepository::mark_behavioral_bot`
//! as `<member>:<slug>`: the namespace is the contributing member's id,
//! never one a classifier names, so a member cannot write another's reason
//! or one of core's. Two classifiers one member names alike are refused.
//! The job hands each classifier the [`SessionCandidates`] it reads its
//! candidates through, so no classifier reads `user_sessions` itself.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod candidates;

pub use candidates::{CandidateWindow, SessionCandidate, SessionCandidates};

use std::collections::HashSet;
use std::error::Error as StdError;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::{
    Factory, Resolved, Slot, SlotEntry, SlotError, SlotOrder, build_factories,
};
use systemprompt_identifiers::{ExtensionId, SessionId};
use systemprompt_models::analytics::BotReasonSlug;
use systemprompt_traits::JobContext;

const CLASSIFIER_SLOT: &str = "users.session_classifiers";

/// One session a classifier judged a bot: the member's reason slug and the
/// score (1 to 100) it adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionBotVerdict {
    pub session_id: SessionId,
    pub reason: BotReasonSlug,
    pub score: i32,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionClassifierError {
    #[error("session classifier could not judge its candidates")]
    Unavailable(#[source] Box<dyn StdError + Send + Sync>),
}

/// A member's behavioural-bot judgement over sessions. `#[async_trait]`
/// keeps the trait `dyn`-compatible: classifiers are contributed as
/// `Arc<dyn SessionClassifier>`.
#[async_trait]
pub trait SessionClassifier: Send + Sync {
    fn name(&self) -> &'static str;

    async fn classify(
        &self,
        ctx: &JobContext,
        candidates: &SessionCandidates,
    ) -> Result<Vec<SessionBotVerdict>, SessionClassifierError>;
}

/// The session-classifier contribution point the users member owns.
#[derive(Debug, Clone, Copy)]
pub struct SessionClassifierSlot;

/// One member's classifiers, stored until the slot is built.
#[derive(Default)]
pub struct SessionClassifierSlotBuilder {
    classifiers: Vec<Box<dyn Factory<Arc<dyn SessionClassifier>>>>,
}

impl SessionClassifierSlotBuilder {
    pub fn classifier<F: Factory<Arc<dyn SessionClassifier>>>(&mut self, f: F) -> &mut Self {
        self.classifiers.push(Box::new(f));
        self
    }
}

impl fmt::Debug for SessionClassifierSlotBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionClassifierSlotBuilder")
            .field("classifiers", &self.classifiers.len())
            .finish()
    }
}

/// A built classifier and the member whose namespace its reasons take.
#[derive(Clone)]
pub struct ContributedClassifier {
    pub owner: ExtensionId,
    pub classifier: Arc<dyn SessionClassifier>,
}

impl fmt::Debug for ContributedClassifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContributedClassifier")
            .field("owner", &self.owner)
            .field("classifier", &self.classifier.name())
            .finish()
    }
}

/// Every contributed classifier, in composition order.
#[derive(Debug, Clone, Default)]
pub struct SessionClassifiers(Vec<ContributedClassifier>);

impl SessionClassifiers {
    pub fn new(classifiers: Vec<ContributedClassifier>) -> Result<Self, SlotError> {
        let mut seen = HashSet::new();
        for entry in &classifiers {
            let id = format!("{}:{}", entry.owner, entry.classifier.name());
            if !seen.insert(id.clone()) {
                return Err(SlotError::DuplicateId {
                    slot: CLASSIFIER_SLOT,
                    id,
                });
            }
        }
        Ok(Self(classifiers))
    }

    pub fn iter(&self) -> impl Iterator<Item = &ContributedClassifier> {
        self.0.iter()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Slot for SessionClassifierSlot {
    type Builder = SessionClassifierSlotBuilder;
    type Built = SessionClassifiers;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<SlotEntry<Self::Builder>>,
        r: &Resolved<'_>,
    ) -> Result<Self::Built, SlotError> {
        let mut classifiers = Vec::new();
        for entry in entries {
            let built = build_factories(
                CLASSIFIER_SLOT,
                &entry.scope(),
                &entry.builder.classifiers,
                r,
            )?;
            classifiers.extend(built.into_iter().map(|classifier| ContributedClassifier {
                owner: entry.owner.clone(),
                classifier,
            }));
        }
        SessionClassifiers::new(classifiers)
    }
}
