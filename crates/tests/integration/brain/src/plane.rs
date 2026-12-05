use std::collections::BTreeMap;
use std::sync::Arc;

use systemprompt_brain::plane::{BrainPlane, DeclaredBrain};
use systemprompt_database::{Database, DbPool};
use systemprompt_extension::prelude::{
    ChangeSource, ConfigPlane, ConfigPlaneResult, PlaneContext, PlaneSnapshot, PlaneTx,
    ResolvedEntities, ResolvedEntity,
};
use systemprompt_identifiers::{FactKindId, TopicId, WorkflowId};
use systemprompt_models::brain::{
    ExtractorDecl, FieldDecl, FieldType, FiltersDoc, Granularity, ImportanceConfig, KindDecl,
    Materiality, RetrievalDoc, TopicDecl, WorkflowProfileDecl,
};
use systemprompt_models::notifications::AudienceSubject;
use systemprompt_traits::{Dependencies, UserLookup};
use systemprompt_users::{UserProvider, UserRepository, UserService};

use crate::fakes::PARSER;

pub(crate) const PRICING: &str = "pricing";
pub(crate) const OWNERSHIP: &str = "ownership";
pub(crate) const FINANCE: &str = "finance";
pub(crate) const ENGINEERING: &str = "engineering";
pub(crate) const PRICING_REVIEW_DAYS: u32 = 30;
pub(crate) const FINANCE_LEAD: &str = "finance_lead";
const SOURCE: &str = "brain/kinds/test.yaml";

pub(crate) fn kind(id: &str) -> FactKindId {
    FactKindId::try_new(id).expect("kind id")
}

pub(crate) fn topic(id: &str) -> TopicId {
    TopicId::try_new(id).expect("topic id")
}

fn text_field(required: bool) -> FieldDecl {
    FieldDecl {
        field_type: FieldType::Text,
        required,
        max_len: Some(200),
        entity_ref: None,
        values: Vec::new(),
        alias: false,
        display: None,
    }
}

fn pricing_kind() -> KindDecl {
    KindDecl {
        kind: kind(PRICING),
        subject: "product".to_owned(),
        description: Some("A product's list price per region".to_owned()),
        fields: BTreeMap::from([
            ("price".to_owned(), text_field(true)),
            ("region".to_owned(), text_field(true)),
        ]),
        topics: vec![topic(FINANCE)],
        statement: "{subject} enterprise annual list price for {region} customers is {price} \
                    including support onboarding and premium maintenance"
            .to_owned(),
        identity: vec!["subject".to_owned(), "region".to_owned()],
        materiality: Materiality {
            require: vec!["price".to_owned()],
        },
        review_after_days: Some(PRICING_REVIEW_DAYS),
        extractor: Some(ExtractorDecl::Model {
            prompt: "Extract every list price the document states.".to_owned(),
            prompt_version: Some("v1".to_owned()),
        }),
        asks: Vec::new(),
    }
}

fn ownership_kind() -> KindDecl {
    KindDecl {
        kind: kind(OWNERSHIP),
        subject: "product".to_owned(),
        description: None,
        fields: BTreeMap::from([("team".to_owned(), text_field(true))]),
        topics: vec![topic(ENGINEERING)],
        statement: "{subject} is owned by the {team} team".to_owned(),
        identity: vec!["subject".to_owned()],
        materiality: Materiality::default(),
        review_after_days: None,
        extractor: Some(ExtractorDecl::Parser {
            name: PARSER.to_owned(),
        }),
        asks: Vec::new(),
    }
}

fn topic_decl(id: &str) -> TopicDecl {
    TopicDecl {
        id: topic(id),
        name: id.to_owned(),
        description: None,
        audience: vec![AudienceSubject::Everyone],
        granularity: Granularity::Individual,
    }
}

pub(crate) fn declared() -> DeclaredBrain {
    DeclaredBrain {
        kinds: vec![pricing_kind(), ownership_kind()],
        topics: vec![topic_decl(FINANCE), topic_decl(ENGINEERING)],
        interests: Vec::new(),
        workflows: vec![WorkflowProfileDecl {
            id: WorkflowId::try_new("pricing-review").expect("workflow id"),
            name: "pricing-review".to_owned(),
            kinds: vec![kind(PRICING)],
            confirm_role: Some(FINANCE_LEAD.to_owned()),
            quotas: BTreeMap::new(),
            budget_tokens: None,
        }],
        filters: Some(FiltersDoc::default()),
        importance: Some(ImportanceConfig::default()),
        retrieval: Some(RetrievalDoc::default()),
        synonyms: None,
    }
}

fn resolved(brain: &DeclaredBrain) -> ResolvedEntities {
    brain
        .entity_list()
        .expect("entities encode")
        .into_iter()
        .map(|(key, value)| {
            (
                key,
                ResolvedEntity {
                    value: Some(value),
                    source: ChangeSource::Code(SOURCE.to_owned()),
                },
            )
        })
        .collect()
}

pub(crate) async fn apply(pool: &sqlx::PgPool, brain: &DeclaredBrain) {
    try_apply(pool, brain).await.expect("plane write");
}

pub(crate) async fn apply_finance_for_its_lead_only(pool: &sqlx::PgPool) {
    let mut brain = declared();
    let finance = brain
        .topics
        .iter_mut()
        .find(|topic| topic.id.as_str() == FINANCE)
        .expect("finance topic");
    finance.audience = vec![AudienceSubject::Role(FINANCE_LEAD.to_owned())];
    apply(pool, &brain).await;
}

fn user_provider(pool: &sqlx::PgPool) -> UserLookup {
    let db: DbPool = Arc::new(Database::from_pools(Arc::new(pool.clone()), None));
    let users: Arc<dyn UserProvider> =
        Arc::new(UserService::new(Arc::new(UserRepository::new(&db))));
    UserLookup::new(users)
}

pub(crate) async fn try_apply(pool: &sqlx::PgPool, brain: &DeclaredBrain) -> ConfigPlaneResult<()> {
    let deps = Dependencies::new().with(user_provider(pool));
    let root = std::env::temp_dir();
    let ctx = PlaneContext::new(&root, &deps);
    let mut tx = pool.begin().await.expect("begin");
    BrainPlane
        .write(&ctx, &mut PlaneTx::new(&mut tx), &resolved(brain))
        .await?;
    tx.commit().await.expect("commit");
    Ok(())
}

pub(crate) async fn read_current(pool: &sqlx::PgPool) -> PlaneSnapshot {
    let deps = Dependencies::new().with(user_provider(pool));
    let root = std::env::temp_dir();
    let ctx = PlaneContext::new(&root, &deps);
    let mut tx = pool.begin().await.expect("begin");
    BrainPlane
        .read_current(&ctx, &mut PlaneTx::new(&mut tx))
        .await
        .expect("read current")
}

pub(crate) async fn export(pool: &sqlx::PgPool) -> Option<String> {
    let deps = Dependencies::new().with(user_provider(pool));
    let root = std::env::temp_dir();
    let ctx = PlaneContext::new(&root, &deps);
    let mut tx = pool.begin().await.expect("begin");
    BrainPlane
        .export(&ctx, &mut PlaneTx::new(&mut tx))
        .await
        .expect("export")
}
