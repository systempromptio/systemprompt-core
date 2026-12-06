use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_brain::membership::{PROJECT_DIMENSION, ProjectAdmission};
use systemprompt_extension::brain::{
    BrainExtractError, BrainModelClient, BrainModelError, EventFilter, FactExtractor,
    FilterVerdict, ProjectMembership, ProjectMembershipError, SourceAccess, SourceAccessError,
    SourceContent, SourceContentError, SourceVerdict,
};
use systemprompt_extension::{LateCell, StandingTag};
use systemprompt_governance::authz::{
    RuleType, SharedSubjectAttributeProvider, SubjectAttributeError, SubjectAttributeProvider,
    SubjectDimension, SubjectProviderEntry, SubjectProviderSet, SubjectSourceCell,
};
use systemprompt_identifiers::{AiRequestId, ExtensionId, FactKindId, UserId};
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{
    BrainEnvelope, BrainModelRequest, BrainModelResponse, ExtractionInput, ExtractionOutput,
    ExtractionRecord, ExtractorDecl, FactCandidate, FactSource, KindDecl, SourceText, SubjectKey,
};
use systemprompt_models::notifications::SubjectRef;

pub(crate) const PARSER: &str = "test.parser";
pub(crate) const MODEL_TOKENS_IN: u32 = 40;
pub(crate) const MODEL_TOKENS_OUT: u32 = 10;

#[derive(Default)]
pub(crate) struct FakeModelClient {
    script: Mutex<VecDeque<Option<serde_json::Value>>>,
    calls: AtomicUsize,
    ai_request_id: Mutex<Option<AiRequestId>>,
}

impl FakeModelClient {
    pub(crate) fn push(&self, facts: serde_json::Value) {
        self.script.lock().expect("lock").push_back(Some(facts));
    }

    /// Scripts the next call to fail as unavailable, a transient failure.
    pub(crate) fn push_unavailable(&self) {
        self.script.lock().expect("lock").push_back(None);
    }

    pub(crate) fn with_request_id(&self, id: AiRequestId) {
        *self.ai_request_id.lock().expect("lock") = Some(id);
    }

    pub(crate) fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl BrainModelClient for FakeModelClient {
    async fn complete(
        &self,
        _request: BrainModelRequest,
    ) -> Result<BrainModelResponse, BrainModelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let facts = self
            .script
            .lock()
            .expect("lock")
            .pop_front()
            .unwrap_or_else(|| Some(serde_json::json!([])))
            .ok_or(BrainModelError::Unavailable)?;
        Ok(BrainModelResponse {
            model: "fake-model".to_owned(),
            text: String::new(),
            structured: Some(serde_json::json!({ "facts": facts })),
            input_tokens: MODEL_TOKENS_IN,
            output_tokens: MODEL_TOKENS_OUT,
            ai_request_id: self.ai_request_id.lock().expect("lock").clone(),
        })
    }
}

pub(crate) struct GatherFilter {
    pub(crate) kinds: Vec<FactKindId>,
}

impl EventFilter for GatherFilter {
    fn name(&self) -> &'static str {
        "test.gather"
    }

    fn decide(&self, _envelope: &BrainEnvelope) -> FilterVerdict {
        FilterVerdict::Gather {
            kinds: self.kinds.clone(),
        }
    }
}

#[derive(Default)]
pub(crate) struct TestParser {
    team: Mutex<Option<(String, String)>>,
}

impl TestParser {
    pub(crate) fn emit(&self, product: &str, team: &str) {
        *self.team.lock().expect("lock") = Some((product.to_owned(), team.to_owned()));
    }
}

#[async_trait]
impl FactExtractor for TestParser {
    fn name(&self) -> &'static str {
        PARSER
    }

    fn handles(&self, kind: &KindDecl) -> bool {
        matches!(&kind.extractor, Some(ExtractorDecl::Parser { name }) if name == PARSER)
    }

    async fn extract(
        &self,
        input: &ExtractionInput,
    ) -> Result<ExtractionOutput, BrainExtractError> {
        let candidates = self
            .team
            .lock()
            .expect("lock")
            .clone()
            .map(|(product, team)| {
                FactCandidate::builder(
                    input.kind.kind.clone(),
                    SubjectKey::new(input.kind.subject.clone(), product),
                    input.source.clone(),
                )
                .field("team", serde_json::json!(team))
                .extractor(PARSER)
                .build()
            })
            .into_iter()
            .collect();
        Ok(ExtractionOutput {
            candidates,
            record: ExtractionRecord {
                extractor: PARSER.to_owned(),
                ..ExtractionRecord::default()
            },
        })
    }
}

