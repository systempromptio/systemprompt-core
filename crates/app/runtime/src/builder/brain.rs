//! Composition of the [`BrainHandle`] from the context's handles.
//!
//! The brain sink exists before the document store, which emits through
//! it, so [`BrainCore`] is built first and only when the profile enables
//! the brain; a disabled brain composes nothing and the store keeps the
//! unavailable sink. Recall's extension seams take the built context, so,
//! as for notifications, the builder assembles the handle twice from one
//! core: with the core audience resolver alone, then with the discovered
//! audience resolvers, retrievers, rerankers and injection policies ahead
//! of it. Both the service and recall admit a caller-named project through
//! one [`ProjectAdmission`] over the folder membership and the named
//! membership read from the context's subject providers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use systemprompt_brain::membership::ProjectAdmission;
use systemprompt_brain::outcomes::OutcomeService;
use systemprompt_brain::recall::{
    BrainRecallService, BrainRecallStore, DeclaredSource, PlaneDeclaredSource,
};
use systemprompt_brain::service::BrainService;
use systemprompt_brain::{BrainRepositories, OutboxBrainSink};
use systemprompt_database::DbPool;
use systemprompt_events::services::durable::{DurableOutbox, OutboxConsumer};
use systemprompt_extension::ExtensionContext;
use systemprompt_extension::brain::{
    DynBrainSink, FactRecallSource, FactRetriever, ImportanceModel, InjectionPolicy, OutcomeSignal,
    Reranker, SourceAccess, discover_brain_importance_models, discover_brain_injection_policies,
    discover_brain_outcome_signals, discover_brain_rerankers, discover_brain_retrievers,
};
use systemprompt_extension::notifications::{
    DynNotificationSink, NotificationAudienceResolver, discover_notification_audiences,
};
use systemprompt_governance::authz::SubjectProviderSet;
use systemprompt_identifiers::InstanceId;
use systemprompt_manifest::profile::BrainProfile;
use systemprompt_users::UserRepository;

use crate::brain::{
    BrainHandle, BrainHandleParts, DocumentSourceAccess, DocumentSourceContent,
    FolderProjectMembership, NamedProjectMembership,
};
use crate::documents::{BrainUnavailableSink, DocumentsRuntime};
use crate::notifications::UserRoleAudienceResolver;

/// The context handles a [`BrainCore`] is built from.
#[derive(Clone, Copy)]
pub struct BrainInputs<'a> {
    pub database: &'a DbPool,
    pub instance_id: &'a InstanceId,
    pub listener_pool: &'a PgPool,
    pub notifications: &'a DynNotificationSink,
    pub profile: &'a BrainProfile,
}

impl fmt::Debug for BrainInputs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrainInputs")
            .field("enabled", &self.profile.enabled)
            .finish_non_exhaustive()
    }
}

/// The extension seams recall composes ahead of the core audience resolver,
/// and the subject providers a named project's membership is read from (an
/// empty set admits nobody to a named project).
#[derive(Default)]
pub struct RecallSeams {
    pub audiences: Vec<Arc<dyn NotificationAudienceResolver>>,
    pub retrievers: Vec<Arc<dyn FactRetriever>>,
    pub rerankers: Vec<Arc<dyn Reranker>>,
    pub injection: Vec<Arc<dyn InjectionPolicy>>,
    pub importance: Vec<Arc<dyn ImportanceModel>>,
    pub outcome_signals: Vec<Arc<dyn OutcomeSignal>>,
    pub subject_providers: SubjectProviderSet,
}

impl fmt::Debug for RecallSeams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecallSeams")
            .field("audiences", &self.audiences.len())
            .field("retrievers", &self.retrievers.len())
            .field("rerankers", &self.rerankers.len())
            .field("injection", &self.injection.len())
            .field("importance", &self.importance.len())
            .field("outcome_signals", &self.outcome_signals.len())
            .finish_non_exhaustive()
    }
}

impl RecallSeams {
    #[must_use]
    pub fn discover(ctx: &dyn ExtensionContext, subject_providers: SubjectProviderSet) -> Self {
        Self {
            subject_providers,
            audiences: discover_notification_audiences()
                .into_iter()
                .map(|registration| (registration.factory)(ctx))
                .collect(),
            retrievers: discover_brain_retrievers()
                .iter()
                .map(|registration| (registration.factory)(ctx))
                .collect(),
            rerankers: discover_brain_rerankers()
                .iter()
                .map(|registration| (registration.factory)(ctx))
                .collect(),
            injection: discover_brain_injection_policies()
                .iter()
                .map(|registration| (registration.factory)(ctx))
                .collect(),
            importance: discover_brain_importance_models()
                .iter()
                .map(|registration| (registration.factory)(ctx))
                .collect(),
            outcome_signals: discover_brain_outcome_signals()
                .iter()
                .map(|registration| (registration.factory)(ctx))
                .collect(),
        }
    }
}

