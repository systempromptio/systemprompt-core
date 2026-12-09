use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::json;
use systemprompt_engine::store::now_ms;
use systemprompt_engine::tools::artifact::{
    ArtifactCreateTool, ArtifactRevision, ArtifactSink, ArtifactUpdateTool, NewArtifact,
    RevisionOutcome,
};
use systemprompt_engine::tools::{Tool, ToolError};
use systemprompt_models::session::{Artifact, ArtifactId};

use crate::tools::support::{invalid_message, recorded};

#[derive(Debug, Default)]
struct Sink(Mutex<Vec<Artifact>>);

#[async_trait]
impl ArtifactSink for Sink {
    async fn create(&self, artifact: NewArtifact) -> Result<Artifact, ToolError> {
        let now = now_ms();
        let created = Artifact {
            id: ArtifactId::generate(),
            session_id: artifact.session_id,
            message_id: Some(artifact.message_id),
            title: artifact.title,
            version: 1,
            body: artifact.body,
            created: now,
            updated: now,
        };
        self.0.lock().unwrap().push(created.clone());
        Ok(created)
    }

    async fn revise(&self, revision: ArtifactRevision) -> Result<RevisionOutcome, ToolError> {
        let mut stored = self.0.lock().unwrap();
        let Some(current) = stored
            .iter_mut()
            .find(|found| found.id == revision.artifact_id)
        else {
            return Err(ToolError::failed("no such artifact"));
        };
        if current.version != revision.base_version {
            return Ok(RevisionOutcome::Stale {
                current_version: current.version,
            });
        }
        current.version += 1;
        current.body = revision.body;
        if let Some(title) = revision.title {
            current.title = title;
        }
        Ok(RevisionOutcome::Updated(current.clone()))
    }
}

#[tokio::test]
async fn create_then_update_then_a_stale_update() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, _) = recorded(dir.path());
    let sink = Arc::new(Sink::default());
    let create = ArtifactCreateTool::new(Arc::<Sink>::clone(&sink));
    let update = ArtifactUpdateTool::new(Arc::<Sink>::clone(&sink));

    let table = json!({
        "type": "table",
        "columns": [{"key": "a", "label": "A"}, {"key": "b", "label": "B", "numeric": true}],
        "rows": [["x", 1], ["y", null]]
    });
    let out = create
        .run(json!({"title": "Totals", "body": table}), &ctx)
        .await
        .unwrap();
    assert_eq!(out.metadata["version"], 1);
    assert_eq!(out.metadata["kind"], "table");
    let id = out.metadata["artifact_id"].as_str().unwrap().to_owned();
    assert!(out.output.contains(&id));
    assert_eq!(
        sink.0.lock().unwrap()[0].message_id.as_ref(),
        Some(&ctx.message_id)
    );

    let body = json!({"type": "text", "markdown": "done"});
    let out = update
        .run(
            json!({"artifact_id": id, "base_version": 1, "body": body}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out.metadata["version"], 2);
    assert_eq!(out.title, "Totals");

    let err = update
        .run(
            json!({"artifact_id": id, "base_version": 1, "body": body}),
            &ctx,
        )
        .await
        .unwrap_err();
    let message = invalid_message(&err);
    assert!(message.contains("version 2"), "{message}");
    assert!(message.contains("base_version 2"), "{message}");
}

#[tokio::test]
async fn a_ragged_table_and_an_empty_title_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, _) = recorded(dir.path());
    let tool = ArtifactCreateTool::new(Arc::new(Sink::default()));
    let ragged = json!({
        "type": "table",
        "columns": [{"key": "a", "label": "A"}],
        "rows": [["x", "extra"]]
    });
    let err = tool
        .run(json!({"title": "T", "body": ragged}), &ctx)
        .await
        .unwrap_err();
    assert!(invalid_message(&err).contains("row 0"));

    let body = json!({"type": "text", "markdown": "x"});
    let err = tool
        .run(json!({"title": "  ", "body": body}), &ctx)
        .await
        .unwrap_err();
    assert!(invalid_message(&err).contains("non-empty title"));
}

#[test]
fn each_artifact_tool_definition_stays_under_one_and_a_half_kilobytes() {
    let sink: Arc<dyn ArtifactSink> = Arc::new(Sink::default());
    let tools: [Box<dyn Tool>; 2] = [
        Box::new(ArtifactCreateTool::new(Arc::clone(&sink))),
        Box::new(ArtifactUpdateTool::new(sink)),
    ];
    for tool in tools {
        let size = tool.name().len() + tool.description().len() + tool.schema().to_string().len();
        assert!(size < 1536, "{} costs {size} bytes", tool.name());
    }
}
