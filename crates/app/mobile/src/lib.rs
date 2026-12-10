//! `systemprompt-mobile` — the binding layer for phones.
//!
//! The one surface the iOS and Android apps call, annotated for the binding
//! generator. A crate in the extension links this one, adds the fork's own
//! annotated members and builds the library each app loads; the Swift and
//! Kotlin that call it are generated from that library and never committed.
//!
//! The app constructs one [`App`] with its [`AppFacts`]. It owns the
//! lifecycle ([`App::foreground`], [`App::background`], [`App::shutdown`]),
//! the device slice, the known [`Instances`] and, once someone has signed
//! in, the signed-in sessions, one per instance with one active.
//! [`App::sign_in`] gives out the sign-in by the three paths and
//! [`App::session`] the active session, with home and the instance's
//! appearance; [`App::signed_in_instances`], [`App::switch_instance`] and
//! [`App::remove_instance`] manage the instances signed in to. [`App::agents`]
//! gives the instance's agent registry to anyone signed in, with or without
//! chat. [`App::model_choices`] lists the models the instance serves the
//! caller. [`App::instance_access`] gives a Rust host the address and bearer a
//! member's declared client calls are made with. [`App::check_version`]
//! compares the app's version with an instance's minimum. [`fn@diagnostics`]
//! and [`compiled_features`] are free functions. Every exported `async fn`
//! runs on the one runtime in [`runtime`]; its documentation states how a
//! change callback reaches the app. Every failure crosses the boundary as a
//! [`MobileError`]. No token, credential or key type crosses the generated
//! binding, and no exported call returns one.
//!
//! On Android the binding library defines its JNI start-up entry with
//! `android_initialiser!`, which exists only on Android targets (see
//! `platform::android`). iOS needs no start-up call: the device slice is the
//! app's Keychain and container (see `platform::ios`), and
//! `platform::ios::secure_storage_check`, compiled on iOS alone, proves the
//! Keychain keeps and returns an item. [`apns_device_token`] and
//! [`read_pairing_scan`] read the two inputs the operating system hands the
//! app.
//!
//! # Feature flags
//!
//! One per feature slice: `chat`, `runs`, `approvals`, `inbox`,
//! `documents`, `preferences`. Each adds its slice to
//! [`compiled_features`]; none is on by default. `remote` adds the phone
//! side of remote control: the paired-desktop model and the desktop link.
//! `brain` and `governance` add surfaces a Rust host drives, outside the
//! generated binding and outside the phone member policy: `App::brain` (the
//! facts and proposals as the brain screen's models) and `App::governance`
//! (the person's governance decisions).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod address;
mod agents;
mod app;
mod appearance;
#[cfg(feature = "approvals")]
mod approvals;
#[cfg(feature = "brain")]
mod brain;
mod calls;
#[cfg(feature = "chat")]
mod chat;
mod diagnostics;
#[cfg(feature = "documents")]
mod documents;
mod error;
mod features;
#[cfg(feature = "governance")]
mod governance;
#[cfg(feature = "inbox")]
mod inbox;
mod instances;
pub mod lifecycle;
#[cfg(feature = "remote")]
mod model;
mod model_choices;
pub mod platform;
#[cfg(feature = "preferences")]
mod preferences;
#[cfg(feature = "remote")]
mod remote;
#[cfg(feature = "runs")]
mod runs;
pub mod runtime;
mod session;
mod sign_in;

