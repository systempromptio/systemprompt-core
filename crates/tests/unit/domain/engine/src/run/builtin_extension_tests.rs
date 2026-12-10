use std::sync::Arc;

use systemprompt_engine::config::{AgentDef, AgentMode, Origin, Paths};
use systemprompt_engine::prompt::tool_names;
use systemprompt_engine::run::{
    EngineExtension, ExtensionMetadata, StoreArtifacts, StoreTodos, artifact, plan, question, todo,
};
use systemprompt_engine::store::Store;
use systemprompt_identifiers::ExtensionId;

use crate::run::support::{NullGovernor, Scripted, harness_extended};

struct Crew;

impl EngineExtension for Crew {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(ExtensionId::try_new("crew").unwrap(), "Crew").mark_required()
    }

    fn agents(&self, _paths: &Paths) -> Vec<AgentDef> {
        vec![AgentDef::new("crew-reviewer", AgentMode::Subagent)]
    }
}

fn offered(extension: &Arc<dyn EngineExtension>) -> Vec<(String, &'static str, bool)> {
    extension
        .tools()
        .into_iter()
        .map(|tool| {
            (
                tool.tool.name().to_owned(),
                tool.permission,
                tool.asks_itself,
            )
        })
        .collect()
}

#[test]
fn the_built_in_extensions_offer_their_tools_under_their_own_names() {
    let store = Store::open_in_memory().unwrap();
    let todos = todo::extension(Arc::new(StoreTodos::new(store.clone())));
    let artifacts = artifact::extension(Arc::new(StoreArtifacts::new(store)));
    let questions = question::extension();
    let plans = plan::extension();
    assert_eq!(
        offered(&todos),
        [(tool_names::TODO.to_owned(), tool_names::TODO, false)]
    );
    assert_eq!(
        offered(&artifacts),
        [
            (
                tool_names::ARTIFACT_CREATE.to_owned(),
                tool_names::ARTIFACT_CREATE,
                false
            ),
            (
                tool_names::ARTIFACT_UPDATE.to_owned(),
                tool_names::ARTIFACT_UPDATE,
                false
            ),
        ]
    );
    assert_eq!(
        offered(&questions),
        [(tool_names::QUESTION.to_owned(), tool_names::QUESTION, true)]
    );
    assert_eq!(
        offered(&plans),
        [(
            tool_names::PLAN_PRESENT.to_owned(),
            tool_names::PLAN_PRESENT,
            true
        )]
    );
    for extension in [&todos, &artifacts, &questions, &plans] {
        assert!(extension.metadata().required);
    }
}

#[tokio::test]
async fn a_contributed_agent_names_its_extension_as_its_origin() {
    let harness = harness_extended(
        Arc::new(NullGovernor),
        Arc::new(Scripted::with(Vec::new())),
        None,
        vec![Arc::new(Crew)],
    );
    let agents = harness.engine.agents(&harness.project).await.unwrap();
    let crew = agents
        .iter()
        .find(|agent| agent.name == "crew-reviewer")
        .expect("the contributed agent");
    assert_eq!(
        crew.origin,
        Origin::Extension(ExtensionId::try_new("crew").unwrap())
    );
    harness.engine.shutdown().await;
}
