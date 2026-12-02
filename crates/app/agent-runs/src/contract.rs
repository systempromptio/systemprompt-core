//! [`RunOriginSlot`]: the contribution point through which a member declares a
//! run origin, and [`RunOrigins`], the admitted set built from it.
//!
//! Core executes every run and owns every credential. A member does not run a
//! claim loop of its own: it declares an origin with
//! `c.slot::<RunOriginSlot>().origin(decl)` (or `origin_with_hooks`, adding a
//! factory for its [`RunHooks`]), and the agent-runs runner service starts one
//! claim loop per declared origin with that origin's concurrency. The builder
//! stores and runs nothing; admission drops a disabled member's builder, so
//! [`RunOrigins`] holds only admitted members' origins. The `agent_runs`
//! member opens the slot with `a2a`, so the built value is present whenever
//! that member is admitted; without its core owner the slot is not built.
//!
//! A run is queued only with an [`AdmittedOrigin`], which only
//! [`RunOrigins::admit`] constructs, so an undeclared origin (whose run would
//! sit queued forever) cannot be queued.
//!
//! Hooks run around the run core executes: `before_run` after the run
//! directory exists and before any credential is issued (it may return a
//! workspace, which must sit under the run directory), `after_run` once the
//! row is finished, with the finished row. Hooks receive the run's id, row,
//! request and layout; never its credentials, the runtime configuration,
//! signing keys or the claim's lease. A hooks factory is built when the runner
//! service is, scoped to its owner's admitted standing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_extension::{
    Factory, MemberScope, Resolved, Slot, SlotEntry, SlotError, SlotOrder, build_factories,
};
use systemprompt_identifiers::{AgentRunId, ExtensionId};

use crate::layout::RunLayout;
use crate::repository::AgentRunRow;
use crate::request::RunRequest;

const SLOT: &str = "agent_run_origins";
pub const DEFAULT_RUN_CONCURRENCY: usize = 2;
pub const DEFAULT_HOOK_TIMEOUT: Duration = Duration::from_secs(120);

/// One declared run origin: its `origin_kind`, how many of its runs execute
/// at once on a node, the credential name prefix (`<credential_name>-<run
/// id>`), the purpose bound to the run's key (`<purpose>:<run id>`, the tag its
/// spend is attributed to) and how long each hook may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOriginDecl {
    pub name: String,
    pub max_concurrent: usize,
    pub credential_name: String,
    pub purpose: Option<String>,
    pub hook_timeout: Duration,
}

impl RunOriginDecl {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            credential_name: format!("{name}-run"),
            name,
            max_concurrent: DEFAULT_RUN_CONCURRENCY,
            purpose: None,
            hook_timeout: DEFAULT_HOOK_TIMEOUT,
        }
    }

    #[must_use]
    pub const fn max_concurrent(mut self, max_concurrent: usize) -> Self {
        self.max_concurrent = max_concurrent;
        self
    }

    #[must_use]
    pub fn credential_name(mut self, credential_name: impl Into<String>) -> Self {
        self.credential_name = credential_name.into();
        self
    }

    #[must_use]
    pub fn purpose(mut self, purpose: impl Into<String>) -> Self {
        self.purpose = Some(purpose.into());
        self
    }

    #[must_use]
    pub const fn hook_timeout(mut self, hook_timeout: Duration) -> Self {
        self.hook_timeout = hook_timeout;
        self
    }

    #[must_use]
    pub fn credential_name_for(&self, run_id: &AgentRunId) -> String {
        format!("{}-{run_id}", self.credential_name)
    }

    #[must_use]
    pub fn purpose_for(&self, run_id: &AgentRunId) -> Option<String> {
        self.purpose
            .as_ref()
            .map(|purpose| format!("{purpose}:{run_id}"))
    }
}

/// What `before_run` sees: the claimed run, before any credential exists.
#[derive(Debug, Clone)]
pub struct BeforeRun {
    pub run_id: AgentRunId,
    pub origin: String,
    pub row: AgentRunRow,
    pub request: RunRequest,
    pub layout: RunLayout,
}

/// What `after_run` sees: the finished row and the workspace the run used.
#[derive(Debug, Clone)]
pub struct AfterRun {
    pub run_id: AgentRunId,
    pub origin: String,
    pub row: AgentRunRow,
    pub layout: RunLayout,
    pub workspace: PathBuf,
}

#[derive(Debug, thiserror::Error)]
#[error("run hook failed: {source}")]
pub struct RunHookError {
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
}

impl RunHookError {
    pub fn new(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self {
            source: source.into(),
        }
    }
}

/// A member's reaction to its origin's runs. Held as `Arc<dyn RunHooks>`
/// because each origin picks its own at runtime; `#[async_trait]` keeps it
/// `dyn`-compatible. `before_run` may return a workspace under the run
/// directory for the host to run in; an error, a panic or a timeout fails
/// the run before any credential is issued. An `after_run` failure is
/// logged and never changes the row.
#[async_trait]
pub trait RunHooks: Send + Sync + 'static {
    async fn before_run(&self, run: &BeforeRun) -> Result<Option<PathBuf>, RunHookError> {
        let _ = run;
        Ok(None)
    }

    async fn after_run(&self, run: &AfterRun) -> Result<(), RunHookError> {
        let _ = run;
        Ok(())
    }
}

pub type SharedRunHooks = Arc<dyn RunHooks>;
type HooksFactory = Box<dyn Factory<SharedRunHooks>>;

