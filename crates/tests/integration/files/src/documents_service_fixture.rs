use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_events::{EventBroadcasters, EventRouter};
use systemprompt_extension::{BrainSink, BrainSinkError, DynBrainSink, DynNotificationSink};
use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::agents::{AgentAccessPolicy, DocumentActor};
use systemprompt_files::documents::blob_store::BlobStore;
use systemprompt_files::documents::codecs::{CodecRegistry, core_codecs};
use systemprompt_files::documents::model::Media;
use systemprompt_files::documents::models::{RevisionAttribution, RevisionOrigin};
use systemprompt_files::documents::repository::{BlobHolders, DocumentRepositories};
use systemprompt_files::documents::service::{Author, CreateRequest};
use systemprompt_files::documents::templates::{CoreTemplateProvider, TemplateRegistry};
use systemprompt_files::documents::{
    DocumentAccessRepositories, DocumentAccessService, DocumentEvents, DocumentService,
    DocumentServiceParts, SubjectDirectory, SubjectDirectoryError, SubjectMatch,
};
use systemprompt_files::issues::repository::ISSUE_ATTACHMENTS_HOLDER;
use systemprompt_files::uploads::{UploadService, UploadServiceParts};
use systemprompt_governance::authz::{
    AccessControlRepository, AllowAllHook, DbAuditSink, DenyAllHook, GovernanceDecisionRepository,
    RuleType, SharedAuthzHook,
};
use systemprompt_identifiers::{
    DocumentFolderId, DocumentTemplateId, EventOutboxId, TraceId, UserId,
};
use systemprompt_models::auth::{AuthenticatedUser, Permission};
use systemprompt_models::authz::{SubjectAttributeSource, SubjectAttributes, SubjectSourceError};
use systemprompt_models::brain::BrainEvent;
use systemprompt_models::documents::ActorKind;
use systemprompt_provider_contracts::documents::{DocumentTemplateProvider, TemplateParams};
use systemprompt_storage::LocalFileStorage;
use systemprompt_test_fixtures::{fixture_notification_sink, test_db_pool};
use systemprompt_traits::authz::SubjectDimension;
use systemprompt_traits::{BackgroundTasks, FileStorage};
use tempfile::TempDir;
use uuid::Uuid;

pub(crate) struct NoBrain;

#[async_trait]
impl BrainSink for NoBrain {
    fn is_available(&self) -> bool {
        false
    }

    async fn emit(
        &self,
        _conn: &mut sqlx::PgConnection,
        _event: &BrainEvent,
    ) -> Result<EventOutboxId, BrainSinkError> {
        Err(BrainSinkError::Unavailable)
    }
}

fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

pub(crate) const GROUP: RuleType = RuleType::extension_static("group");

pub(crate) struct GroupSource {
    dimensions: Vec<SubjectDimension>,
    groups: HashMap<UserId, Vec<String>>,
    known: Option<Vec<String>>,
}

impl GroupSource {
    pub(crate) fn new(groups: &[(&UserId, &str)]) -> Self {
        let mut by_user: HashMap<UserId, Vec<String>> = HashMap::new();
        for (user, group) in groups {
            by_user
                .entry((*user).clone())
                .or_default()
                .push((*group).to_owned());
        }
        Self {
            dimensions: vec![SubjectDimension {
                rule_type: GROUP,
                label: "Group",
                precedence: 150,
            }],
            groups: by_user,
            known: None,
        }
    }

    pub(crate) fn enumerable(mut self, known: &[&str]) -> Self {
        self.known = Some(known.iter().map(|value| (*value).to_owned()).collect());
        self
    }
}

#[async_trait]
impl SubjectAttributeSource for GroupSource {
    fn dimensions(&self) -> &[SubjectDimension] {
        &self.dimensions
    }

    async fn values_for(
        &self,
        user: &UserId,
        _dimension: &SubjectDimension,
    ) -> Result<Vec<String>, SubjectSourceError> {
        Ok(self.groups.get(user).cloned().unwrap_or_default())
    }

    async fn resolve_all(&self, user: &UserId) -> Result<SubjectAttributes, SubjectSourceError> {
        Ok(
            [(GROUP, self.groups.get(user).cloned().unwrap_or_default())]
                .into_iter()
                .collect(),
        )
    }

    async fn known_values(
        &self,
        _dimension: &SubjectDimension,
    ) -> Result<Option<Vec<String>>, SubjectSourceError> {
        Ok(self.known.clone())
    }
}

#[derive(Default)]
pub(crate) struct RoleDirectory {
    roles: HashMap<String, Vec<UserId>>,
    users: Vec<(UserId, String)>,
    members_fail: bool,
}

impl RoleDirectory {
    pub(crate) fn with_role(mut self, role: &str, members: &[&UserId]) -> Self {
        self.roles.insert(
            role.to_owned(),
            members.iter().map(|user| (*user).clone()).collect(),
        );
        self
    }

