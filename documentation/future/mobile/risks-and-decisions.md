# Risks and decisions

## 1. What was verified, and what was not

The core side of M0, M1 and M2 has been built and its tests run. The Android app has run on an emulator against the scripted instance (sign-in and home; approvals and runs in progress), and the template has booted a real instance on this core. No app has run on a real phone. Since 2026-11-30 the iOS Rune phone runs on the simulator (template `0a5c04a8`). State as of 2026-11-29; the Status table in `README.md` carries the detail.

**Confirmed by building, 2026-11-27:** UniFFI 0.33 proc-macro mode compiles the first surface (an object with an async method, records, one error enum) for the three Android targets with cargo-ndk. The iOS targets and async listener callbacks were proven on the iOS simulator on 2026-11-30 (template `e79f479a`, `0a5c04a8`; `BindingSmokeTests`).

**Read in core** (`future` at `2b7e8dd3d`): everything in `architecture/01-current-state.md`.

**Read on the vendors' own pages, 2026-11-26:**

| Fact | Status |
|---|---|
| Custom apps are offered to organisations the publisher names, through Apple Business Manager or Apple School Manager; they pass App Review; the organisation distributes by device management or redemption codes | Confirmed |
| TestFlight: up to 10,000 external testers; up to 100 internal; external builds are reviewed | Confirmed |
| TestFlight build lifetime (commonly cited as 90 days) | **Not confirmed** on the page read |
| Enterprise program: employees only; 100 or more employees; a legal entity; a verification interview; 299 USD a year | Confirmed |
| Ad hoc device cap per year | **Not confirmed**; the page did not load its text |
| Web distribution in the EU: EU users only; authorisation with financial or scale criteria; notarisation; a 5% commission | Confirmed |
| Android developer verification: in force from 30 September 2026 in four countries for participating stores; direct sideloading not yet covered; worldwide for all apps on certified devices in 2027 | Confirmed |
| A verification path for developers outside the public store, with registration of package names and signing keys; an advanced flow and the debug bridge remain for unverified installs; managed-store enterprise apps exempt | Confirmed |
| Managed private apps: published to an organisation's own store, account created for the organisation at no fee | Confirmed (support page) |

**From search summaries only, not read at source:** the desktop window toolkit's phone status (requests closed as not planned; a third-party port in early development); the binding generator's current version and feature set.

**Assumed:** that the pinned binding generator supports every listed target and async listener callbacks as specified; that each host adapter with a permission hook can pause and resume a run; that hosted macOS runners can run the simulator UI tests and hosted Linux runners the emulator UI tests within reasonable time.

M0-A1 closes the unconfirmed and assumed items.

## 2. Risks

| # | Risk | Why it matters | Mitigation |
|---|---|---|---|
| 1 | iOS cannot be self-hosted | The stated preference was to avoid the store | The chosen route is private and never listed; the limits are stated to installs up front; an enterprise membership remains possible for a customer that has one |
| 2 | A customer without Apple Business Manager | The chosen iOS route does not reach them | Beta channel for a bounded group; otherwise that customer's own enterprise membership |
| 3 | App Review refuses or delays | Custom apps and external beta builds are reviewed; a client for a private server can be hard to demonstrate | A review account and sample data on the reference instance; review notes kept with the packaging |
| 4 | Android verification widens | Self-hosted installs would be blocked for an unregistered publisher | Register the publisher, package names and signing keys before the worldwide date |
| 5 | Push credentials per instance | An instance whose app is published by someone else has no credentials and gets no push | Documented; the app works without push; a relay is the alternative that was declined |
| 6 | Push payload leakage | Notification content would pass through third parties | The payload carries an id and a category only; reviewed; asserted in scenario 17 |
| 7 | The approval step is new authorization surface | A flaw lets the wrong person, or no one, allow a tool | Owner only; timeout denies; first decision wins; policy before people; independent review; property tests |
| 8 | Hosts that cannot pause | A run could be executed permissively without anyone deciding | Refused at queue time; never downgraded silently |
| 9 | Two apps drift apart | Each screen is written twice | One brief per screen group; a shared screen-and-state list; scenarios must pass on both; the tour side by side |
| 10 | Behaviour leaks into the apps | Fixes would need making three times | State machines in Rust hold all domain state and stream handling; a lint rule against networking, token handling and cursor logic in app code |
| 11 | Binding generator limits | An unsupported construct forces a redesign of the surface | M0 confirms the pinned version; the surface is small; M2 wave A proves async and listeners before the surface is filled in |
| 12 | Secrets across the boundary | A token exposed to the native side can be logged or leaked | No secret type is exported; reviewed; a gate on the surface |
| 13 | Runner time and reliability | Simulator and emulator tests are slow and can be unstable | UI tests only at stage gates; scenarios through the core catch most defects first; a repeating failure gets its own lane |
| 14 | Dependence on harness stages | M2 needs the device crate in core; M3's assets need the brand and theme data | M1 needs nothing and starts first; M3-C7 can begin from the schema before harness S5. Amended 2026-11-29: the theme data lands early as S5-C2a (front-end F1a), and Android screens depend on front-end F2 and F5 |
| 15 | Three languages to maintain | More skills and tooling in the template and every install | Core stays Rust; the apps hold presentation only; structure and lint rules are the same shape on both |
| 16 | Phones cannot take contributed screens | The desktop's mount-point model does not carry over | Stated plainly; forks edit their native code; three generic server-driven layouts are proposed (open decision O1) |
| 18 | The Android TLS verifier needs the JVM | The HTTP client verifies certificates through the platform; on Android that fails at the first HTTPS request unless the library was initialised with the JVM and an application context, and its Kotlin component is packaged in the app | The extension's binding library exports one JNI initialiser that the application class calls before anything else; an instrumented test makes a request |
| 17 | Signing secrets in release workflows | A leaked key lets someone ship as the publisher | Secrets only in release environments; push runs unsigned; each publisher holds its own |