#[derive(Default)]
pub(crate) struct FakeSourceContent {
    text: Mutex<SourceText>,
}

impl FakeSourceContent {
    pub(crate) fn set(&self, text: SourceText) {
        *self.text.lock().expect("lock") = text;
    }
}

#[async_trait]
impl SourceContent for FakeSourceContent {
    fn name(&self) -> &'static str {
        "test.source"
    }

    fn handles(&self, _source: &FactSource) -> bool {
        true
    }

    async fn fetch(&self, _source: &FactSource) -> Result<Option<SourceText>, SourceContentError> {
        Ok(Some(self.text.lock().expect("lock").clone()))
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Access {
    Verdict(SourceVerdict),
    Error,
}

#[derive(Default)]
pub(crate) struct FakeSourceAccess {
    verdicts: Mutex<HashMap<(String, UserId), Access>>,
    calls: AtomicUsize,
}

impl FakeSourceAccess {
    pub(crate) fn set(&self, document: &str, reader: &UserId, access: Access) {
        self.verdicts
            .lock()
            .expect("lock")
            .insert((document.to_owned(), reader.clone()), access);
    }

    pub(crate) fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl SourceAccess for FakeSourceAccess {
    async fn readable(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
        _actor: &RequestActor,
    ) -> Result<SourceVerdict, SourceAccessError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let key = (subject.id.clone(), reader.clone());
        match self.verdicts.lock().expect("lock").get(&key).copied() {
            None => Ok(SourceVerdict::Readable),
            Some(Access::Verdict(verdict)) => Ok(verdict),
            Some(Access::Error) => Err(SourceAccessError::Other {
                kind: subject.kind.clone(),
                source: "the access check failed".into(),
            }),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct FakeProjects {
    folders: Mutex<HashSet<(String, UserId)>>,
    failing: Mutex<HashSet<String>>,
    held: Mutex<HashMap<UserId, Vec<String>>>,
}

impl FakeProjects {
    pub(crate) fn grant(&self, folder: &str, reader: &UserId) {
        self.folders
            .lock()
            .expect("lock")
            .insert((folder.to_owned(), reader.clone()));
    }

    pub(crate) fn fail(&self, folder: &str) {
        self.failing.lock().expect("lock").insert(folder.to_owned());
    }

    pub(crate) fn hold(&self, reader: &UserId, project: &str) {
        self.held
            .lock()
            .expect("lock")
            .entry(reader.clone())
            .or_default()
            .push(project.to_owned());
    }

    pub(crate) fn admission(self: &Arc<Self>) -> ProjectAdmission {
        let provider: SharedSubjectAttributeProvider = Arc::clone(self) as _;
        let set = SubjectProviderSet::new(vec![SubjectProviderEntry {
            owner: ExtensionId::new("brain-tests"),
            standing: StandingTag::Core,
            provider,
        }])
        .expect("the project dimension registers");
        let (cell, binder) = SubjectSourceCell::unbound();
        SubjectSourceCell::bind(binder, Arc::new(set)).expect("the subject cell binds");
        ProjectAdmission::new(
            Some(Arc::clone(self) as Arc<dyn ProjectMembership>),
            Some(cell),
            Duration::from_secs(5),
        )
    }
}

#[async_trait]
impl ProjectMembership for FakeProjects {
    async fn members(
        &self,
        project: &str,
        readers: &[UserId],
        _actor: &RequestActor,
    ) -> Result<Vec<bool>, ProjectMembershipError> {
        if self.failing.lock().expect("lock").contains(project) {
            return Err(ProjectMembershipError::Other {
                kind: "folder".to_owned(),
                source: "the membership check failed".into(),
            });
        }
        let folders = self.folders.lock().expect("lock");
        Ok(readers
            .iter()
            .map(|reader| folders.contains(&(project.to_owned(), reader.clone())))
            .collect())
    }
}

#[async_trait]
impl SubjectAttributeProvider for FakeProjects {
    fn dimension(&self) -> SubjectDimension {
        SubjectDimension {
            rule_type: RuleType::extension_static(PROJECT_DIMENSION),
            label: "Project",
            precedence: 300,
        }
    }

    async fn values_for(&self, user_id: &UserId) -> Result<Vec<String>, SubjectAttributeError> {
        Ok(self
            .held
            .lock()
            .expect("lock")
            .get(user_id)
            .cloned()
            .unwrap_or_default())
    }
}
