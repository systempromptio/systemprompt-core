# systemprompt-mobile

[![Crates.io](https://img.shields.io/crates/v/systemprompt-mobile.svg?style=flat-square)](https://crates.io/crates/systemprompt-mobile)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-mobile?style=flat-square)](https://docs.rs/systemprompt-mobile)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

The binding layer of systemprompt.io for phones: the surface the iOS and Android apps call.

The crate is annotated for UniFFI. A crate in the extension links it, adds the fork's own annotated members and builds the one library each app loads; the Swift and Kotlin that call it are generated from that library and never committed.

## Start-up order

1. On Android, the application class calls the JNI initialiser first (`android_initialiser!`). iOS has no start-up call: the core keeps the credential and this install's id in the app's Keychain (items readable after the first unlock, on this device only) and its files in the container's `Library/Application Support`.
2. The app constructs one `App` with its `AppFacts`. `Instances` has no constructor of its own: discovery obeys the cleartext policy the app states in `AppFacts`, so the instances are reached through `App::instances()`.
3. `App` starts in the background. No stream connects until the app calls `App::foreground()`; a run or conversation opened before that reports `StreamPhase::Paused` (waiting for the foreground) rather than looking stalled. The app calls `background()` and `foreground()` from its lifecycle callbacks after that.
4. `App::sign_in` gives out the sign-in; once it completes, `App::session()` gives out the session, and the feature constructors on `App` give out each admitted feature.

## Cleartext

`AppFacts.cleartext` (`CleartextPolicy { allowed_hosts }`) is the only decision on plain HTTP: Android's network security configuration does not reach the library's own sockets. A release build passes an empty policy, and every `http://` address is refused with `MobileError::CleartextRefused` before any connection, at discovery, at sign-in and for a managed lock. A debug build lists the development hosts (`10.0.2.2`, `localhost`). A client whose instance is HTTPS never follows a redirect to HTTP.

## Managed configuration

A device-management console configures the app through the platform (Android's application restrictions). The app reads the three values and passes them in unchanged as `SignInOptions.managed` (`ManagedConfig`); the core enforces them, and `App::sign_in` refuses a configuration it cannot apply with `ManagedConfigurationInvalid { fault }` before any connection:

- `default_instance`: the address the sign-in starts at, reported as `SignInSnapshot.default_instance` for the address step to offer. It obeys the cleartext policy.
- `other_instances_allowed`: when false, the app is locked to `default_instance` (`SignInSnapshot.locked_instance`), and any other address is `SignInFault::Locked`. False with no default instance is `LockWithoutInstance`.
- `pinned_manifest_key`: the default instance's manifest signing key in standard base64. It is written to the key pins before discovery, so the instance is trusted without the key-trust prompt, and no other key is ever pinned for it: a manifest signed by another key does not sync, and accepting a changed key fails as `SyncFault::PinUnwritable`. A key with no default instance is `KeyWithoutInstance`; one that is not 32 bytes of base64 is `UnreadableKey`.

## Errors

Every failure is one `MobileError` (the spec's convention); each method's possible variants are documented on its type. `Instances::discover` fails with exactly one of `InvalidAddress`, `CleartextRefused`, `Network`, `CertificateRefused`, `NotFound`, `Refused`, `VersionTooOld` or `Internal`. `SignIn::enter_address` and `restore` fail only with `CleartextRefused` or `Internal`, and report everything else in the sign-in state. A refused pairing or browser code is `SignInFault::CodeExpired`, `CodeRejected` or `RateLimited { retry_after_secs }`, and the sign-in returns to the step the person acts from (`Pairing`, or `Options`) with the fault in its phase. `SessionSnapshot.features` is the `FeatureAdmission` the applied manifest admits (`None` before the first), the value `feature_admission()` returns, so one session listener can drive navigation. `Chat::open` on a session the instance refuses to read fails with `Faulted { fault }`, the typed `FeatureFault` (with the instance's `error_key`). A certificate the platform verifier refuses is `CertificateRefused { refusal: Untrusted | HostnameMismatch | Expired | Other }` (`SignInFault::CertificateRefused` during sign-in), never `Network`; no certificate content is kept. `App::person_edit` (the `documents` slice) sends a content commit, a proposal accept or reject, a share, a trash or a move as the person, through the held UI session and never the device credential; with no held session it fails with `PersonAbsent` and sends nothing, and the instance's answer comes back as status, media type and body.

## The surface

Each object reports its machine's state as a snapshot record read with `state()`, and a change callback registered with `watch(listener)`, which returns the `FeatureWatch` that keeps it registered. The first callback carries the current state; every callback arrives on a runtime worker thread, in order. Phases and faults share one vocabulary (`FeaturePhase`, `FeatureFault`); sign-in keeps its own (`SignInPhase`, `SignInFault`). Every exported `async fn` runs on the crate's one runtime. Signing out, or a credential the instance refuses, revokes the session: every object built from it ends its streams, refuses its actions with a `CredentialRefused` phase, and its constructors answer `NotSignedIn`.

The app implements `BrowserLauncher` to present the browser sheet and hands back only the redirect address. There is no passkey parameter: the sign-in machine offers the passkey path only with an instance-side passkey ceremony, which no instance serves yet, so `SignInSnapshot.passkey_offered` is false and the app shows no passkey button. No token, credential or key crosses the boundary: the credential is sealed on the device (the Android Keystore; on iOS an item of the app's Keychain that no backup carries), and pinned manifest keys are kept as owner-only files in the app container.

The exported signatures, as the Rust declares them (the generated Kotlin and Swift follow them; `tests/unit/app/mobile` checks every line against the source):

```rust
// App (constructed first; there is no Instances without an App)
pub fn new(facts: AppFacts) -> Result<Arc<Self>, MobileError>
pub fn instances(&self) -> Arc<Instances>
pub fn check_version(&self, discovery: InstanceDiscovery) -> VersionCheck
pub fn sign_in(&self, options: SignInOptions, browser: Arc<dyn BrowserLauncher>) -> Result<Arc<SignIn>, MobileError>
pub fn session(&self) -> Result<Arc<Session>, MobileError>
pub fn signed_in_instances(&self) -> Vec<SignedInInstance>
pub fn switch_instance(&self, address: String) -> Result<(), MobileError>
pub async fn remove_instance(&self, address: String) -> Result<(), MobileError>
pub fn feature_admission(&self) -> Result<FeatureAdmission, MobileError>
pub fn foreground(&self)
pub fn background(&self)
pub fn shutdown(&self)
pub fn chat(&self) -> Result<Arc<Chat>, MobileError>
pub fn runs(&self) -> Result<Arc<Runs>, MobileError>
pub fn approvals(&self) -> Result<Arc<Approvals>, MobileError>
pub fn inbox(&self) -> Result<Arc<Inbox>, MobileError>
pub fn documents(&self) -> Result<Arc<Documents>, MobileError>
pub fn has_person_session(&self) -> bool
pub async fn person_edit(&self, edit: PersonEdit) -> Result<PersonEditAnswer, MobileError>
pub fn preferences(&self, store: Arc<dyn SettingsStore>) -> Result<Arc<Preferences>, MobileError>

// Instances
pub async fn discover(&self, address: String) -> Result<InstanceDiscovery, MobileError>
pub fn active(&self) -> Option<InstanceDiscovery>

// SignIn
pub fn state(&self) -> SignInSnapshot
pub async fn watch(&self, listener: Arc<dyn SignInListener>) -> Result<Arc<FeatureWatch>, MobileError>
pub async fn enter_address(&self, address: String) -> Result<(), MobileError>
pub async fn restore(&self, address: String) -> Result<(), MobileError>
pub async fn choose_path(&self, path: SignInPath) -> Result<(), MobileError>
pub async fn browser_redirect(&self, redirect: String) -> Result<(), MobileError>
pub async fn pairing_code(&self, code: String) -> Result<(), MobileError>
pub async fn back(&self) -> Result<(), MobileError>

// Session
pub fn state(&self) -> SessionSnapshot
pub fn appearance(&self) -> Appearance
pub async fn watch(&self, listener: Arc<dyn SessionListener>) -> Result<Arc<FeatureWatch>, MobileError>
pub async fn accept_key(&self) -> Result<(), MobileError>
pub async fn accept_changed_key(&self) -> Result<(), MobileError>
pub async fn sync(&self) -> Result<(), MobileError>
pub async fn sign_out(&self) -> Result<(), MobileError>
pub fn home(&self) -> Result<Arc<Home>, MobileError>

// Home
pub fn state(&self) -> HomeSnapshot
pub async fn watch(&self, listener: Arc<dyn HomeListener>) -> Result<Arc<FeatureWatch>, MobileError>
pub async fn refresh(&self) -> Result<(), MobileError>

// Chat, Runs, Documents (factories over the session)
pub fn agents(&self) -> Result<Arc<AgentDirectory>, MobileError>
pub fn history(&self) -> Result<Arc<ChatHistory>, MobileError>
pub fn start(&self, agent: AgentName) -> Result<Arc<ChatConversation>, MobileError>
pub async fn open(&self, context_id: ContextId) -> Result<Arc<ChatConversation>, MobileError>
pub fn list(&self) -> Result<Arc<RunList>, MobileError>
pub fn schedules(&self) -> Result<Arc<RunSchedules>, MobileError>
pub async fn open(&self, context_id: ContextId) -> Result<Arc<RunDetail>, MobileError>
pub fn list(&self) -> Result<Arc<DocumentList>, MobileError>
pub fn open(&self, id: DocumentId) -> Result<Arc<DocumentView>, MobileError>

// ChatConversation (state and watch as every object)
pub async fn edit(&self, text: String) -> Result<(), MobileError>
pub async fn dictated(&self, text: String) -> Result<(), MobileError>
pub async fn attach(&self, name: String, mime: String, content: Vec<u8>) -> Result<(), MobileError>
pub async fn detach(&self, index: u32) -> Result<(), MobileError>
pub async fn send(&self) -> Result<(), MobileError>
pub async fn stop(&self) -> Result<(), MobileError>
pub async fn retry(&self) -> Result<(), MobileError>

// ChatHistory
pub async fn refresh(&self) -> Result<(), MobileError>
pub async fn next_page(&self) -> Result<(), MobileError>
pub async fn filter_by_agent(&self, agent: Option<AgentName>) -> Result<(), MobileError>

// DocumentList: matched by name, inside a folder, page by page
pub async fn search(&self, query: Option<String>) -> Result<(), MobileError>
pub async fn open_folder(&self, folder: Option<DocumentFolderId>) -> Result<(), MobileError>

// DocumentView: the body is DocumentSnapshot.body; a resolve or reopen in flight is in settling
pub async fn comment(&self, request: CommentRequest) -> Result<(), MobileError>
pub async fn resolve_comment(&self, comment: DocumentCommentId) -> Result<(), MobileError>
pub async fn reopen_comment(&self, comment: DocumentCommentId) -> Result<(), MobileError>

// Inbox: a mark in flight is listed in InboxSnapshot.marking
pub async fn mark_read(&self, ids: Vec<NotificationId>) -> Result<(), MobileError>
pub async fn mark_all_read(&self) -> Result<(), MobileError>
pub async fn mark_seen(&self, ids: Vec<NotificationId>) -> Result<(), MobileError>
pub async fn resolve(&self, notification: NotificationId) -> Result<Resolution, MobileError>
pub async fn clear_resolution(&self, notification: NotificationId) -> Result<(), MobileError>

// FeatureWatch
pub fn cancel(&self)

// Free functions (secure_storage_check exists on iOS alone)
pub fn diagnostics() -> Diagnostics
pub fn compiled_features() -> Vec<PhoneFeatureId>
pub fn apns_device_token(token: Vec<u8>) -> String
pub fn read_pairing_scan(scanned: &str) -> Option<PairingScan>
pub fn secure_storage_check(app_id: &str) -> Result<(), MobileError>
```

## Feature flags

One per feature slice: `chat`, `runs`, `approvals`, `inbox`, `documents`, `preferences`. None is on by default.

**Layer**: App. The phone application crate: it composes the device and client slices a phone uses and depends on no server crate above the shared layer. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.