## 3. Decisions taken

| # | Decision | Alternative declined |
|---|---|---|
| M1 | A phone uses the `Remote` execution mode only: sessions it starts run in the instance's sandbox. It sees, steers and approves sessions in every mode, because the instance records them all | Running the runtime on a phone |
| M2 | A shared Rust core with SwiftUI and Jetpack Compose. **Reversed for Android on 2026-11-29:** Android screens are drawn by Rune from the shared `ui-views` crate, Kotlin is a thin host; iOS is gated (front-end F-D4, F-D5, [`../frontend/risks-and-decisions.md`](../frontend/risks-and-decisions.md)). **iOS reversed on 2026-11-30:** Rune draws iOS too; one phone shell, `crates/ui-phone` (F-D27). **2026-12-01:** Compose is deleted and the Android host mounts `ui-phone`; `ui-views` no longer carries a phone shell once request R5 lands | One cross-platform UI codebase; a Rust-only UI on an early phone port of the desktop toolkit |
| M3 | iOS through custom apps and the beta channel; Android as a self-hosted APK | Enterprise in-house per install; a web app on iOS; supporting every route |
| M4 | Each instance sends its own push | A relay operated centrally; no push |
| M5 | One new core crate, `systemprompt-mobile`, annotating the shared surface; everything else extends existing crates | Annotating existing crates directly, which would make them depend on the binding generator |
| M6 | No new host; the existing iOS and Android client ids identify the apps | A host variant per platform |
| M7 | Register as a verified Android developer now | Rely on sideloading staying uncovered |
| M8 | Pairing reuses the existing device-link exchange, shown as a QR code | A new pairing protocol |
| M9 | Server-sent events only | Adding a WebSocket transport |
| M10 | Push payload carries no content | Rich notifications with server-supplied text |
| M11 | A timed-out approval is denied | Allow on timeout; wait forever |
| M12 | Evidence on a real Mac by an attached agent session; hosted runs store nothing | Stored artefacts from hosted runs |
| M13 | Generated Swift and Kotlin are build outputs, not committed | Committing bindings in core or the template |
| M14 | The shared client layer is state machines (stream reduction and resume, the approval queue, notification routing), used by the desktop and both phones. Each surface shapes its own screens. **Amended 2026-11-29:** the state machines stay; screens are now shared Rune view functions in `ui-views`, laid out by size class; a fork redraws in its own `ui-views` | Screen-shaped models in core, which would have fixed every surface's layout and needed a core change for a fork to redraw a screen. Sharing the Rust layer with the web console, which is rendered on the server and needs only the stream |
| M18 | The final binding library is built by a crate in the extension, so a fork can expose its own Rust logic to Swift and Kotlin | Building it from a core crate |
| M15 | Every feature (chat, runs, approvals, inbox, documents, preferences) is an opt-in slice: chosen at build, switchable by the instance, with navigation built from what is admitted | A fixed feature set |
| M16 | No administration on the phone; settings are the user's own preferences only | Admin and governance screens on the phone |
| M17 | The full feature set is the scope; there is no reduced first cut | Shipping a subset first |
| M19 | Dictation is on-device speech recognition into the composer; no audio leaves the phone | A voice conversation mode; a network speech service |
| M20 | Camera, photo and file attachments use the instance's existing upload routes, with its limits | A separate attachment service |
| M21 | Schedules are part of the runs feature on the phone | A separate feature |

