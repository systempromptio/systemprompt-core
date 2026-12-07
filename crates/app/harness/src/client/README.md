# Client state machines

One state machine per feature slice. A screen renders a machine's state and
forwards actions; it holds no domain state, no cursor and no retry logic. The
machines report facts: no formatting, grouping, display sorting, field
selection or layout. This file is the brief a surface (Android, iOS, desktop)
is built from.

## Conventions every machine follows

| Concern | Rule |
|---|---|
| State | An immutable value: `Clone + PartialEq`, no secret. Read with `state()`. |
| Change callback | `cell().on_change(f)` calls `f` with the current state, then once per reported change, in order, on the task that made the change. Drop the returned `Subscription` to stop. `f` must hand the state to the UI thread and return; it must not act on the machine. `cell().watch()` gives a tokio watch receiver of the latest state, shared as an `Arc`; `on_change_shared(f)` hands `f` that shared state, and `shared()` reads it, without copying. |
| Actions | `act(Action).await`. Every action is cancel-safe: dropping the future leaves the state consistent. |
| Phase | `Phase<E = Fault>`: `Loading`, `Empty`, `Content`, `Stale { since, fault }` (data shown is from the refresh at `since`; the last one failed with `fault`, so a screen tells an unreachable instance from a failing one), `Waiting` (an action of the user is in flight), `Error(E)` (nothing to show). |
| Fault | `CredentialRefused`, `Forbidden { error_key }`, `PolicyDenied` (a `403` keyed `approval_policy_denied`: the instance's policy does not let a person allow the held call), `NotFound { error_key }`, `Limit(LimitRefusal)`, `BelowMinimumVersion`, `Network(TransportFailure)`, `Protocol(ProtocolFailure)`. A `CredentialRefused` seen by any machine signs the session out. |
| Construction | A feature machine is built from a `ClientContext` (from `Session::context()`); its constructor returns `Err(NotAdmitted(feature))` when the feature is not admitted. |
| Streams | Owned by the machine (`Run`, `Conversation`): opened, resumed after a drop from the cursor, closed in the background and resumed in the foreground, de-duplicated by sequence number. Dropping the last clone of the machine closes the stream. |
| Time | Every recorded instant comes from the injected `Clock`; streams back off under the injected `StreamPolicy`. |
| Lifecycle | The app calls `SessionAction::Foreground` / `Background` (or `Lifecycle::foreground/background`). |

## Features and admission

Cargo features of `systemprompt-harness`: `client` (core, sign-in, session),
`client-chat`, `client-runs`, `client-approvals`, `client-inbox`,
`client-documents`, `client-preferences`, `client-all`. Home exists when
at least one of chat, runs, approvals or inbox is compiled.

`admit(compiled, product, policy, modes) -> Admission`: a feature is admitted
when it is compiled in or offered as a `ProductFeature`, the phone member
policy does not disable it (approvals is hidden whenever runs is), for chat
the instance offers this surface the `Remote` mode, and for a product feature
the feature it names in `requires` (chat, for attachments or dictation) is
admitted. `Admission::features()`
(admitted), `disabled()` (compiled but hidden: draw `shell.feature_disabled`),
`missing_required()` (the instance refuses this build).

## Sign-in (`sign_in::SignIn`)

Built with `SignIn::new(SignInPlatform, SignInSettings)`. Platform traits the
binding implements: `CredentialVault` (`SealedVault` over the device
`Sealer` and a `SealedStore`), `KeyPins`, `ManagedConfiguration`,
`PasskeyAuthority` (optional; the passkey path is offered only when given),
`MemberPolicySource`, a `Clock` and the `Lifecycle`.

| Field | Type | Meaning |
|---|---|---|
| `step` | `SignInStep` | below |
| `phase` | `Phase<SignInFault>` | `Empty` before any address, `Waiting` while discovering or exchanging, `Error(fault)` when the last action failed |
| `locked_instance` | `Option<String>` | the address a managed configuration locks the app to |
| `instance` | `Option<InstanceFacts>` | address, display name, sign-in hint, attachment limits, version floors |
| `signed_out` | `Option<SignOutReason>` | why the last session ended (`UserSignedOut`, `CredentialRefused`) |

| `SignInStep` | Screen state | Leaves on |
|---|---|---|
| `EnterAddress` | `sign_in.instance.empty` | `EnterAddress(address)`, `Restore(address)` |
| `Discovering { address }` | `sign_in.instance.empty` (phase `Waiting`) | discovery answers |
| `BelowMinimumVersion { floor, running, update }` | `sign_in.instance.below_minimum_version`; `update: Option<UpdateOffer { app_id, location }>` | `Back` |
| `Options { paths }` | `sign_in.options.options`; with `signed_out == Some(CredentialRefused)`: `sign_in.options.refused_credential` | `ChoosePath(path)`, `Back` |
| `Browser { url }` | the browser sheet opened at `url` | `BrowserRedirect(url)`, `Back` |
| `Passkey { request }` | the passkey sheet with `PasskeyRequest { relying_party, challenge, allow_credentials }` | `PasskeyAnswered(PasskeyResponse)`, `Back` |
| `Pairing` | `sign_in.pairing.scanning`; after a refused code, the same screen with the fault in `phase` | `PairingCode(code)`, `Back` |
| `Exchanging { path }` | (phase `Waiting`) | the session is minted; a failed exchange returns to `Pairing` (pairing code) or `Options` (browser, passkey) with `phase == Error(fault)`; a restore whose kept credential is refused forgets it and returns to `Options` with `signed_out == Some(CredentialRefused)` |
| `SignedIn` | hand over to the session | the session signs out (back to `Options`) |

`SignInFault`: `UnusableAddress`, `NotAnInstance`, `Unreachable`, `Incompatible`,
`Locked { instance }`, `OutOfStep`, `ForeignRedirect`, `Refused`,
`CodeExpired` (the code was issued but has expired or was already used),
`CodeRejected` (the instance never issued it), `RateLimited { retry_after }`
(the instance's `Retry-After`, when it sends one),
`Passkey(NotOffered | Refused | Unreachable)`, `Vault(Unavailable | Unreadable | Write)`,
`NothingKept`. `act` returns `Some(Session)` on the action that completed a sign-in.

## Session (`session::Session`)

| Field | Type | Meaning |
|---|---|---|
| `phase` | `Phase` | `Loading` until the first answer |
| `instance` | `InstanceFacts` | as discovered |
| `user` | `Option<SessionUser { user_id, display_name, email }>` | who is signed in |
| `trust` | `KeyTrust` | `Checking`, `Prompt { offered }`, `Trusted { pinned }`, `Changed { pinned, offered }` (fingerprints) |
| `sync` | `SyncState` | `NotStarted`, `Syncing`, `Synced { at, etag }`, `Stopped(AwaitingKeyTrust \| KeyChanged \| ManagedKeyMismatch \| SignedOut \| BuildRefused { missing })`, `Failed { fault: SyncFault, last_synced }` |
| `features` | `Option<Features { admitted, disabled }>` | what the applied policy admits; `None` before the first applied manifest; the same admission the `ClientContext` holds |
| `signed_out` | `Option<SignedOut { reason, credential_removed, push_token_revoked }>` | set once the session ended |

| Action | Effect |
|---|---|
| `AcceptKey` | pins the offered key if the instance still serves it, then syncs |
| `AcceptChangedKey` | the same for a changed key |
| `Sync` | fetches and verifies the manifest; applies the policy; builds the `ClientContext` |
| `SignOut` | revokes the device's push token on the instance, removes the sealed credential, returns sign-in to `Options` |
| `Foreground`, `Background` | open or close every stream |

| Screen state | Session state |
|---|---|
| `sign_in.key_trust.prompt` | `trust == Prompt` |
| `sign_in.key_trust.changed_key` | `trust == Changed`, `sync == Stopped(KeyChanged)`; nothing new is applied || `sign_in.sync.syncing` | `sync == Syncing` |
| `sign_in.sync.error` | `sync == Failed { .. }` or `Stopped(BuildRefused { .. })` |

## Home (`home::Home`)

`Home::new(&context)` builds the admitted machines of runs, approvals, chat
and inbox and follows them. `HomeAction::Refresh`.

| Field | Type |
|---|---|
| `phase` | `Loading` while an admitted part has not loaded; `Empty` when none has anything; `Content` |
| `admitted`, `disabled` | `Vec<PhoneFeatureId>` |
| `active_runs` | `Option<Vec<SessionSummary>>`: runs not completed, failed or cancelled (`client-runs`) |
| `pending_approvals` | `Option<Vec<ApprovalView>>` (`client-approvals`) |
| `agents` | `Option<Vec<AgentCard>>` (`client-chat`) |
| `unread` | `Option<i64>` (`client-inbox`) |

`None` means the feature is absent or not loaded. Screens: `shell.home.populated`
(`Content`), `shell.home.empty` (`Empty`), `shell.feature_disabled.disabled`
(a feature in `disabled`).

## Chat (`chat`, feature `client-chat`)

`Agents`: `phase`, `agents: Vec<AgentCard>`, `refreshed_at`; action `Refresh`.
Screen `chat.agents.list`.

`History::new(&context)`: the caller's past conversations from the session
list (origin `Conversation`: never the runs a schedule started), newest first: `phase`, `agent: Option<AgentName>` (the chat filter),
`conversations: Vec<SessionSummary>`, `next_cursor`, `refreshed_at`; actions
`Refresh`, `NextPage` (nothing without a `next_cursor`), `FilterByAgent(agent)`
(`None` lists every chat; reloads from the first page). The instance's session
list takes no agent filter, so the machine keeps the matching sessions of each
page it reads: a filtered page can be shorter than the page size, or empty
with `next_cursor` still set. Each reopens with `Conversation::open` on its
`context_id`.

`Conversation::start(&context, agent)` (nothing sent yet, phase `Empty`) or
`Conversation::open(&context, context_id)` (follows the existing session;
`Err(fault)` when the instance refuses the session read).

| Field | Type | Meaning |
|---|---|---|
| `phase` | `Phase` | `Waiting` while a message is being sent |
| `agent` | `AgentName` | |
| `context_id` | `Option<ContextId>` | the session, once started |
| `events`, `cursor` | `Vec<ObservedEvent>`, `Option<SessionCursor>` | every served event in order |
| `messages` | `Vec<ChatMessage { message_id, role, text, complete, created_at, completed_at, usage, model, finish }>` | text deltas assembled per message; the times from the start and end events, and the usage, serving model and finish reason from the `step_finished` event that ended it; a `MESSAGES_SNAPSHOT` replaces them with its own (complete, carrying the same from its marks) |
| `tools` | `Vec<ToolActivity { tool_call_id, name, arguments, finished, has_result, created_at, completed_at, failed, denied, child_session }>` | arguments as served (redacted); `denied` from the `tool_denied` naming the call; the child session from the `subtask_started` naming the call; a snapshot replaces them, carrying the same from its marks |
| `subtasks` | `Vec<Subtask { child_session, tool_call_id, agent, description }>` | the sub-tasks the session started, once per child session, from `subtask_started` or a snapshot's tool-call marks |
| `transcript` | `Vec<TranscriptEntry>` | the conversation in the order it happened: `Sent { index }`, `Message { index }`, `Tool { index }` into `sent`, `messages`, `tools`. After a snapshot it is the snapshot's order (the snapshot holds the sent messages as user messages), then what followed |
| `held` | `Vec<HeldCall { call_id, tool, summary, requested_at, expires_at }>` | the session's calls waiting for a decision, from its `approval_requested` events until the matching `approval_decided`; `call_id` opens the approval (`ApprovalsAction::Open`) |
| `stream` | `StreamPhase` | `Idle`, `Connecting`, `Reconnecting { attempt }` (the connection dropped and is being resumed after the last cursor; `attempt` counts tries since the last event), `Live`, `Paused`, `Ended(Finished \| Failed(fault))` |
| `composer` | `Composer { text, dictated, attachments: Vec<Attachment { spec, state }>, message_id }` | `AttachmentState`: `Opening`, `Uploading { upload_id, sent_bytes }` (of `spec.size`), `Uploaded { upload_id, blob_ref }`, `Refused(LimitRefusal)` (carries the limit), `Failed(fault)` |
| `sent` | `Vec<SentMessage { message_id, text, attachments, at }>` | what this device sent; `attachments` holds only the completed uploads it referenced; `message_id` is the key a send and every retry of it carry |
| `sending`, `send_fault` | `bool`, `Option<SendFault>` | `Empty`, `AttachmentsUploading`, `AttachmentsRefused` (a refused or failed attachment is still in the composer), `AttachmentsAfterStart`, `Refused(fault)`, `RunFailed { message }` (a `RUN_ERROR` arrived after a message this conversation sent) |
| `stopping`, `stopped`, `control_fault` | `bool`, `bool`, `Option<Fault>` | a `Stop` in flight; the instance accepted it; it refused it |

| Action | Effect |
|---|---|
| `Edit(text)` | replaces the composer text |
| `Dictated(text)` | appends recognised text with one space between words (none before `,` `.` `;` `:` `!` `?` `)`); sends nothing |
| `Attach(AttachmentFile { name, mime, content })` | computes size and SHA-256, checks the instance's limits before any request, opens the upload, sends each part (progress after each) and completes it |
| `Detach { index }` | removes an attachment; its upload stops after the part in flight |
| `Send` | refused while an attachment uploads or a refused or failed one remains; first message: starts a `Remote` session with the completed uploads as its workspace; later: steers the session |
| `Stop` | sends the session `Cancel` once (nothing before the session exists) |
| `Retry` | with `send_fault` `Refused(_)`: sends the composer again; with `RunFailed`: re-sends the last sent message once under its `message_id` (a refusal lands in `control_fault`); otherwise, after `Ended(Failed(_))`: reopens the stream after `cursor`; otherwise nothing |

Screens: `chat.conversation.streaming` (`stream` `Connecting`/`Live` with
`transcript`), `chat.composer.attachments` (`composer.attachments`
non-empty), `chat.composer.dictating` (`composer.dictated`).

## Runs (`runs`, feature `client-runs`)

`RunList`: `phase`, `filter: RunFilter { states, modes, schedule, origin }` (`origin`: `None` lists every run, `Conversation` or `Schedule` only those), `runs`, `next_cursor`,
`start_availability: Option<ModeAvailability>` (`Available`, or `Unavailable { reason: ModeUnavailable }`; `NotEnabledOnThisInstance` when no `Remote` mode is offered; `None` before the modes are read), `starting`, `started: Option<Started(StartRemoteSessionResponse) | Refused(fault)>`,
`refreshed_at`. Actions `Refresh`, `SetFilter(filter)`, `NextPage`, `Start(request)`
(sent once while one is in flight). Screens `runs.list.filtered` and
`runs.start.start` (`start_availability`, `starting`, `started`).

`Run::open(&context, context_id)`: `phase`, `context_id`, `summary`, `events`,
`cursor`, `stream: StreamPhase`, `outputs` (the tool results, in order),
`cancelling`, `control_fault`. Actions `Refresh`, `Cancel` (sent once),
`Steer(text)`. Screens `runs.events.live` (`stream == Live`),
`runs.outputs.outputs` (`outputs`), `runs.start.cancel` (`cancelling`, then
`summary.state == Cancelled`).

`Schedules`: `phase`, `schedules`, `changing: Vec<Option<ScheduledJobId>>` (`None`
is a create), `last_change: Option<Saved(id) | Fired { schedule, run } | Refused { schedule: Option<ScheduledJobId>, fault }>` (`None` is a create),
`refreshed_at`. Actions `Refresh`, `Create(request)`, `Pause(id)`, `Resume(id)`,
`RunNow(id)`. Screen `runs.schedules.list`.

## Approvals (`approvals::Approvals`, feature `client-approvals`)

| Field | Type | Meaning |
|---|---|---|
| `phase` | `Phase` | `Waiting` while a decision is in flight |
| `pending` | `Vec<ApprovalView>` | in the instance's order; an opened call the list no longer holds stays, last, until released |
| `decided` | `Vec<DecidedApproval { call_id, view, recording, outcome, decided_by, decided_by_name, decided_at }>`, newest `decided_at` first | `Recording`: `Recorded` (this device), `DecidedElsewhere` (the recorded outcome of the client that decided first), `Expired` (decided after expiry), `TimedOut` (expired while pending) |
| `deciding` | `Vec<CallId>` | decisions in flight |
| `opened` | `Option<CallId>` | the call opened by id; kept across refreshes and read again by id when the list no longer holds it |
| `decision_fault` | `Option<(CallId, Fault)>` | the last decision or read by id that failed (`PolicyDenied` when policy refused an allow) |
| `refresh_fault` | `Option<Fault>` | the last refresh's fault, cleared by one that succeeds; `phase` is `Stale { since, fault }` over shown data until then, whatever other action runs |
| `refreshed_at` | `Option<DateTime<Utc>>` | |

Actions `Refresh`, `Open(call_id)` (from a notification; replaces the opened call), `ReleaseOpened` (forgets it), `Decide { call_id, decision }`
(sent once per call), `Tick` (reports expired pending calls). Screens
`approvals.request.pending`, `approvals.request.decided_elsewhere`
(`DecidedElsewhere`), `approvals.request.timed_out` (`TimedOut` or `Expired`),
`approvals.recent.list` (`decided`).

## Inbox (`inbox::Inbox`, feature `client-inbox`)

`phase`, `notifications` (newest first), `unread`, `unread_capped`, `next_cursor`,
`push: PushRegistration` (`Unregistered`, `Registering`, `Registered(PushTokenRegistration)`,
`Refused(PushTokenError)` (the contract refused the token; nothing was sent), `Revoked`,
`Failed(fault)`), `resolved: Option<Resolution { notification, outcome }>` (`ResolveOutcome`:
`Leads(Destination)` or `Failed(fault)` when the feed read it needed failed; `Destination`:
`Run(ContextId)`, `Approval(CallId)`, `Document(DocumentId)`, `Feed`, `Unknown`),
`marking: Vec<Marking { action, ids }>` (marks in flight; `MarkAction`: `Read`, `AllRead`,
which names the unread notifications held when sent, `Seen`), `action_fault:
Option<MarkFault { marking, fault }>` (the last mark that failed, cleared by one that
succeeds), `refreshed_at`. Actions `Refresh`, `NextPage`, `MarkRead(ids)`,
`MarkAllRead`, `MarkSeen(ids)`, `Resolve(id)` (`Inbox::resolve` answers the
`Resolution` too), `ClearResolution(id)` (forgets the resolution when it is that
notification's), `RegisterPushToken(PushTokenOffer { provider, token, client })`
(registering again replaces the device's one live token), `RevokePushToken`. Screen `inbox.feed.list`.

## Documents (`documents`, feature `client-documents`)

`DocumentList`: `phase`, `query`, `folder: Option<DocumentFolderId>` (the folder open;
`None` is the top level), `folders`, `documents`, `next_cursor`, `people: Vec<DrivePerson>`
(the owners named by the listing, as the instance's people lookup names them),
`people_fault`, `refreshed_at`; actions `Refresh`, `Search(query)`,
`OpenFolder(folder)` (lists inside it from the first page), `NextPage` (appends
the page after `next_cursor`; nothing without one). Screen `documents.list.list`.

`Document::new(&context, id)`: `phase`, `id`, `detail: Option<DriveDetail>`,
`body: Option<DocumentBody { revision_id, format, nodes: Vec<BodyNode { node, text }> }>`
(the head revision's outline, one node per block; a comment anchors on `node`),
`comments` (the thread; a reply names its parent), `people` (owner, head author
and comment authors with their names), `people_fault`, `commenting`, `comment_fault`,
`settling: Vec<CommentChange { comment_id, reopen }>` (resolves and reopens in flight),
`settle_fault: Option<CommentChangeFault { change, fault }>`, `refreshed_at`; actions
`Resolve(comment_id)`, `Reopen(comment_id)` (once per comment while in flight; the
answer replaces the comment), `Refresh`, `Comment(CommentRequest)` (sent once while one
is in flight). Screen `documents.document.with_comments`.

## Preferences (`preferences::Preferences`, feature `client-preferences`)

`Preferences::new(&context, session, store: Arc<dyn PreferenceStore>)`: `phase`,
`settings: Settings { theme: ThemeChoice (System | Light | Dark), notifications }`,
`diagnostics: Diagnostics { harness_version, instance, admitted }`, `save_failed`,
`signing_out`. Actions `SetTheme(choice)`, `SetNotifications(on)`, `SignOut`.
Screen `preferences.settings.overview`.

## Screen states no machine produces

| Screen state | Why |
|---|---|
| `shell.home.large_text` | a text size, drawn by the platform from the same `Content` state |
| `shell.home.second_brand` | brand and theme come from the appearance surface, not a state machine |
| `chat.composer.dictating` while recognition runs | the recogniser is the platform's; the machine knows the text once it lands (`composer.dictated`) |
| the instances and devices of `preferences.settings.overview` | the machine knows the signed-in instance only; no route lists the user's devices |