pub use address::{AppBuild, CleartextPolicy, CleartextPolicyFault, InstanceAddress};
pub use agents::{
    AgentDirectory, AgentDirectoryListener, AgentDirectorySnapshot, AgentProfile, AgentSkillProfile,
};
pub use app::{
    App, AppFacts, ManagedConfig, ManagedConfigFault, MobilePlatform, PersonSignIn, ProductFeature,
    SignInOptions, SignedInInstance, VersionCheck, compiled_features,
};
pub use appearance::{Appearance, AppearanceSource, InstanceThemeMode};
#[cfg(feature = "approvals")]
pub use approvals::{
    AbsolutePath, ApprovalDecision, ApprovalOutcome, ApprovalSession, ApprovalView, Approvals,
    ApprovalsListener, ApprovalsSnapshot, CallId, DecidedApproval, DecisionFault, HeldTarget,
    KindSwitch, NetworkDestination, PathAccess, PolicyWidening, ProposedApprovalDefault, Recording,
    SettingsProposal, TopicFollow,
};
#[cfg(feature = "brain")]
pub use brain::Brain;
pub use calls::InstanceAccess;
#[cfg(feature = "chat")]
pub use chat::{
    AttachmentProgress, Chat, ChatArtifact, ChatContextRef, ChatConversation, ChatDeskDecision,
    ChatDeskRequest, ChatHistory, ChatHistoryListener, ChatHistorySnapshot, ChatPermitReply,
    ChatPlan, ChatQuestion, ChatQuestionItem, ChatQuestionOption, ChatReasoning, ChatReference,
    ChatSendFault, ChatTodo, ChatToolOutput, ChatWidening, ComposerAttachment, ComposerSnapshot,
    ConversationChange, ConversationListener, ConversationSnapshot, ConversationStatus,
    PastConversation, TranscriptItem,
};
pub use diagnostics::{Diagnostics, diagnostics};
#[cfg(feature = "documents")]
pub use documents::mine::{PersonDocumentEvent, PersonDocumentFollow, PersonDocumentListener};
#[cfg(feature = "documents")]
pub use documents::{
    CommentSettleFault, DocumentList, DocumentListListener, DocumentListSnapshot, DocumentListener,
    DocumentScope, DocumentSnapshot, DocumentUpload, DocumentView, Documents, PersonEdit,
    PersonEditAnswer, PersonEditStepUp, RestoredRevision, UploadProgressListener,
};
pub use error::{Limit, MobileError, SignInRefusal};
pub use features::{
    COALESCE, Coalescer, FeatureAdmission, FeatureFault, FeaturePhase, FeatureWatch,
};
#[cfg(feature = "documents")]
pub use systemprompt_client::PageView;
pub use systemprompt_device::protocol::origin::DebugCleartextHosts;
#[cfg(feature = "documents")]
pub use systemprompt_models::documents::client::{
    ContentFormat, DocumentBytes, DriveAccess, DriveAccessRequest, DriveCreated, DriveGrant,
    DriveGrantMade, DriveInvite, DriveInviteMade, DrivePublicLink, DrivePublicLinkMade,
    EditOutcome, EditRequest, RenderedPage,
};
#[cfg(feature = "documents")]
pub use systemprompt_models::documents::{AccessLevel, AccessRequestStatus};
// Why: a host matches a network fault's failure, and a test builds one.
#[cfg(any(feature = "chat", feature = "runs"))]
pub use features::{SessionEvent, StreamPhase};
#[cfg(feature = "governance")]
pub use governance::{Governance, GovernanceSnapshot};
#[cfg(feature = "inbox")]
pub use inbox::{
    Inbox, InboxListener, InboxSnapshot, MarkFault, PushState, PushTokenRefusal, Resolution,
    ResolutionOutcome,
};
pub use systemprompt_client::TransportFailure;
// Why: a Rust host names the provider it registers a token with, matches
// where a resolved notification leads, and opens a notification by its id.
pub use instances::{AppRelease, InstanceDiscovery, Instances};
pub use lifecycle::{AppState, Lifecycle};
#[cfg(feature = "remote")]
pub use model::{
    PairedApproval, PairedAsk, PairedBackground, PairedBackgroundItem, PairedBackgroundKind,
    PairedBlock, PairedCache, PairedChoice, PairedCompaction, PairedCompactionReason,
    PairedContext, PairedCounts, PairedDiffFile, PairedEvent, PairedFileChange, PairedModel,
    PairedOutcome, PairedPermission, PairedPrompt, PairedQuestion, PairedQuestionStatus,
    PairedReply, PairedReportSource, PairedReportState, PairedRoute, PairedRow, PairedSession,
    PairedSettle, PairedStatus, PairedSubagentState, PairedTodo, PairedTodoStatus, PairedTokens,
    PairedTool, PairedToolStatus, PairedTurn, PairedTurnStatus, PairedUsage, paired_label,
    paired_route,
};
pub use model_choices::ModelChoice;
pub use platform::{PairingScan, apns_device_token, read_pairing_scan};
#[cfg(feature = "preferences")]
pub use preferences::{
    Preferences, PreferencesListener, PreferencesSnapshot, SettingsStore, SettingsStoreError,
    SupportFacts,
};
#[cfg(feature = "remote")]
pub use remote::{
    DesktopLink, DesktopPairing, DesktopVault, EVENTS_PATH, KeptDesktop, LinkEvent, LinkFault,
    LinkFuture, MemoryDesktopVault, PAIRING_KEY, PairingRefusal, PairingRejection, PersonToken,
    PhoneRelayEnd, PhoneRelaySocket, REQUEST_PATH, RelayAccess, RelayClaim, RelayClaimed,
    RelayDesktopLink, RelayRefusalBody, RemoteAnswer, RemoteConnection, RemoteControl, RemoteFault,
    RemoteListener, RemotePhase, RemoteRefusal, RemoteRequest, RemoteSignal, RemoteSnapshot,
    SealedDesktopVault, WebRelay, read_desktop_pairing, relay_remote_control,
};
#[cfg(feature = "runs")]
pub use runs::{
    RunDetail, RunDetailListener, RunDetailSnapshot, RunList, RunListListener, RunListSnapshot,
    RunSchedules, RunSchedulesListener, RunSchedulesSnapshot, RunStart, Runs, ScheduleOutcome,
    ScheduleWeekRuns, WeekRun, WeekRunsSnapshot, week_runs_of,
};
pub use session::{
    Home, HomeListener, HomeSnapshot, KeyTrust, PersonEnded, PersonSessionState, Session,
    SessionListener, SessionSnapshot, SessionUser, SignedOut, SyncFault, SyncState, SyncStop,
};
pub use sign_in::{
    AttachmentLimits, BrowserLauncher, InstanceFacts, PasskeyFailure, PasskeyRequest, SignIn,
    SignInFault, SignInListener, SignInPath, SignInPhase, SignInSnapshot, SignInStage, SignInStep,
    SignOutReason, UpdateOffer, VaultFailure, VersionFloors,
};
// Why: the phone shell names the records it draws a conversation, a run and
// a schedule from, matches their states and modes, and builds the requests
// it starts a run or a schedule with.
// Why: a Rust host draws the brain from its screen models and acts on it
// with the machine's own actions.
#[cfg(feature = "brain")]
pub use systemprompt_harness::client::brain::{BrainAction, BrainState, WriteOutcome};
#[cfg(feature = "chat")]
pub use systemprompt_harness::client::chat::{
    AttachmentSpec, ChatMessage, HeldCall, SentMessage, Subtask, ToolActivity,
};
#[cfg(feature = "inbox")]
pub use systemprompt_harness::client::inbox::Destination;
#[cfg(feature = "runs")]
pub use systemprompt_harness::client::runs::RunFilter;
#[cfg(feature = "inbox")]
pub use systemprompt_identifiers::NotificationId;
#[cfg(feature = "runs")]
pub use systemprompt_identifiers::ScheduledJobId;
#[cfg(any(feature = "chat", feature = "runs"))]
pub use systemprompt_identifiers::{AgentName, ContextId};
#[cfg(any(feature = "chat", feature = "runs"))]
pub use systemprompt_models::agui::{
    AgUiEvent, AgUiEventType, CustomPayload, MessageRole, ToolCallResultPayload,
};
#[cfg(feature = "inbox")]
pub use systemprompt_models::notifications::PushProvider;
#[cfg(feature = "runs")]
pub use systemprompt_models::sessions::{
    CreateScheduleRequest, ExecutionMode, ModeAvailability, ModeUnavailable, RemoteIsolation,
    RepositoryCheckout, ScheduleCadence, ScheduleDetail, SchedulePauseReason, ScheduleState,
    ScheduleSummary, SessionState, SessionSummary, StartRemoteSessionRequest,
    StartRemoteSessionResponse, WorkspaceSource,
};

uniffi::setup_scaffolding!();
