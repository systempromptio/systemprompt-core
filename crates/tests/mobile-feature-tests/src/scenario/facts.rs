//! The facts a scenario expects: what the surfaces report and what the
//! instance holds, each read from the binding's own snapshots. This file
//! holds the sign-in, session and admission facts; `facts_runs` and
//! `facts_talk` the feature slices'.

use serde::Deserialize;
use systemprompt_identifiers::{CallId, ContextId, NotificationId};
use systemprompt_mobile::MobileError;
use systemprompt_models::notifications::PushCategory;
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ClientControl, SessionState,
};

use super::drive::Drive;
use super::words::{
    DestinationWord, FeatureWord, ProgressWord, RecordingWord, SendFaultWord, SignInFaultWord,
    SignOutWord, StepWord, SyncWord, TrustWord,
};

#[derive(Debug, Deserialize)]
#[serde(tag = "fact", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Fact {
    SignInStep {
        step: StepWord,
    },
    SignInFault {
        fault: SignInFaultWord,
    },
    /// The restoring sign-in reached `SignedIn` from the sealed credential.
    Restored,
    BrowserOpened {
        times: usize,
    },
    /// The sign-in is locked to the scripted instance, named as sign-in keys
    /// it (no trailing slash).
    LockedToInstance,
    /// The scripted instance is offered as the default instance.
    DefaultIsInstance,
    PasskeyOffered {
        offered: bool,
    },
    KeyTrust {
        trust: TrustWord,
    },
    Sync {
        sync: SyncWord,
    },
    SignedOut {
        reason: SignOutWord,
        credential_removed: bool,
        push_token_revoked: bool,
    },
    NoSession,
    Admission {
        admitted: Vec<FeatureWord>,
        disabled: Vec<FeatureWord>,
    },
    NotAdmitted {
        features: Vec<FeatureWord>,
    },
    HomeDisabled {
        features: Vec<FeatureWord>,
    },
    Pending {
        count: usize,
    },
    Decided {
        call_id: CallId,
        recording: RecordingWord,
        outcome: ApprovalOutcome,
    },
    InstanceDecisions {
        call_id: CallId,
        decisions: Vec<ApprovalDecision>,
    },
    RunStarted,
    RunsListed {
        context_ids: Vec<ContextId>,
    },
    RunFollowed {
        events: usize,
        outputs: usize,
    },
    RunState {
        state: SessionState,
    },
    Controls {
        commands: Vec<ClientControl>,
    },
    Schedule {
        paused: bool,
    },
    ScheduleFired,
    Agents {
        names: Vec<String>,
    },
    Messages {
        texts: Vec<String>,
    },
    ConversationEvents {
        count: usize,
    },
    Composer {
        text: String,
        dictated: bool,
        attachments: usize,
    },
    Attachments {
        progress: Vec<ProgressWord>,
    },
    Sent {
        texts: Vec<String>,
        attachments: Vec<usize>,
    },
    SendFault {
        fault: Option<SendFaultWord>,
    },
    Uploads {
        count: usize,
    },
    Pushes {
        count: usize,
    },
    LastPush {
        category: PushCategory,
        collapse_key: String,
    },
    LivePushTokens {
        count: usize,
    },
    PushRegistered,
    Inbox {
        notifications: usize,
        unread: i64,
    },
    Resolved {
        notification: NotificationId,
        destination: DestinationWord,
    },
    Document {
        name: String,
        comments: usize,
        body_nodes: usize,
    },
}

pub(super) fn same<T: PartialEq + std::fmt::Debug>(got: &T, want: &T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("got {got:?}, expected {want:?}"))
    }
}

pub(super) fn holds(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what()) }
}

fn features(words: &[FeatureWord]) -> Vec<systemprompt_mobile::Feature> {
    let mut all: Vec<_> = words.iter().map(|word| word.feature()).collect();
    all.sort_by_key(|feature| format!("{feature:?}"));
    all
}

