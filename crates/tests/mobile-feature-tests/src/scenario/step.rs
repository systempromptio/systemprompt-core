//! One step of a scenario: an action taken through `systemprompt-mobile`'s
//! public surface, or an act of the scripted instance between them.

use serde::Deserialize;
use systemprompt_identifiers::{AgentName, CallId, ContextId, DocumentId, NotificationId};
use systemprompt_models::notifications::{Notification, PushCategory, PushProvider};
use systemprompt_models::sessions::{
    ApprovalDecision, CreateScheduleRequest, ExecutionMode, SessionState, StartRemoteSessionRequest,
};

use super::facts::Fact;
use super::words::{ManagedWord, PathWord, StreamWord};

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Step {
    /// The browser flow to the end, the first key trusted, the app in the
    /// foreground: what every scenario after sign-in starts from.
    SignedIn,
    /// A sign-in under the managed configuration, when one is named.
    OpenSignIn {
        #[serde(default)]
        managed: Option<ManagedWord>,
    },
    /// The instance's own address unless `address` names another.
    EnterAddress {
        #[serde(default)]
        address: Option<String>,
    },
    ChoosePath {
        path: PathWord,
    },
    /// Follows the address the browser sheet was opened with and hands the
    /// redirect back, as the system sheet does.
    FollowBrowser,
    PairingCode {
        code: String,
    },
    /// A fresh sign-in on the same app restores the sealed credential.
    Restore,
    AcceptKey,
    AcceptChangedKey,
    Sync,
    SignOut,
    Foreground,
    Background,
    RotateKey,
    RefuseCredentials,
    /// The instance raises a notification; the push stub records a push
    /// when no session stream is open.
    Raise {
        notification: Box<Notification>,
        category: PushCategory,
        collapse_key: String,
    },
    RefreshHome,
    RefreshApprovals,
    OpenApproval {
        call_id: CallId,
    },
    /// The approvals' clock reads now: a call past its expiry is shown
    /// timed out.
    TickApprovals,
    Decide {
        call_id: CallId,
        decision: ApprovalDecision,
    },
    StartRun {
        request: StartRemoteSessionRequest,
        #[serde(default)]
        twice: bool,
    },
    RefreshRuns,
    FilterRuns {
        #[serde(default)]
        states: Vec<SessionState>,
        #[serde(default)]
        modes: Vec<ExecutionMode>,
    },
    OpenRun {
        context_id: ContextId,
    },
    AwaitRun {
        stream: StreamWord,
    },
    CancelRun,
    RefreshRun,
    CreateSchedule {
        request: CreateScheduleRequest,
    },
    PauseSchedule,
    ResumeSchedule,
    RunScheduleNow,
    RefreshAgents,
    OpenConversation {
        context_id: ContextId,
    },
    StartConversation {
        agent: AgentName,
    },
    AwaitConversation {
        stream: StreamWord,
    },
    /// Attaches `size` bytes under `name` and `mime`, as the picker hands
    /// them over.
    Attach {
        name: String,
        mime: String,
        size: usize,
    },
    /// Text the platform's recogniser supplied.
    Dictate {
        text: String,
    },
    Edit {
        text: String,
    },
    Send,
    RefreshInbox,
    RegisterPush {
        provider: PushProvider,
        token: String,
    },
    Resolve {
        notification: NotificationId,
    },
    OpenDocument {
        id: DocumentId,
    },
    SignOutFromPreferences,
    /// Facts that must hold at this point, before the steps after it.
    Check {
        facts: Vec<Fact>,
    },
}