/// The run origin contribution point, owned by the agent-runs capability.
#[derive(Debug, Clone, Copy)]
pub struct RunOriginSlot;

/// One member's declared origins, stored until the slot is built.
#[derive(Default)]
pub struct RunOriginSlotBuilder {
    origins: Vec<(RunOriginDecl, Option<HooksFactory>)>,
}

impl fmt::Debug for RunOriginSlotBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOriginSlotBuilder")
            .field(
                "origins",
                &self
                    .origins
                    .iter()
                    .map(|(decl, _)| &decl.name)
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl RunOriginSlotBuilder {
    pub fn origin(&mut self, decl: RunOriginDecl) -> &mut Self {
        self.origins.push((decl, None));
        self
    }

    pub fn origin_with_hooks<F: Factory<SharedRunHooks>>(
        &mut self,
        decl: RunOriginDecl,
        hooks: F,
    ) -> &mut Self {
        self.origins.push((decl, Some(Box::new(hooks))));
        self
    }
}

/// Proof that an origin was admitted: only [`RunOrigins::admit`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedOrigin {
    name: String,
}

impl AdmittedOrigin {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for AdmittedOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

struct DeclaredOrigin {
    scope: MemberScope,
    decl: RunOriginDecl,
    hooks: Option<HooksFactory>,
}

/// One origin as the runner executes it: its declaration and built hooks.
#[derive(Clone)]
pub struct OriginRuntime {
    pub decl: RunOriginDecl,
    pub hooks: Option<SharedRunHooks>,
}

impl fmt::Debug for OriginRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OriginRuntime")
            .field("decl", &self.decl)
            .field("hooks", &self.hooks.is_some())
            .finish()
    }
}

impl OriginRuntime {
    #[must_use]
    pub const fn new(decl: RunOriginDecl) -> Self {
        Self { decl, hooks: None }
    }

    #[must_use]
    pub fn with_hooks(mut self, hooks: SharedRunHooks) -> Self {
        self.hooks = Some(hooks);
        self
    }
}

/// Every admitted member's declared run origins, keyed by name.
#[derive(Default)]
pub struct RunOrigins {
    origins: BTreeMap<String, DeclaredOrigin>,
}

impl fmt::Debug for RunOrigins {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOrigins")
            .field("names", &self.names())
            .finish()
    }
}

impl RunOrigins {
    /// Origins declared without hooks by one install-standing owner: what a
    /// host or a test seeds in place of a built slot.
    pub fn declared(
        owner: &ExtensionId,
        decls: impl IntoIterator<Item = RunOriginDecl>,
    ) -> Result<Self, SlotError> {
        let mut origins = Self::default();
        for decl in decls {
            origins.insert(MemberScope::install(owner.clone()), decl, None)?;
        }
        Ok(origins)
    }

    fn insert(
        &mut self,
        scope: MemberScope,
        decl: RunOriginDecl,
        hooks: Option<HooksFactory>,
    ) -> Result<(), SlotError> {
        if decl.name.trim().is_empty() || decl.max_concurrent == 0 {
            return Err(SlotError::Refused {
                slot: SLOT,
                source: format!(
                    "{}: run origin '{}' needs a name and a concurrency of at least 1",
                    scope.owner(),
                    decl.name
                )
                .into(),
            });
        }
        if self.origins.contains_key(&decl.name) {
            return Err(SlotError::DuplicateId {
                slot: SLOT,
                id: decl.name,
            });
        }
        self.origins
            .insert(decl.name.clone(), DeclaredOrigin { scope, decl, hooks });
        Ok(())
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.origins.contains_key(name)
    }

    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.origins.keys().map(String::as_str).collect()
    }

    #[must_use]
    pub fn owner_of(&self, name: &str) -> Option<&ExtensionId> {
        self.origins.get(name).map(|origin| origin.scope.owner())
    }

    #[must_use]
    pub fn decl(&self, name: &str) -> Option<&RunOriginDecl> {
        self.origins.get(name).map(|origin| &origin.decl)
    }

    #[must_use]
    pub fn admit(&self, name: &str) -> Option<AdmittedOrigin> {
        self.origins.get(name).map(|origin| AdmittedOrigin {
            name: origin.decl.name.clone(),
        })
    }

    /// Every origin with its hooks built, each hooks factory scoped to its
    /// owner's admitted standing.
    pub fn runtimes(&self, r: &Resolved<'_>) -> Result<Vec<OriginRuntime>, SlotError> {
        let mut runtimes = Vec::with_capacity(self.origins.len());
        for origin in self.origins.values() {
            let hooks = match &origin.hooks {
                None => None,
                Some(factory) => {
                    build_factories(SLOT, &origin.scope, std::slice::from_ref(factory), r)?
                        .into_iter()
                        .next()
                },
            };
            runtimes.push(OriginRuntime {
                decl: origin.decl.clone(),
                hooks,
            });
        }
        Ok(runtimes)
    }
}

impl Slot for RunOriginSlot {
    type Builder = RunOriginSlotBuilder;
    type Built = RunOrigins;
    const ORDER: SlotOrder = SlotOrder::CoreFirst;

    fn build(
        entries: Vec<SlotEntry<Self::Builder>>,
        _r: &Resolved<'_>,
    ) -> Result<Self::Built, SlotError> {
        let mut origins = RunOrigins::default();
        for entry in entries {
            let scope = entry.scope();
            for (decl, hooks) in entry.builder.origins {
                origins.insert(scope.clone(), decl, hooks)?;
            }
        }
        Ok(origins)
    }
}