impl Drive {
    pub(super) fn check(&self, fact: &Fact) -> Result<(), String> {
        match fact {
            Fact::SignInStep { step } => {
                let state = self.sign_in()?.state();
                holds(step.holds(&state.step), || {
                    format!("the sign-in is at {:?}", state)
                })
            },
            Fact::SignInFault { fault } => {
                let phase = self.sign_in()?.state().phase;
                let held = matches!(&phase, systemprompt_mobile::SignInPhase::Error { fault: got } if fault.holds(got));
                holds(held, || format!("the sign-in phase is {phase:?}"))
            },
            Fact::Restored => {
                let restored = self
                    .restored
                    .as_ref()
                    .ok_or("nothing was restored")?
                    .state();
                holds(StepWord::SignedIn.holds(&restored.step), || {
                    format!("{restored:?}")
                })
            },
            Fact::LockedToInstance => same(
                &self.sign_in()?.state().locked_instance,
                &Some(self.instance_key()),
            ),
            Fact::DefaultIsInstance => same(
                &self.sign_in()?.state().default_instance,
                &Some(self.instance_key()),
            ),
            Fact::BrowserOpened { times } => same(&self.sheet.opened(), times),
            Fact::PasskeyOffered { offered } => {
                same(&self.sign_in()?.state().passkey_offered, offered)
            },
            Fact::KeyTrust { trust } => {
                let state = self.held()?.state();
                holds(trust.holds(&state.trust), || {
                    format!("the key trust is {:?}", state.trust)
                })
            },
            Fact::Sync { sync } => {
                let state = self.held()?.state();
                holds(sync.holds(&state.sync), || {
                    format!("the sync is {:?}", state.sync)
                })
            },
            Fact::SignedOut {
                reason,
                credential_removed,
                push_token_revoked,
            } => {
                let ended = self
                    .held()?
                    .state()
                    .signed_out
                    .ok_or("the session has not ended")?;
                same(&ended.reason, &reason.reason())?;
                same(&ended.credential_removed, credential_removed)?;
                same(&ended.push_token_revoked, push_token_revoked)
            },
            Fact::NoSession => same(
                &self.app.session().map(|_| ()),
                &Err(MobileError::NotSignedIn),
            ),
            Fact::Admission { admitted, disabled } => {
                let admission = self.app.feature_admission().map_err(|e| format!("{e:?}"))?;
                same(&features_of(&admission.admitted), &features(admitted))?;
                same(&features_of(&admission.disabled), &features(disabled))
            },
            Fact::NotAdmitted { features } => features.iter().try_for_each(|word| {
                let feature = word.feature();
                same(
                    &self.construct(*word),
                    &Err(MobileError::FeatureNotAdmitted { feature }),
                )
            }),
            Fact::HomeDisabled { features: words } => {
                let home = self.home.as_ref().ok_or("home was never opened")?.state();
                same(&features_of(&home.disabled), &features(words))
            },
            _ => self.check_runs(fact),
        }
    }

    // Why: a session that has ended is no longer given out, so the one the
    // scenario held is read first and the app's current one otherwise.
    fn held(&self) -> Result<std::sync::Arc<systemprompt_mobile::Session>, String> {
        match &self.session {
            Some(session) => Ok(std::sync::Arc::clone(session)),
            None => self.app.session().map_err(|e| format!("{e:?}")),
        }
    }

    fn instance_key(&self) -> String {
        self.instance.base_url().trim_end_matches('/').to_owned()
    }

    fn construct(&self, word: FeatureWord) -> Result<(), MobileError> {
        match word {
            FeatureWord::Chat => self.app.chat().map(|_| ()),
            FeatureWord::Runs => self.app.runs().map(|_| ()),
            FeatureWord::Approvals => self.app.approvals().map(|_| ()),
            FeatureWord::Inbox => self.app.inbox().map(|_| ()),
            FeatureWord::Documents => self.app.documents().map(|_| ()),
            FeatureWord::Preferences => self
                .app
                .preferences(std::sync::Arc::new(NoStore))
                .map(|_| ()),
        }
    }
}

fn features_of(got: &[systemprompt_mobile::Feature]) -> Vec<systemprompt_mobile::Feature> {
    let mut all = got.to_vec();
    all.sort_by_key(|feature| format!("{feature:?}"));
    all
}

// Why: a resumed stream must repeat nothing and skip nothing, so the
// sequence numbers are exactly 0, 1, 2, ... up to the expected count.
pub(super) fn in_order(seqs: impl Iterator<Item = u64>, count: usize) -> Result<(), String> {
    let got: Vec<u64> = seqs.collect();
    let want: Vec<u64> = (0..count as u64).collect();
    same(&got, &want)
}

struct NoStore;

impl systemprompt_mobile::SettingsStore for NoStore {
    fn load(&self) -> Option<systemprompt_harness::client::preferences::Settings> {
        None
    }

    fn save(
        &self,
        _settings: systemprompt_harness::client::preferences::Settings,
    ) -> Result<(), systemprompt_mobile::SettingsStoreError> {
        Err(systemprompt_mobile::SettingsStoreError::Unwritable)
    }
}
