//! Running one step's tool calls: concurrently, results kept in the order the
//! model issued them.
//!
//! Each call is looked up, its input repaired and validated, its permission
//! settled through the gate (rules, then the user, then the Governor), run, and
//! recorded on its part. A tool's own held input replaces the input its owner
//! is shown only for one of the engine's Drive writes; any other tool's ask
//! shows the input it runs, and that held input is judged by the tool before
//! its owner is asked. A call to a tool the agent defers is not run: the tool
//! is loaded for the session's next step and the call answered with its input
//! schema.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::environment::SharedEnvironment;
use crate::prompt::{deferred, notices, tool_names};
use crate::run::tools::widen::Confinement;
use crate::store::{MessageId, now_ms};
use crate::tools::{PermissionGate, Tool, ToolContext, ToolError};
use futures_util::future::join_all;
use serde_json::Value;
use systemprompt_models::session::permission::PermissionRequest;
use systemprompt_models::session::{JsonMap, ToolState};
use systemprompt_models::sessions::DriveWrite;
use systemprompt_traits::CancellationToken;

use super::gate::Gate;
use super::hooks::Observer;
use super::outcome::{self, Finished};
use super::progress::{CallRecord, PartProgress};
use super::registry::ToolBox;
use crate::run::governor::ToolCall;
use crate::run::session::meta;
use crate::run::session::run::StepContext;
use crate::run::session::stream::PendingCall;

const MALFORMED_EXCERPT: usize = 500;

pub(crate) const CUT_OFF: &str =
    "the reply reached the output limit before this call was finished, so it was not run";

pub(super) struct Invocation<'a> {
    pub(super) ctx: &'a StepContext,
    toolbox: &'a ToolBox,
    message_id: &'a MessageId,
    call: &'a PendingCall,
    pub(super) started: i64,
}

pub(crate) async fn run_calls(
    ctx: &StepContext,
    toolbox: &ToolBox,
    message_id: &MessageId,
    calls: &[PendingCall],
) -> bool {
    let runs = calls
        .iter()
        .map(|call| run_call(ctx, toolbox, message_id, call));
    join_all(runs).await.into_iter().any(|stop| stop)
}

pub(crate) async fn settle_cut_off(
    ctx: &StepContext,
    message_id: &MessageId,
    calls: &[PendingCall],
) {
    for call in calls {
        let started = now_ms();
        let record = CallRecord::new(ctx.session.id.clone(), message_id.clone(), call, started);
        let finished = Finished::failed(call.input.clone(), CUT_OFF.to_owned(), started);
        record.write(&ctx.inner.db, finished.state).await;
    }
}

async fn run_call(
    ctx: &StepContext,
    toolbox: &ToolBox,
    message_id: &MessageId,
    call: &PendingCall,
) -> bool {
    let started = now_ms();
    let record = CallRecord::new(ctx.session.id.clone(), message_id.clone(), call, started);
    let input = call.input.clone();
    let running = ToolState::Running {
        input,
        title: None,
        metadata: JsonMap::new(),
        started,
    };
    record.write(&ctx.inner.db, running).await;
    let store = ctx.inner.store.clone();
    let progress = Arc::new(PartProgress::new(
        store,
        record.clone(),
        call.input.clone(),
        started,
    ));
    let invocation = Invocation {
        ctx,
        toolbox,
        message_id,
        call,
        started,
    };
    let finished = invocation.invoke(Arc::clone(&progress)).await;
    progress.finish();
    record.write(&ctx.inner.db, finished.state).await;
    finished.stop
}

