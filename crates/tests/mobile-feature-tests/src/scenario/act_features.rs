//! The feature steps: each opens its surface on first use and acts through
//! its exported calls.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_harness::client::preferences::Settings;
use systemprompt_harness::client::runs::RunFilter;
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_mobile::{SettingsStore, SettingsStoreError};

use super::drive::{Drive, failed};
use super::step::Step;

/// The app's settings store, kept in memory.
#[derive(Default)]
struct MemoryStore(Mutex<Option<Settings>>);

impl SettingsStore for MemoryStore {
    fn load(&self) -> Option<Settings> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, settings: Settings) -> Result<(), SettingsStoreError> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(settings);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
enum Change {
    Pause,
    Resume,
    RunNow,
}

impl Drive {
    pub(super) async fn feature_step(&mut self, step: &Step) -> Result<(), String> {
        let done = match step {
            Step::RefreshHome => {
                let home = self.session()?.home().map_err(|e| failed(&e))?;
                self.home = Some(Arc::clone(&home));
                home.refresh().await
            },
            Step::RefreshApprovals => self.approvals()?.refresh().await,
            Step::OpenApproval { call_id } => self.approvals()?.open(call_id.clone()).await,
            Step::TickApprovals => self.approvals()?.tick().await,
            Step::Decide { call_id, decision } => {
                self.approvals()?
                    .decide(call_id.clone(), decision.clone())
                    .await
            },
            Step::StartRun { request, twice } => {
                let list = self.runs()?;
                if *twice {
                    let (first, second) =
                        tokio::join!(list.start(request.clone()), list.start(request.clone()));
                    first.and(second)
                } else {
                    list.start(request.clone()).await
                }
            },
            Step::RefreshRuns => self.runs()?.refresh().await,
            Step::FilterRuns { states, modes } => {
                let filter = RunFilter {
                    states: states.clone(),
                    modes: modes.clone(),
                    schedule: None,
                    origin: None,
                };
                self.runs()?.set_filter(filter).await
            },
            Step::OpenRun { context_id } => {
                let runs = self.app.runs().map_err(|e| failed(&e))?;
                let run = runs
                    .open(context_id.clone())
                    .await
                    .map_err(|e| failed(&e))?;
                self.run = Some(run);
                Ok(())
            },
            Step::AwaitRun { stream } => {
                let run = self.run_detail()?;
                Self::settle(|| run.state(), |state| stream.holds(&state.stream)).await?;
                Ok(())
            },
            Step::CancelRun => self.run_detail()?.cancel().await,
            Step::RefreshRun => self.run_detail()?.refresh().await,
            Step::CreateSchedule { request } => self.schedules()?.create(request.clone()).await,
            Step::PauseSchedule => return self.change_schedule(Change::Pause).await,
            Step::ResumeSchedule => return self.change_schedule(Change::Resume).await,
            Step::RunScheduleNow => return self.change_schedule(Change::RunNow).await,
            Step::RefreshAgents => {
                let chat = self.app.chat().map_err(|e| failed(&e))?;
                let agents = chat.agents().map_err(|e| failed(&e))?;
                self.agents = Some(Arc::clone(&agents));
                agents.refresh().await
            },
            Step::OpenConversation { context_id } => {
                let chat = self.app.chat().map_err(|e| failed(&e))?;
                let opened = chat
                    .open(context_id.clone())
                    .await
                    .map_err(|e| failed(&e))?;
                self.conversation = Some(opened);
                Ok(())
            },
            Step::StartConversation { agent } => {
                let chat = self.app.chat().map_err(|e| failed(&e))?;
                self.conversation = Some(chat.start(agent.clone()).map_err(|e| failed(&e))?);
                Ok(())
            },
            Step::AwaitConversation { stream } => {
                let conversation = self.conversation()?;
                Self::settle(|| conversation.state(), |state| stream.holds(&state.stream)).await?;
                Ok(())
            },
            Step::Attach { name, mime, size } => {
                self.conversation()?
                    .attach(name.clone(), mime.clone(), vec![7; *size])
                    .await
            },
            Step::Dictate { text } => self.conversation()?.dictated(text.clone()).await,
            Step::Edit { text } => self.conversation()?.edit(text.clone()).await,
            Step::Send => self.conversation()?.send().await,
            Step::RefreshInbox => self.inbox()?.refresh().await,
            Step::RegisterPush { provider, token } => {
                self.inbox()?
                    .register_push_token(*provider, token.clone())
                    .await
            },
            Step::Resolve { notification } => self
                .inbox()?
                .resolve(notification.clone())
                .await
                .map(|_resolution| ()),
            Step::OpenDocument { id } => {
                let documents = self.app.documents().map_err(|e| failed(&e))?;
                let view = documents.open(id.clone()).map_err(|e| failed(&e))?;
                self.document = Some(Arc::clone(&view));
                view.refresh().await
            },
            Step::SignOutFromPreferences => {
                let store: Arc<dyn SettingsStore> = Arc::new(MemoryStore::default());
                let preferences = self.app.preferences(store).map_err(|e| failed(&e))?;
                self.session()?;
                self.preferences = Some(Arc::clone(&preferences));
                preferences.sign_out().await
            },
            other => return Err(format!("{other:?} is not a feature step")),
        };
        done.map_err(|e| failed(&e))
    }

    // Why: the instance mints a schedule's id, so a change names the
    // schedule the list holds rather than one the scenario could spell.
    async fn change_schedule(&mut self, change: Change) -> Result<(), String> {
        let schedules = self.schedules()?;
        schedules.refresh().await.map_err(|e| failed(&e))?;
        let id: ScheduledJobId = schedules
            .state()
            .schedules
            .first()
            .map(|schedule| schedule.id.clone())
            .ok_or_else(|| "no schedule is listed".to_owned())?;
        let done = match change {
            Change::Pause => schedules.pause(id).await,
            Change::Resume => schedules.resume(id).await,
            Change::RunNow => schedules.run_now(id).await,
        };
        done.map_err(|e| failed(&e))
    }
}
