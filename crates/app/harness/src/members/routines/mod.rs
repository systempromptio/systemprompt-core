//! The `routines` extension: scheduled tasks on this device and in Cloud.
//!
//! [`RoutinesHandle`] is what the shell reaches through `ctx.handles`: the
//! proposal desk the chat tools wait on, the local store kept beside the
//! harness's other state, the task settings, and the farm, cloud chat and
//! sync clients of the applied instance. The engine half offers the
//! scheduled-task tools over the desk; [`RoutinesClock`] ticks the local
//! clock and syncs the store with the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod clock;
mod engine;
mod exec_error;
mod exec_farm;
mod exec_local;
mod exec_remote;
mod execution;
mod handle;
mod plans;
mod run_engine;
mod runner;
mod runs;

use std::sync::Arc;

use systemprompt_device::client::HttpClient;
use systemprompt_routines::chats::CloudChats;
use systemprompt_routines::farm::{FarmClient, FarmRetryPolicy, GovernedFarm};
use systemprompt_routines::store::{FileStorage, GovernedSync};

use crate::extension::{
    AppliedInstance, ApplyError, BackgroundService, EngineExtension, ExtensionId,
    ExtensionMetadata, ManifestApplier, SpContext, SpExtension, extension_id,
};

pub use clock::RoutinesClock;
pub use engine::{PERMISSION, RoutinesEngine};
pub use exec_error::ExecError;
pub use exec_remote::{RemoteCallError, RemoteSessions};
pub use execution::{
    EXEC_POLL, ExecOrigin, ExecRef, ExecStart, ExecUpdate, RoutinesExecutor, RunExecutor, RunPlace,
};
pub use handle::{RoutinesHandle, RoutinesHandleError, RoutinesTarget};
pub use plans::{
    DecisionAnswer, DecisionFile, PlanFileError, answer_decision, read_decisions, read_plan_front,
    set_phase_status, write_plan_front,
};
pub use run_engine::{RunEngine, RunStart, RunStartError};
pub use runner::{LOCAL_SERVER, RoutinesRunner};
pub use systemprompt_routines as contract;

/// Scheduled tasks as an instance-side extension.
#[derive(Debug, Default)]
pub struct RoutinesExtension {
    handle: RoutinesHandle,
}

impl RoutinesExtension {
    pub const ID: ExtensionId = extension_id!("routines");

    pub const fn handle(&self) -> &RoutinesHandle {
        &self.handle
    }

    pub(crate) const fn describe() -> ExtensionMetadata {
        ExtensionMetadata::new(Self::ID, "Routines")
    }
}

impl SpExtension for RoutinesExtension {
    fn metadata(&self) -> ExtensionMetadata {
        Self::describe()
    }

    fn provide(&self, ctx: &SpContext) {
        let storage = FileStorage::in_dir(&ctx.paths.extension_state(&Self::ID));
        self.handle.attach(storage, ctx.settings_for(&Self::ID));
        ctx.handles.insert(Arc::new(self.handle.clone()));
    }

    fn engine(&self, _ctx: &SpContext) -> Option<Arc<dyn EngineExtension>> {
        Some(Arc::new(RoutinesEngine::new(self.handle.desk().clone())))
    }

    fn appliers(&self, ctx: &SpContext) -> Vec<Arc<dyn ManifestApplier>> {
        vec![Arc::new(FollowInstance {
            handle: self.handle.clone(),
            http: ctx.http.clone(),
        })]
    }

    fn services(&self, ctx: &SpContext) -> Vec<Arc<dyn BackgroundService>> {
        vec![
            Arc::new(RoutinesClock::new(
                self.handle.clone(),
                ctx.accounts.clone(),
            )),
            Arc::new(RoutinesRunner::new(
                self.handle.clone(),
                ctx.paths.engine.home.clone(),
            )),
        ]
    }
}

struct FollowInstance {
    handle: RoutinesHandle,
    http: HttpClient,
}

impl ManifestApplier for FollowInstance {
    fn apply(&self, instance: &AppliedInstance) -> Result<(), ApplyError> {
        let credentials = Arc::clone(&instance.credentials);
        let farm = GovernedFarm::new(
            &instance.client,
            self.http.clone(),
            Arc::clone(&credentials),
            FarmRetryPolicy::default(),
        );
        let chats = CloudChats::new(
            &instance.client,
            self.http.clone(),
            Arc::clone(&credentials),
        );
        let (Ok(farm), Ok(chats)) = (farm, chats) else {
            tracing::warn!("the instance address does not reach the routines clients");
            self.handle.withhold();
            return Ok(());
        };
        self.handle.follow(RoutinesTarget {
            account: instance.account.clone(),
            farm: FarmClient::new(Arc::new(farm)),
            chats,
            sync: GovernedSync::new(&instance.client, self.http.clone(), credentials),
        });
        Ok(())
    }

    fn clear(&self) {
        self.handle.withhold();
    }
}