impl Invocation<'_> {
    async fn invoke(&self, progress: Arc<PartProgress>) -> Finished {
        let name = self.call.name.as_str();
        let Some(tool) = self.toolbox.get(name) else {
            if let Some(held) = self.toolbox.deferred(name) {
                return self.load_deferred(name, held).await;
            }
            let error = notices::unknown_tool(name, &self.toolbox.names());
            return Finished::failed(self.call.input.clone(), error, self.started);
        };
        if let Some(raw) = &self.call.malformed {
            let excerpt: String = raw.chars().take(MALFORMED_EXCERPT).collect();
            let reason = format!("the arguments are not valid JSON: {excerpt}");
            let error = notices::invalid_tool_input(name, &reason);
            return Finished::failed(self.call.input.clone(), error, self.started);
        }
        let mut input = self.call.input.clone();
        if let Err(error) = crate::tools::validate(&tool.schema(), &mut input) {
            let error = notices::invalid_tool_input(name, &error.to_string());
            return Finished::failed(input, error, self.started);
        }
        let governed = self.governed(&input);
        let target = tool.held_target();
        let held_input = target
            .as_ref()
            .filter(|target| DriveWrite::is_engine_write(target))
            .and_then(|_| tool.held_input(&input, &self.ctx.session.id));
        let cancel = self.ctx.cancel.child_token();
        let gate = Arc::new(
            Gate::new(
                Arc::clone(&self.ctx.inner),
                self.ctx.agent.clone(),
                Arc::clone(&self.ctx.config),
                governed.clone(),
                cancel.clone(),
            )
            .targeting(target)
            .holding(held_input)
            .checking(Arc::clone(tool)),
        );
        if !self.toolbox.asks_itself(name)
            && let Err(error) = gate.ask(self.engine_request(&input)).await
        {
            return outcome::failure(self, &gate, &governed, input, error).await;
        }
        let confinement = match Confinement::of(&self.ctx.inner, &self.ctx.session).await {
            Ok(confinement) => confinement,
            Err(reason) => {
                let error = format!("the session's confinement does not hold here: {reason}");
                return Finished::failed(input, error, self.started);
            },
        };
        let tool_ctx = self.tool_context(
            Arc::clone(&gate),
            cancel,
            progress,
            confinement.environment(),
        );
        match tool.run(input.clone(), &tool_ctx).await {
            Ok(output) => outcome::completed(self, &gate, &governed, input, output).await,
            Err(error) => {
                let pending = confinement.widen(self, &error).await;
                let error = pending.map_or(error, |pending| ToolError::failed(pending.to_string()));
                outcome::failure(self, &gate, &governed, input, error).await
            },
        }
    }

    pub(super) const fn call_id(&self) -> &systemprompt_identifiers::engine::CallId {
        &self.call.id
    }

    pub(super) const fn tool_name(&self) -> &str {
        self.call.name.as_str()
    }

    // JSON: the validated tool input, carried to the Governor as the model wrote
    // it.
    fn governed(&self, input: &Value) -> ToolCall {
        let name = self.call.name.as_str();
        let skill = if name == tool_names::SKILL {
            input.get("name").and_then(Value::as_str).map(str::to_owned)
        } else {
            None
        };
        ToolCall {
            session_id: self.ctx.session.id.clone(),
            call_id: self.call.id.clone(),
            tool: name.to_owned(),
            input: input.clone(),
            directory: self.ctx.session.directory.clone(),
            skill,
        }
    }

    // JSON: the validated tool input, shown with the permission request.
    fn engine_request(&self, input: &Value) -> PermissionRequest {
        let name = self.call.name.as_str();
        PermissionRequest {
            permission: self.toolbox.permission(name).to_owned(),
            patterns: vec!["*".to_owned()],
            always: vec!["*".to_owned()],
            title: format!("Use {name}"),
            metadata: input.clone(),
        }
    }

    async fn load_deferred(&self, name: &str, tool: &Arc<dyn Tool>) -> Finished {
        let input = self.call.input.clone();
        let session = &self.ctx.session.id;
        let names = vec![name.to_owned()];
        if let Err(error) = meta::activate_tools(&self.ctx.inner.db, session, names).await {
            tracing::warn!(session = %session, tool = name, error = %error.describe(), "a deferred tool was not loaded");
            let error = notices::unknown_tool(name, &self.toolbox.names());
            return Finished::failed(input, error, self.started);
        }
        let output = deferred::loaded_on_call(name, &tool.schema());
        Finished::loaded(input, format!("Loaded {name}"), output, self.started)
    }

    fn tool_context(
        &self,
        gate: Arc<Gate>,
        cancel: CancellationToken,
        progress: Arc<PartProgress>,
        environment: SharedEnvironment,
    ) -> ToolContext {
        let ctx = self.ctx;
        let worktree = ctx.config.worktree.root.clone();
        let observer = Observer::new(
            ctx.dir.workspace.clone(),
            Arc::clone(&ctx.dir.lsp),
            worktree.clone(),
        );
        ToolContext {
            session_id: ctx.session.id.clone(),
            message_id: self.message_id.clone(),
            call_id: self.call.id.clone(),
            agent: ctx.agent.name.clone(),
            cwd: ctx.session.directory.clone(),
            worktree,
            data_dir: ctx.inner.paths.data.join("tool-output"),
            cancel,
            gate,
            observer: Some(Arc::new(observer)),
            progress: Some(progress),
            environment,
            files: ctx.inner.files.clone(),
        }
    }
}
