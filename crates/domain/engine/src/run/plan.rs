//! The plan tool: presents a planning agent's plan to the user and waits for
//! the decision.
//!
//! [`extension`] contributes it as an engine extension. The engine offers it
//! only to the built-in plan agent, and never in a subagent's session. The
//! plan reaches the user through the calling tool's permission gate, which on
//! an accept also hands the session back to the agent it had before
//! (`crate::run::session::plan`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::prompt::deferred::CORE_GROUP;
use crate::prompt::engine_tools::{PLAN_DESCRIPTION, plan_schema};
use crate::prompt::tool_names::PLAN_PRESENT;
use crate::run::extension::{EngineExtension, ExtensionMetadata, ExtensionTool};
use crate::tools::{Tool, ToolContext, ToolError, ToolOutput};
use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_identifiers::extension_id;
use systemprompt_models::session::run::{PlanDecision, PlanProposal};

pub fn extension() -> Arc<dyn EngineExtension> {
    Arc::new(PlanExtension)
}

struct PlanExtension;

impl EngineExtension for PlanExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(extension_id!("plan"), "Plans").mark_required()
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        vec![ExtensionTool::asking_itself(Arc::new(PlanTool), PLAN_PRESENT).in_group(CORE_GROUP)]
    }
}

struct PlanTool;

#[async_trait]
impl Tool for PlanTool {
    fn name(&self) -> &str {
        PLAN_PRESENT
    }

    fn description(&self) -> String {
        PLAN_DESCRIPTION.to_owned()
    }

    // JSON: the tool's input schema is JSON Schema, sent to the model as it is.
    fn schema(&self) -> Value {
        plan_schema()
    }

    // JSON: the object the model wrote, read into this tool's input.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let proposal: PlanProposal =
            serde_json::from_value(input).map_err(|error| ToolError::malformed("", error))?;
        if proposal.title.trim().is_empty() || proposal.markdown.trim().is_empty() {
            return Err(ToolError::invalid("give the plan a title and its text"));
        }
        let title = proposal.title.clone();
        let decision = ctx.gate.present_plan(proposal).await?;
        let output = decision.output().ok_or(ToolError::Rejected)?;
        let accepted = decision == PlanDecision::Accepted;
        Ok(ToolOutput::new(title, output).with_metadata(json!({ "accepted": accepted })))
    }
}