    pub(crate) const fn failing_members(mut self) -> Self {
        self.members_fail = true;
        self
    }

    pub(crate) fn with_user(mut self, user: &UserId, display: &str) -> Self {
        self.users.push((user.clone(), display.to_owned()));
        self
    }
}

#[async_trait]
impl SubjectDirectory for RoleDirectory {
    async fn roles_of(&self, user: &UserId) -> Result<Option<Vec<String>>, SubjectDirectoryError> {
        Ok(Some(
            self.roles
                .iter()
                .filter(|(_, members)| members.contains(user))
                .map(|(role, _)| role.clone())
                .collect(),
        ))
    }

    async fn roles_of_many(
        &self,
        users: &[UserId],
    ) -> Result<Vec<Option<Vec<String>>>, SubjectDirectoryError> {
        let mut found = Vec::with_capacity(users.len());
        for user in users {
            found.push(self.roles_of(user).await?);
        }
        Ok(found)
    }

    async fn members(
        &self,
        kind: &str,
        value: &str,
        limit: usize,
    ) -> Result<Vec<UserId>, SubjectDirectoryError> {
        if self.members_fail {
            return Err(SubjectDirectoryError(Box::new(std::io::Error::other(
                "subject directory unavailable",
            ))));
        }
        Ok(match kind {
            "user" => vec![UserId::new(value)],
            "role" => self
                .roles
                .get(value)
                .map(|members| members.iter().take(limit).cloned().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        })
    }

    async fn search_users(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SubjectMatch>, SubjectDirectoryError> {
        let words: Vec<String> = query.split_whitespace().take(4).map(fold).collect();
        Ok(self
            .users
            .iter()
            .filter(|(user, display)| {
                let text = fold(&format!("{display} {user}"));
                let starts: Vec<&str> = text.split([' ', '.', '-', '_', '@']).collect();
                words
                    .iter()
                    .all(|word| starts.iter().any(|start| start.starts_with(word.as_str())))
            })
            .take(limit)
            .map(|(user, display)| SubjectMatch {
                value: user.as_str().to_owned(),
                display: display.clone(),
                detail: None,
            })
            .collect())
    }

    async fn find_people(
        &self,
        users: &[UserId],
    ) -> Result<Vec<SubjectMatch>, SubjectDirectoryError> {
        Ok(users
            .iter()
            .filter_map(|user| {
                self.users
                    .iter()
                    .find(|(known, _)| known == user)
                    .map(|(known, display)| SubjectMatch {
                        value: known.as_str().to_owned(),
                        display: display.clone(),
                        detail: None,
                    })
            })
            .collect())
    }

    async fn roles(&self) -> Result<Vec<String>, SubjectDirectoryError> {
        let mut roles: Vec<String> = self.roles.keys().cloned().collect();
        roles.sort();
        Ok(roles)
    }
}

pub(crate) struct Harness {
    pub(crate) service: DocumentService,
    pub(crate) uploads: Arc<UploadService>,
    pub(crate) access: Arc<DocumentAccessService>,
    pub(crate) repos: Arc<DocumentRepositories>,
    pub(crate) access_entities: Arc<AccessControlRepository>,
    pub(crate) refusals: Arc<DbAuditSink>,
    pub(crate) db: DbPool,
    pub(crate) storage: Arc<TempDir>,
    pub(crate) broadcasters: Arc<EventBroadcasters>,
}

pub(crate) fn allow() -> SharedAuthzHook {
    Arc::new(AllowAllHook::null())
}

pub(crate) fn deny() -> SharedAuthzHook {
    Arc::new(DenyAllHook::null())
}

pub(crate) async fn harness(hook: SharedAuthzHook, subjects: GroupSource) -> Harness {
    let storage = Arc::new(TempDir::new().expect("tempdir"));
    harness_on(hook, subjects, storage).await
}

pub(crate) async fn harness_on(
    hook: SharedAuthzHook,
    subjects: GroupSource,
    storage: Arc<TempDir>,
) -> Harness {
    harness_with(hook, subjects, storage, RoleDirectory::default()).await
}

pub(crate) async fn harness_with(
    hook: SharedAuthzHook,
    subjects: GroupSource,
    storage: Arc<TempDir>,
    directory: RoleDirectory,
) -> Harness {
    harness_configured(
        hook,
        subjects,
        storage,
        directory,
        DocumentsConfig::default(),
    )
    .await
}

pub(crate) async fn harness_configured(
    hook: SharedAuthzHook,
    subjects: GroupSource,
    storage: Arc<TempDir>,
    directory: RoleDirectory,
    config: DocumentsConfig,
) -> Harness {
    let db = test_db_pool().await;
    harness_on_db(db, hook, subjects, storage, directory, config)
}

pub(crate) fn harness_on_db(
    db: DbPool,
    hook: SharedAuthzHook,
    subjects: GroupSource,
    storage: Arc<TempDir>,
    directory: RoleDirectory,
    config: DocumentsConfig,
) -> Harness {
    harness_with_policy(db, (hook, subjects, directory), storage, config, None)
}

pub(crate) fn harness_with_policy(
    db: DbPool,
    (hook, subjects, directory): (SharedAuthzHook, GroupSource, RoleDirectory),
    storage: Arc<TempDir>,
    config: DocumentsConfig,
    policy: Option<Arc<dyn AgentAccessPolicy>>,
) -> Harness {
    let brain: DynBrainSink = Arc::new(NoBrain);
    harness_wired(
        db,
        (hook, subjects, directory),
        storage,
        config,
        (policy, brain, None),
    )
}

pub(crate) fn core_blob_holders() -> Arc<BlobHolders> {
    Arc::new(BlobHolders::new(vec![ISSUE_ATTACHMENTS_HOLDER]))
}

pub(crate) fn harness_wired(
    db: DbPool,
    (hook, subjects, directory): (SharedAuthzHook, GroupSource, RoleDirectory),
    storage: Arc<TempDir>,
    config: DocumentsConfig,
    (policy, brain, notifications): (
        Option<Arc<dyn AgentAccessPolicy>>,
        DynBrainSink,
        Option<DynNotificationSink>,
    ),
) -> Harness {
    let repos = Arc::new(DocumentRepositories::new(&db, core_blob_holders()));
    let access_entities = Arc::new(AccessControlRepository::new(&db));
    let refusals = Arc::new(DbAuditSink::new(GovernanceDecisionRepository::from_pool(
        db.write_pool(),
    )));
    let access = DocumentAccessService::new(
        DocumentAccessRepositories {
            grants: Arc::clone(&repos.grants),
            folders: Arc::clone(&repos.folders),
            documents: Arc::clone(&repos.documents),
            access_entities: Arc::clone(&access_entities),
            refusals: Arc::clone(&refusals),
        },
        hook,
        Arc::new(subjects),
        Arc::new(directory),
    )
    .with_unscoped_actor(DocumentActor::Human);
    let access = Arc::new(match policy {
        Some(policy) => access.with_agent_policy(policy),
        None => access,
    });
    let file_storage: Arc<dyn FileStorage> =
        Arc::new(LocalFileStorage::new(storage.path().to_path_buf()));
    let blobs = Arc::new(BlobStore::new(
        Arc::clone(&file_storage),
        repos.blobs.clone(),
    ));
    let uploads = Arc::new(UploadService::new(UploadServiceParts {
        storage: file_storage,
        uploads: Arc::clone(&repos.uploads),
        blobs: Arc::clone(&blobs),
        max_upload_bytes: config.max_upload_bytes,
        limits: config.uploads,
        tasks: BackgroundTasks::new(),
    }));
    let broadcasters = Arc::new(EventBroadcasters::new());
    let events = Arc::new(DocumentEvents::new(Arc::new(EventRouter::local_only(
        Arc::clone(&broadcasters),
    ))));
    let service = DocumentService::new(DocumentServiceParts {
        repos: Arc::clone(&repos),
        blobs,
        codecs: Arc::new(CodecRegistry::from_codecs(core_codecs())),
        templates: Arc::new(TemplateRegistry::with_core_blanks(
            [Arc::new(CoreTemplateProvider) as Arc<dyn DocumentTemplateProvider>],
            Vec::new(),
        )),
        access: Arc::clone(&access),
        events,
        notifications: notifications.unwrap_or_else(|| fixture_notification_sink(&db)),
        brain,
        config,
        tasks: BackgroundTasks::new(),
    });
    service.attach_uploads(&uploads);
    Harness {
        service,
        uploads,
        access,
        repos,
        access_entities,
        refusals,
        db,
        storage,
        broadcasters,
    }
}

pub(crate) fn unique(prefix: &str) -> String {
    format!("{prefix}-{}", Uuid::new_v4().simple())
}

pub(crate) fn person(prefix: &str) -> AuthenticatedUser {
    let id = unique(prefix);
    AuthenticatedUser::new(
        UserId::new(id.clone()),
        id.clone(),
        format!("{id}@example.test"),
        vec![Permission::User],
    )
}

pub(crate) fn trace() -> TraceId {
    TraceId::generate()
}

pub(crate) fn api_author() -> Author {
    Author {
        actor_kind: ActorKind::User,
        origin: RevisionOrigin::Api,
        attribution: RevisionAttribution::default(),
    }
}

pub(crate) fn create(template: &str, folder: Option<&DocumentFolderId>) -> CreateRequest {
    CreateRequest {
        template_id: DocumentTemplateId::new(template),
        folder: folder.cloned(),
        name: unique("doc"),
        params: TemplateParams::default(),
        ops: Vec::new(),
        author: api_author(),
        message: None,
        content: None,
        media: Media::new(),
    }
}
