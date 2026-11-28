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
//! in, the signed-in session. [`App::sign_in`] gives out the sign-in by the
//! three paths and [`App::session`] the session it completed, with home and
//! the instance's appearance. [`App::check_version`]
//! compares the app's version with an instance's minimum. [`diagnostics`]
//! and [`compiled_features`] are free functions. Every exported `async fn`
//! runs on the one runtime in [`runtime`]; its documentation states how a
//! change callback reaches the app. Every failure crosses the boundary as a
//! [`MobileError`]. No token, credential or key type is exported, and no
//! exported call returns one.
//!
//! On Android the binding library defines its JNI start-up entry with
//! [`android_initialiser!`] (see `platform::android`).
//!
//! # Feature flags
//!
//! One per feature slice: `chat`, `runs`, `approvals`, `inbox`,
//! `documents`, `preferences`. Each adds its slice to
//! [`compiled_features`]; none is on by default.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod address;
mod app;
mod appearance;
mod diagnostics;
mod error;
mod instances;
pub mod lifecycle;
pub mod platform;
pub mod runtime;
mod session;
mod sign_in;

pub use address::InstanceAddress;
pub use app::{
    AdmittedFeature, App, AppFacts, ClientFault, ClientPhase, Feature, MobilePlatform,
    SignInOptions, Subscription, VersionCheck, compiled_features,
};
pub use appearance::{Appearance, AppearanceSource, InstanceThemeMode};
pub use diagnostics::{Diagnostics, diagnostics};
pub use error::{Limit, MobileError, SignInRefusal};
pub use instances::{AppRelease, InstanceDiscovery, Instances};
pub use lifecycle::{AppState, Lifecycle};
pub use session::{
    FeatureAdmission, Home, HomeListener, HomeSnapshot, KeyTrust, Session, SessionListener,
    SessionSnapshot, SessionUser, SignedOut, SyncFault, SyncState, SyncStop,
};
pub use sign_in::{
    BrowserLauncher, InstanceFacts, PasskeyAssertion, PasskeyFailure, PasskeyProvider,
    PasskeyRequest, SignIn, SignInFault, SignInListener, SignInPath, SignInPhase, SignInSnapshot,
    SignInStep, SignOutReason, UpdateOffer, VaultFailure,
};

uniffi::setup_scaffolding!();
