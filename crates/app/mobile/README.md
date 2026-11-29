# systemprompt-mobile

[![Crates.io](https://img.shields.io/crates/v/systemprompt-mobile.svg?style=flat-square)](https://crates.io/crates/systemprompt-mobile)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-mobile?style=flat-square)](https://docs.rs/systemprompt-mobile)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

The binding layer of systemprompt.io for phones: the surface the iOS and Android apps call.

The crate is annotated for UniFFI. A crate in the extension links it, adds the fork's own annotated members and builds the one library each app loads; the Swift and Kotlin that call it are generated from that library and never committed.

## The surface

| Object | Offers |
|---|---|
| `App` | Constructed once with `AppFacts`. `foreground`, `background`, `shutdown`; `check_version`; `instances()`; `sign_in(options, browser)`; `session()`; `feature_admission()`, the one call navigation is built from (`NotSynced` until a manifest is applied); one constructor per feature surface |
| `Instances` | Discover an instance from its address; the active one |
| `SignIn` | Enter or restore an address; the browser path with PKCE or a pairing code; the version floor and the managed lock as steps and faults. There is no passkey parameter: the sign-in machine offers the passkey path only with an instance-side passkey ceremony, which no instance serves yet, so `passkey_offered` is false and the app shows no passkey button |
| `Session` | Who is signed in, the manifest key's trust (`accept_key`, `accept_changed_key`), the sync, the instance's `Appearance`, `home()`, `sign_out` |
| `Home` | The active runs, pending approvals, agents and unread count of the admitted features |
| `Chat` (`AgentDirectory`, `ChatConversation`), `Runs` (`RunList`, `RunDetail`, `RunSchedules`), `Approvals`, `Inbox`, `Documents`, `Preferences` | One surface per feature slice, each behind its Cargo feature |
| `diagnostics()`, `compiled_features()` | Build facts |

Every object reports its machine's state as a snapshot record, read with `state()`, and a change callback registered with `watch(listener)`, which returns the `FeatureWatch` that keeps it registered. Callbacks arrive on a runtime worker thread. Phases and faults share one vocabulary (`FeaturePhase`, `FeatureFault`); sign-in keeps its own (`SignInPhase`, `SignInFault`) because its failures are not a client call's. Every exported `async fn` runs on the crate's one runtime. Signing out, or a credential the instance refuses, revokes the session: every object built from it ends its streams, refuses its actions with a `CredentialRefused` phase, and its constructors answer `NotSignedIn`. Every failure is a `MobileError`.

The app implements `BrowserLauncher` to present the browser sheet and hands back only the redirect address. No token, credential or key crosses the boundary: the credential is sealed on the device (Android Keystore; iOS has no vault yet and refuses sign-in), and pinned manifest keys are kept as owner-only files in the app container.

## Feature flags

One per feature slice: `chat`, `runs`, `approvals`, `inbox`, `documents`, `preferences`. None is on by default.

**Layer**: App. The phone application crate: it composes the device and client slices a phone uses and depends on no server crate above the shared layer. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.
