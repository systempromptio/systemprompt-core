//! Brain models: the organisational memory's events, facts, declarations
//! and recall values.
//!
//! Producers append a [`BrainEvent`] to the outbox for the
//! [`BRAIN_CONSUMER`]; the consumer wraps it in a [`BrainEnvelope`], and
//! extractors turn it into [`FactCandidate`]s that become stored
//! [`BrainFact`]s with append-only [`FactRevision`]s. A fact's statement is
//! rendered from its kind's template by [`render_statement`]; its
//! [`identity_hash`] keys revisions of the same fact. Kinds, topics,
//! interests, filters, importance, retrieval and workflow profiles are
//! declared in YAML ([`declarations`]) and checked by [`validate`]; the
//! [`PipelineVersionInputs`] digest names the config a fact was built
//! under. The read side ranks [`ScoredFact`]s into an [`InjectionPlan`]
//! and audits it as a [`RecallAudit`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod candidate;
pub mod client;
pub mod declarations;
pub mod enter;
pub mod envelope;
pub mod event;
pub mod extraction;
pub mod fact;
pub mod graph_views;
pub mod kind_decl;
pub mod outcome;
pub mod payload;
pub mod proposal;
pub mod proposal_body;
pub mod recall;
pub mod recall_query;
pub mod replay;
pub mod revision;
pub mod scope;
pub mod source;
pub mod statement;
pub mod status;
pub mod subject;
pub mod subscription;
pub mod topic_subscribers;
pub mod usage_views;
pub mod version;
pub mod views;

pub use candidate::{FactCandidate, FactCandidateBuilder};
pub use declarations::{
    ActorFilter, BaseImportance, BrainDeclError, BrainDocs, FillOrder, FilterDecl, FiltersDoc,
    Granularity, ImportanceConfig, InContextImportance, InterestDecl, InterestDelivery,
    InterestMatch, MAX_LINKS_DEPTH, MAX_SUBJECT_LIMIT, ModelHint, QuorumUnit, Recency,
    RetrievalDoc, SearchMatch, SynonymsDoc, SynonymsError, TierWeights, TopicDecl, TopicsDoc,
    UsageWeights, WorkflowProfileDecl, validate,
};
pub use enter::{EnteredFact, EnteredStatus};
pub use envelope::{BrainEnvelope, Pathway, PathwayWeight};
pub use event::{
    BRAIN_ACTOR, BRAIN_CONSUMER, BRAIN_EVENT_VERSION, BrainEvent, BrainEventKind,
    BrainEventKindError,
};
pub use extraction::{
    BRAIN_CONSOLIDATE_PURPOSE, BRAIN_EXTRACT_PURPOSE, BrainModelRequest, BrainModelResponse,
    BrainPrompt, ExtractionInput, ExtractionOutput, ExtractionRecord, SourceNode, SourceText,
    StrictJsonSchema,
};
pub use fact::BrainFact;
pub use kind_decl::{ExtractorDecl, FieldDecl, FieldType, KindDecl, Materiality, SUBJECT_FIELD};
pub use outcome::{BrainOutcome, CITED_IN_RESPONSE, OutcomeObservation, USER_CORRECTED_FACT};
pub use payload::{
    CommentAnchorRef, CommentReopened, CommentResolved, RevisionLanded, SessionTurnClosed,
};
pub use proposal::{BrainProposal, ProposalDraft, ProposalKind, ProposalStatus};
pub use proposal_body::{
    BLOAT_ANALYSIS, BloatAction, BloatDiff, COVERAGE_ANALYSIS, CoverageAction, CoverageNote,
    ProposalBody, ProposalBodyError, RELEVANCE_ANALYSIS, RelevanceDiff, StoredBody,
    WeightAdjustment,
};
pub use recall::{
    FactRef, FollowUp, InjectionPlan, RecallAudit, RecallCtx, RecallQuery, RecallRerank,
    RerankedFact, RetrievalTier, ScoredFact, StoredBlock, TierRank, WithheldFact, WithheldReason,
};
pub use replay::{
    ChangeCounts, ChangeDelta, CountDelta, OverlayEffect, ProposalReplayReport, ReplayChange,
    ReplayKey, ReplayReport, WeightEffect,
};
pub use revision::{FactRevision, RevisionChange, ScopeMove};
pub use scope::{FactScope, ScopeLevel, UnknownScopeLevel};
pub use source::{
    DOCUMENT_SUBJECT_KIND, EXTERNAL_SUBJECT_PREFIX, FactSource, SourceClass, SourceSpan,
};
pub use statement::{
    StatementError, identity_hash, placeholders, render_statement, statement_hash,
};
pub use status::{FactStatus, UnknownFactStatus};
pub use subject::{MAX_SUBJECT_ID_LEN, MAX_SUBJECT_KIND_LEN, SubjectKey, SubjectKeyError};
pub use subscription::{
    AudienceKind, AudienceView, Subscriber, SubscriberKind, Subscription, SubscriptionChange,
    SubscriptionOrigin, SubscriptionParseError, SubscriptionState, SubscriptionWrite,
    SubscriptionsView, TopicState, TopicSubscriptionView,
};
pub use topic_subscribers::{TopicSubscriberKind, TopicSubscriberView, TopicSubscribersView};
pub use version::{BRAIN_CODE_VERSION, PipelineVersionInputs};