## 4. Decisions still open

| # | Decision | Recommendation | Needed by |
|---|---|---|---|
| O1 | Whether to include three generic server-driven layouts (list, detail, form) so a new instance capability can appear on phones without an app release | Yes, but after M5: it is new scope | After M5 |
| O2 | The default approval timeout | Fifteen minutes, configurable per instance | M1 | A phone uses the `Remote` execution mode only: sessions it starts run in the instance's sandbox. It sees, steers and approves sessions in every mode, because the instance records them all | Running the runtime on a phone |
| O3 | The reference app's name and icon. The bundle identifier and package name are taken as `io.systemprompt.mobile` | From the owner | M0 |
| O10 | A push token belongs to its latest registrant: registering a token another device holds removes that row, across users too (a phone that changes hands). Review M1-C1 asked for a refusal across users instead; that would strand a shared phone whose previous user never signed out | Keep; a token is a secret only the device and its provider hold | Owner's word, before M3 |
| O6 | `/v1/bridge/latest` and `/v1/bridge/download/android` answer without a credential when an Android client is declared, because a phone with no app has no credential. Implemented this way in M1-B4 | Keep. Both follow-ups review M1-C3 named are built: the feed and the download draw their own rate (5 a second per caller, scope `bridge_release`, keyed by address for a caller with no credential) instead of the gateway budget, and an anonymous caller whose release does not resolve reads one fixed 404 (`app_download_unavailable`) that names no repository, tag prefix or version window | Owner's word, before M4 |
| O7 | A phone names its device with the header `x-systemprompt-device-fingerprint`. It is a bearer value checked against the caller's own enrolled devices, not proof of possession; the principal carries no device identity today. Implemented this way in M1-B2 | Keep for M1; bind the device into the token when the principal gains a device identity | Owner's word, before M2 |
| O8 | APNs sends a background push only (no alert), because the payload carries nothing else (M10). iOS may throttle background pushes, which would delay approval prompts | Measure on a device in M3; if throttled, send an alert with fixed local text and still no server content | Owner's word, before M3 |
| O9 | Push is suppressed when the recipient has any live stream on that replica, including a web tab, so an open browser can silence the phone | Keep for M1; narrow to streams from the same device once streams carry a device identity | Owner's word, before M3 |
| O11 | The provisional Remote limits, set so the runtime could be built and tested: 2 sessions per user, 8 per node, a 30 minute wall clock, a 15 minute approval timeout (O2), 256 processes and 2 GiB of memory per session | These are placeholders, not recommendations; the per-user and per-node limits and the default `RemoteIsolation` are reserved to the owner (harness S4) | Owner's word, before Remote is on by default |
| O12 | Passkey sign-in on the phone. The app offers browser sign-in and pairing; the instance has no passkey ceremony a phone could call | Build the instance-side ceremony as a server feature if wanted; the app side is small | Owner's word |
| O4 | Who holds the developer accounts and signing secrets for the reference app | The maintainers; each install its own | M0 |
| O5 | Whether tablets get an adapted layout | Not in these stages; the phone layout runs on them | After M5 |

## 5. Where the build departs from the specification (2026-11-29)

Each of these is open. None is hidden by a passing test.

