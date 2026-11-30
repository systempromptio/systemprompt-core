//! The runner: a scripted instance started from the scenario's script, the
//! phone composition built with the host's in-memory keystore through the
//! platform contract, the steps, then the facts, the request log, and no
//! unscripted request or unconsumed script.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_mobile::{
    AgentDirectory, App, Approvals, ChatConversation, DocumentView, Home, Inbox, MobileError,
    Preferences, RunDetail, RunList, RunSchedules, Session, SignIn,
};
use systemprompt_models::notifications::PushPayload;
use systemprompt_scripted_instance::ScriptedInstance;

use super::{RequestCount, Scenario};
use crate::fixture::{Sheet, app_with};

const APP_VERSION: &str = "1.0.0";
const SETTLE: Duration = Duration::from_secs(10);

/// What a scenario holds while it runs: the instance, the app, and each
/// surface it has opened so far.
pub(super) struct Drive {
    pub(super) instance: ScriptedInstance,
    pub(super) app: Arc<App>,
    pub(super) sheet: Arc<Sheet>,
    pub(super) sign_in: Option<Arc<SignIn>>,
    pub(super) restored: Option<Arc<SignIn>>,
    pub(super) session: Option<Arc<Session>>,
    pub(super) home: Option<Arc<Home>>,
    pub(super) approvals: Option<Arc<Approvals>>,
    pub(super) runs: Option<Arc<RunList>>,
    pub(super) run: Option<Arc<RunDetail>>,
    pub(super) schedules: Option<Arc<RunSchedules>>,
    pub(super) agents: Option<Arc<AgentDirectory>>,
    pub(super) conversation: Option<Arc<ChatConversation>>,
    pub(super) inbox: Option<Arc<Inbox>>,
    pub(super) document: Option<Arc<DocumentView>>,
    pub(super) preferences: Option<Arc<Preferences>>,
    pub(super) raised: Vec<Option<PushPayload>>,
}

pub(super) fn failed(error: &MobileError) -> String {
    format!("{error:?}")
}

pub(super) async fn run(scenario: &Scenario) -> Result<(), String> {
    let instance = ScriptedInstance::builder()
        .phone_script(scenario.instance.clone())
        .map_err(|e| format!("the scripted instance refused the script: {e}"))?
        .start()
        .await
        .map_err(|e| format!("the scripted instance did not start: {e}"))?;
    let version = scenario.app_version.as_deref().unwrap_or(APP_VERSION);
    let app = app_with(version).map_err(|e| format!("the app was not built: {e:?}"))?;
    let mut drive = Drive {
        instance,
        app,
        sheet: Sheet::new(),
        sign_in: None,
        restored: None,
        session: None,
        home: None,
        approvals: None,
        runs: None,
        run: None,
        schedules: None,
        agents: None,
        conversation: None,
        inbox: None,
        document: None,
        preferences: None,
        raised: Vec::new(),
    };
    for (index, step) in scenario.steps.iter().enumerate() {
        drive
            .step(step)
            .await
            .map_err(|e| format!("step {} ({step:?}): {e}", index + 1))?;
    }
    for fact in &scenario.expect {
        drive.check(fact).map_err(|e| format!("{fact:?}: {e}"))?;
    }
    drive.requests(&scenario.requests)?;
    drive.nothing_unscripted()
}

impl Drive {
    fn requests(&self, wanted: &[RequestCount]) -> Result<(), String> {
        let log = self.instance.requests();
        for want in wanted {
            let route = want.route.route();
            let got = log
                .iter()
                .filter(|record| record.route == route)
                .filter(|record| {
                    want.method
                        .as_deref()
                        .is_none_or(|method| record.method.as_str() == method)
                })
                .count();
            if got != want.count {
                return Err(format!(
                    "the instance received {got} requests on {route:?} {}, not {}",
                    want.method.as_deref().unwrap_or("(any method)"),
                    want.count
                ));
            }
        }
        Ok(())
    }

    fn nothing_unscripted(&self) -> Result<(), String> {
        let unscripted = self.instance.unscripted_requests();
        if let Some(first) = unscripted.first() {
            return Err(format!(
                "{} unscripted requests, the first {} {} ({})",
                unscripted.len(),
                first.method,
                first.path,
                first.unscripted_reason.as_deref().unwrap_or("no reason")
            ));
        }
        let streams = self.instance.unconsumed_streams();
        if !streams.is_empty() {
            return Err(format!(
                "scripted streams never served to the end: {streams:?}"
            ));
        }
        match self.instance.unconsumed_turns() {
            0 => Ok(()),
            turns => Err(format!("{turns} scripted model turns were never taken")),
        }
    }

    /// Reads `read` until `done` accepts it, or fails naming the last state.
    pub(super) async fn settle<T: std::fmt::Debug>(
        read: impl Fn() -> T,
        done: impl Fn(&T) -> bool,
    ) -> Result<T, String> {
        let waited = tokio::time::timeout(SETTLE, async {
            loop {
                let state = read();
                if done(&state) {
                    return state;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        waited.map_err(|_elapsed| format!("never reached the awaited state: {:?}", read()))
    }

    pub(super) fn sign_in(&self) -> Result<&Arc<SignIn>, String> {
        self.sign_in
            .as_ref()
            .ok_or_else(|| "no sign-in is open".to_owned())
    }

    /// The session the app gave out, held so its end can still be read.
    pub(super) fn session(&mut self) -> Result<Arc<Session>, String> {
        if self.session.is_none() {
            self.session = Some(self.app.session().map_err(|e| failed(&e))?);
        }
        self.session
            .clone()
            .ok_or_else(|| "no session was given out".to_owned())
    }

    pub(super) fn approvals(&mut self) -> Result<Arc<Approvals>, String> {
        if self.approvals.is_none() {
            self.approvals = Some(self.app.approvals().map_err(|e| failed(&e))?);
        }
        self.approvals
            .clone()
            .ok_or_else(|| "approvals did not open".to_owned())
    }

    pub(super) fn runs(&mut self) -> Result<Arc<RunList>, String> {
        if self.runs.is_none() {
            let runs = self.app.runs().map_err(|e| failed(&e))?;
            self.runs = Some(runs.list().map_err(|e| failed(&e))?);
        }
        self.runs
            .clone()
            .ok_or_else(|| "the run list did not open".to_owned())
    }

    pub(super) fn schedules(&mut self) -> Result<Arc<RunSchedules>, String> {
        if self.schedules.is_none() {
            let runs = self.app.runs().map_err(|e| failed(&e))?;
            self.schedules = Some(runs.schedules().map_err(|e| failed(&e))?);
        }
        self.schedules
            .clone()
            .ok_or_else(|| "the schedules did not open".to_owned())
    }

    pub(super) fn inbox(&mut self) -> Result<Arc<Inbox>, String> {
        if self.inbox.is_none() {
            self.inbox = Some(self.app.inbox().map_err(|e| failed(&e))?);
        }
        self.inbox
            .clone()
            .ok_or_else(|| "the inbox did not open".to_owned())
    }

    pub(super) fn run_detail(&self) -> Result<Arc<RunDetail>, String> {
        self.run.clone().ok_or_else(|| "no run is open".to_owned())
    }

    pub(super) fn conversation(&self) -> Result<Arc<ChatConversation>, String> {
        self.conversation
            .clone()
            .ok_or_else(|| "no conversation is open".to_owned())
    }
}