/// The brain's context-independent parts, built once per context.
pub struct BrainCore {
    repos: Arc<BrainRepositories>,
    sink: DynBrainSink,
    declared: Arc<dyn DeclaredSource>,
    users: Arc<UserRepository>,
    outbox: Arc<OutboxConsumer>,
    listener_pool: PgPool,
    notifications: DynNotificationSink,
    profile: Arc<BrainProfile>,
}

impl fmt::Debug for BrainCore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrainCore").finish_non_exhaustive()
    }
}

impl BrainCore {
    #[must_use]
    pub fn new(inputs: &BrainInputs<'_>) -> Option<Self> {
        if !inputs.profile.enabled {
            return None;
        }
        let write_pool = inputs.database.write_pool().as_ref().clone();
        let repos = BrainRepositories::new(inputs.database);
        let outbox = DurableOutbox::new(
            write_pool.clone(),
            systemprompt_events::process_origin(inputs.instance_id),
        );
        let sink: DynBrainSink = Arc::new(OutboxBrainSink::new(Arc::new(outbox)));
        let profile = Arc::new(inputs.profile.clone());
        let declared: Arc<dyn DeclaredSource> = Arc::new(PlaneDeclaredSource::new(repos.clone()));
        Some(Self {
            repos: Arc::new(repos),
            sink,
            declared,
            users: Arc::new(UserRepository::new(inputs.database)),
            outbox: Arc::new(OutboxConsumer::new(write_pool)),
            listener_pool: inputs.listener_pool.clone(),
            notifications: Arc::clone(inputs.notifications),
            profile,
        })
    }

    #[must_use]
    pub fn sink(&self) -> DynBrainSink {
        Arc::clone(&self.sink)
    }

    #[must_use]
    pub fn assemble(&self, documents: &DocumentsRuntime, seams: RecallSeams) -> Arc<BrainHandle> {
        let RecallSeams {
            mut audiences,
            retrievers,
            rerankers,
            injection,
            importance,
            outcome_signals,
            subject_providers,
        } = seams;
        audiences.push(Arc::new(UserRoleAudienceResolver::new(Arc::clone(
            &self.users,
        ))));
        let store = BrainRecallStore::new((*self.repos).clone(), self.profile.recall.stale);
        let source_access: Arc<dyn SourceAccess> = Arc::new(DocumentSourceAccess::new(
            Arc::clone(documents.access()),
            Arc::clone(documents.repositories()),
        ));
        let projects = ProjectAdmission::new(
            Some(Arc::new(FolderProjectMembership::new(
                Arc::clone(documents.access()),
                Arc::clone(documents.repositories()),
            ))),
            Some(Arc::new(NamedProjectMembership::new(
                subject_providers,
                Duration::from_millis(self.profile.consumer.source_timeout_ms),
            ))),
            Duration::from_millis(self.profile.consumer.source_timeout_ms),
        );
        let service = BrainService::builder(
            (*self.repos).clone(),
            Arc::clone(&self.sink),
            Arc::clone(&self.profile),
        )
        .notifications(Arc::clone(&self.notifications))
        .declared(Arc::clone(&self.declared))
        .source_access(Arc::clone(&source_access))
        .audiences(audiences.clone())
        .projects(projects.clone())
        .build();
        let store = Arc::new(store);
        let source: Arc<dyn FactRecallSource> = Arc::<BrainRecallStore>::clone(&store);
        let recall = BrainRecallService::builder(
            source,
            store,
            source_access,
            Arc::clone(&self.declared),
            Arc::clone(&self.profile),
        )
        .retrievers(retrievers)
        .rerankers(rerankers)
        .injection_policies(injection)
        .audiences(audiences)
        .projects(projects)
        .importance(importance)
        .outcomes(OutcomeService::new(
            Arc::clone(&self.repos.recalls),
            Arc::clone(&self.repos.outcomes),
            outcome_signals,
        ))
        .build();
        let source_content = DocumentSourceContent::new(
            Arc::clone(documents.service()),
            Arc::clone(documents.repositories()),
        );
        Arc::new(BrainHandle::new(BrainHandleParts {
            repos: Arc::clone(&self.repos),
            service: Arc::new(service),
            recall: Arc::new(recall),
            sink: Arc::clone(&self.sink),
            notifications: Arc::clone(&self.notifications),
            source_content: Arc::new(source_content),
            outbox: Arc::clone(&self.outbox),
            listener_pool: self.listener_pool.clone(),
            profile: Arc::clone(&self.profile),
        }))
    }
}

#[must_use]
pub fn brain_sink(core: Option<&BrainCore>) -> DynBrainSink {
    match core {
        Some(core) => core.sink(),
        None => Arc::new(BrainUnavailableSink),
    }
}