| # | Departure | Consequence | What closes it |
|---|---|---|---|
| D1 | The Remote role makes its model calls itself, holding a narrow purpose-bound token, instead of the server making them in its own process over the role's control wire | A credential exists inside the sandbox. Remote is therefore **off by default** | Model calls moved into the server's process; then the role holds no credential |
| D2 | The Linux sandbox sets no disk-size limit and no PID namespace. Processes are bounded by cgroup count and signals are scoped | A session can fill its workspace volume; process ids of the node are visible | A quota on the workspace and a PID namespace in the sandbox backend |
| D3 | Remote needs a delegated cgroup. The development machine has none | A real Remote session has not run end to end. What is proven is the route tests and sandbox conformance (19 of 19) | A run on a node with a delegated cgroup (a rootless delegated slice under the user's systemd is the first thing to try) |
| D4 | Passkey sign-in is absent (O12) | Sign-in is browser or pairing only | O12 |
| D5 | The first security review of Remote, the record and approvals (harness S4-D1, S4-D2; M1-C2) failed with 5 blockers | All ten findings are fixed and their shards pass. An independent re-review on 2026-11-29 rated nothing high and six medium: the governance re-check evaluates the role's label and title instead of the real call input; it fails open, unlogged, when no governance engine is provided; the start-up sweep runs beside route serving and can revoke a session started meanwhile; the sweep leaves a crashed session's cgroup leaf; the role's purpose-bound token is refused only on session routes; a checkout clone has no timeout or size bound | A follow-up fix lane (harness S4-D1F2) for the six |
| D6 | A second brand has not been built | Tour state 20 is excepted | Harness S5 |
| D7 | Three faults in the approvals client surface, found by the Android app: a request opened by id is dropped by the next refresh when the list no longer holds it; a stale phase does not say why the refresh failed; a refusal by policy at decision time answers with the generic forbidden key | The app works around the first and cannot distinguish the other two | **Closed in core** at `d396c5fa53` (`lane/m-ap1`): fixes in the client state machine and a distinct `approval_policy_denied` key. The app uses them on the template's integration branch |
| D8 | The chat client surface is short of what the screens need, found by the Android app: no stop; no link from a tool call to its approval; no retry; attachments are described but never uploaded, and a refused attachment is recorded as sent; messages and tool activity arrive as two lists, not one ordered transcript; message snapshots are ignored; dictated text is joined without spacing; a failed open has no typed fault; no history; admission is not tied to Remote | Chat on Android draws tool activity in a block under all messages and offers no stop or approval link. It reads as a prototype until this lands | **Closed in core** at `d396c5fa53` (`lane/m-ch1`): one ordered transcript, stop, retry, real uploads, history, held calls linked to approvals. The app draws them on the template's integration branch |
| D9 | The runs client surface has no Reconnecting phase, does not say why Remote is unavailable, and a refused schedule carries no schedule id | The reconnecting state is not reached or captured; the start screen cannot explain an unavailable Remote | **Closed in core** at `d396c5fa53` (`lane/m-ap1`): Reconnecting and the reason Remote is unavailable. The app draws both on the template's integration branch |
| D10 | The exported `Approvals::close()` collided with the `close()` every generated Kotlin object has | **Closed in `lane/m-gap1`:** the method is `Approvals::release_opened()` (machine action `ApprovalsAction::ReleaseOpened`), same behaviour | The app drops its `uniffi-android.toml` rename and calls `releaseOpened()` |
| D11 | The documents client surface had no document body, no next page, no way to open a folder, and named authors only by id | **Closed in `lane/m-gap1`** on routes the instance already serves: `DocumentList::next_page` (cursor paging, 25 a page), `DocumentList::open_folder(folder)`, `people: Vec<DrivePerson>` on both snapshots from `GET /api/v1/documents/people?ids=` (owners, head author, comment authors), the body as `DocumentSnapshot.body` (the head revision's outline from `GET /{id}/read?view=outline`, one node per block) with `body_fault`, and comments resolved and reopened (`resolve_comment`, `reopen_comment`, `settling`, `settle_fault`). Nothing remains for the server | The app pages, opens folders, shows names and the body, and resolves comments |
| D12 | The inbox client surface had no clear for a resolution, no in-flight marker for mark read, a refused push token was thrown, and the chat history had no chat filter | **Closed in `lane/m-gap1`:** `Inbox::clear_resolution(id)`; `resolve` answers a `Resolution { notification, outcome }` (`Leads { destination }` or `Failed { fault }`); `marking: Vec<Marking { action, ids }>` and `action_fault: MarkFault { marking, fault }`; `PushState::Refused { refusal }` (`MobileError::InvalidPushToken` removed); `ChatHistory::filter_by_agent(agent)`. **Remains with the harness session (server):** `GET /api/v1/sessions` takes no `agent` filter, so the client narrows each page; a filtered page can be short or empty while `has_more` is set. Adding an `agent` key to `SessionListQuery` and the server's query reader would let the client pass it through | The app shows marks in flight and refused tokens as states, and dismisses a resolution |
| D13 | The scripted instance could not page the feed, refuse a mark read, fail a push registration, or serve one document under the same id in list and read | **Closed in `lane/m-gap1`:** the feed pages by `limit` and `since`; script fields `refuse_mark_read` and `refuse_push_registration`; phone-script documents are listed under the id their read answers, with folders (`document_folders`), people (`people`), an `outline` body, paging and comment resolve and reopen; a `--document PATH=FILE` document is read under its listed id. Its comments and body stay unscripted | The app reaches these states in flow tests |
| D14 | A Remote start refuses any uploaded bundle | A run started from the phone cannot carry attachments into its workspace | Harness session: placing uploaded bundles in the workspace |
