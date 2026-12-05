//! Scenarios 1 to 5 and 21 to 24: discovery, the three sign-in paths, key
//! trust on first use and on a changed key, the version floor, sign-out,
//! a refused credential and the managed lock.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_device::client::ManifestKey;
use systemprompt_harness::client::core::{Fault, Phase};
use systemprompt_harness::client::session::{
    KeyTrust, SessionAction, SessionState, SignOutReason, SyncState, SyncStop,
};
use systemprompt_harness::client::sign_in::{
    LockedTo, PasskeyAuthority, PasskeyFailure, PasskeyRequest, PasskeyResponse, SignIn,
    SignInAction, SignInFault, SignInPath, SignInStage, SignInState, SignInStep, Unmanaged,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::clients::{AndroidClient, DesktopClient, DiscoveryClients};
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_models::devices::{AppIdentifier, DevicePlatform};
use systemprompt_scripted_instance::{PairingRefusal, Route, ScriptedInstance};
use url::Url;

use crate::fixture::{Recorder, browse, fakes, requests_on, settings, signed_in, until};

fn discoveries(instance: &ScriptedInstance) -> usize {
    requests_on(instance, Route::Discovery)
        .iter()
        .filter(|record| record.path == ApiPaths::WELLKNOWN_BRIDGE)
        .count()
}

fn version(major: u64) -> semver::Version {
    semver::Version::new(major, 0, 0)
}

fn sign_in_for(passkeys: Option<Arc<dyn PasskeyAuthority>>) -> (SignIn, crate::fixture::Fakes) {
    let fakes = fakes(Arc::new(Unmanaged), passkeys, PhoneMemberPolicy::default());
    let sign_in = SignIn::new(fakes.platform.clone(), settings(version(1)));
    (sign_in, fakes)
}

#[tokio::test]
async fn scenario_01_discover_and_sign_in_with_the_browser_flow() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (sign_in, fakes) = sign_in_for(None);
    let recorder = Recorder::of(sign_in.cell());

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("expected the browser step");
    };
    let challenge = url
        .query_pairs()
        .find(|(key, _)| key == "code_challenge")
        .map(|(_, value)| value.into_owned());
    let session = sign_in
        .act(SignInAction::BrowserRedirect(browse(&url).await))
        .await
        .expect("signed in");

    recorder.assert_passes(&[
        ("enter address", &|s: &SignInState| s.step == SignInStep::EnterAddress),
        ("discovering", &|s| matches!(s.step, SignInStep::Discovering { .. }) && s.phase == Phase::Waiting),
        ("options", &|s| matches!(&s.step, SignInStep::Options { paths } if paths.contains(&SignInPath::Browser))),
        ("browser", &|s| matches!(s.step, SignInStep::Browser { .. })),
        ("exchanging", &|s| s.step == (SignInStep::Exchanging { path: Some(SignInPath::Browser) })),
        ("signed in", &|s| s.step == SignInStep::SignedIn),
    ]);
    assert_eq!(challenge.map(|c| c.len()), Some(43));
    assert_eq!(fakes.store.len(), 1, "the credential is sealed and kept");
    let state = session.state();
    assert_eq!(
        state.user.and_then(|user| user.display_name).as_deref(),
        Some("Scripted User")
    );
    assert!(matches!(state.trust, KeyTrust::Prompt { .. }));
    assert_eq!(discoveries(&instance), 1);
    assert_eq!(requests_on(&instance, Route::CodeExchange).len(), 1);
    assert_eq!(requests_on(&instance, Route::PatSession).len(), 1);
    assert!(instance.unscripted_requests().is_empty());
}

/// A passkey authority over the instance's own device-link code: the
/// scripted instance serves no WebAuthn ceremony, so the code an accepted
/// assertion would earn is the one the device-link page issues.
#[derive(Debug)]
struct ScriptedPasskeys;

#[async_trait::async_trait]
impl PasskeyAuthority for ScriptedPasskeys {
    async fn begin(&self, instance: &Url) -> Result<PasskeyRequest, PasskeyFailure> {
        Ok(PasskeyRequest {
            relying_party: instance.host_str().unwrap_or_default().to_owned(),
            challenge: "Y2hhbGxlbmdl".to_owned(),
            allow_credentials: Vec::new(),
        })
    }

    async fn complete(
        &self,
        instance: &Url,
        response: PasskeyResponse,
    ) -> Result<String, PasskeyFailure> {
        if response.signature.is_empty() {
            return Err(PasskeyFailure::Refused);
        }
        let page: serde_json::Value = reqwest::get(
            instance
                .join(ApiPaths::BRIDGE_DEVICE_LINK_FALLBACK)
                .unwrap(),
        )
        .await
        .map_err(|_| PasskeyFailure::Unreachable)?
        .json()
        .await
        .map_err(|_| PasskeyFailure::Unreachable)?;
        Ok(page["code"].as_str().unwrap().to_owned())
    }
}

#[tokio::test]
async fn scenario_02_sign_in_with_a_passkey() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (sign_in, _fakes) = sign_in_for(Some(Arc::new(ScriptedPasskeys)));

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    let offered = sign_in.state().step;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Passkey))
        .await;
    let SignInStep::Passkey { request } = sign_in.state().step else {
        panic!("expected the passkey step");
    };
    let session = sign_in
        .act(SignInAction::PasskeyAnswered(PasskeyResponse {
            raw_id: "Y3JlZA".to_owned(),
            client_data_json: "e30".to_owned(),
            authenticator_data: "YXV0aA".to_owned(),
            signature: "c2ln".to_owned(),
            user_handle: None,
        }))
        .await;

    assert!(
        matches!(offered, SignInStep::Options { paths } if paths.contains(&SignInPath::Passkey))
    );
    assert_eq!(request.relying_party, "127.0.0.1");
    assert!(session.is_some());
    assert_eq!(sign_in.state().step, SignInStep::SignedIn);
    assert_eq!(requests_on(&instance, Route::CodeExchange).len(), 1);
}

#[tokio::test]
async fn scenario_03_pair_by_code() {
    let instance = ScriptedInstance::builder()
        .pairing_code("PAIR-1234")
        .start()
        .await
        .unwrap();
    let (sign_in, _fakes) = sign_in_for(None);

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::PairingCode))
        .await;
    let scanning = sign_in.state().step;
    let session = sign_in
        .act(SignInAction::PairingCode(" PAIR-1234 ".to_owned()))
        .await;

    assert_eq!(scanning, SignInStep::Pairing);
    assert!(session.is_some());
    let exchanges = requests_on(&instance, Route::CodeExchange);
    assert_eq!(exchanges.len(), 1);
    assert_eq!(
        exchanges[0].body.json().unwrap()["code"].as_str(),
        Some("PAIR-1234")
    );
    assert!(
        requests_on(&instance, Route::DeviceLink).is_empty(),
        "no password page was opened"
    );
}

#[tokio::test]
async fn scenario_04_first_manifest_key_trust_prompt_and_accept() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (sign_in, _fakes) = sign_in_for(None);
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("expected the browser step");
    };
    let session = sign_in
        .act(SignInAction::BrowserRedirect(browse(&url).await))
        .await
        .unwrap();
    let prompted = session.state();
    let manifests_before = requests_on(&instance, Route::Manifest).len();
    let recorder = Recorder::of(session.cell());

    session.act(SessionAction::AcceptKey).await;

    assert!(matches!(prompted.trust, KeyTrust::Prompt { .. }));
    assert_eq!(
        prompted.sync,
        SyncState::Stopped(SyncStop::AwaitingKeyTrust)
    );
    assert!(prompted.features.is_none(), "nothing applied before trust");
    assert_eq!(manifests_before, 0);
    recorder.assert_passes(&[
        ("trusted", &|s: &SessionState| {
            matches!(s.trust, KeyTrust::Trusted { .. })
        }),
        ("synced", &|s| {
            matches!(s.sync, SyncState::Synced { .. }) && s.features.is_some()
        }),
    ]);
    assert!(session.context().is_some());
    assert_eq!(requests_on(&instance, Route::Manifest).len(), 1);
}

#[tokio::test]
async fn scenario_05_a_manifest_signed_by_a_changed_key_stops_sync() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let applied = phone.session.state().features;
    instance.rotate_manifest_key();

    phone.session.act(SessionAction::Sync).await;
    let changed = phone.session.state();
    phone.session.act(SessionAction::Sync).await;
    let still = phone.session.state();
    phone.session.act(SessionAction::AcceptChangedKey).await;
    let trusted = phone.session.state();

    let KeyTrust::Changed { pinned, offered } = changed.trust else {
        panic!("expected the changed-key state: {changed:?}");
    };
    assert_ne!(pinned, offered);
    assert_eq!(changed.sync, SyncState::Stopped(SyncStop::KeyChanged));
    assert_eq!(changed.features, applied, "nothing new applied");
    assert_eq!(
        still.sync,
        SyncState::Stopped(SyncStop::KeyChanged),
        "sync does not run on an untrusted key"
    );
    assert_eq!(
        trusted.trust,
        KeyTrust::Trusted {
            pinned: offered.clone()
        }
    );
    assert!(matches!(trusted.sync, SyncState::Synced { .. }));
    let pinned_now: Option<ManifestKey> = phone
        .fakes
        .platform
        .pins
        .pinned(instance.base_url())
        .expect("the pin reads back");
    assert_eq!(
        pinned_now.map(|key| key.fingerprint().clone()),
        Some(offered)
    );
}

#[tokio::test]
async fn scenario_21_an_app_below_the_minimum_version_is_blocked_and_offered_an_update() {
    let instance = ScriptedInstance::builder()
        .clients(DiscoveryClients {
            android: Some(AndroidClient::served_by_instance(
                AppIdentifier::try_new("io.example.app").unwrap(),
                Some(version(2)),
            )),
            ..DiscoveryClients::default()
        })
        .start()
        .await
        .unwrap();
    let (sign_in, _fakes) = sign_in_for(None);

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let state = sign_in.state();

    let SignInStep::BelowMinimumVersion {
        floor,
        running,
        update,
    } = state.step
    else {
        panic!("expected the version block: {state:?}");
    };
    assert_eq!((floor, running), (version(2), version(1)));
    let update = update.expect("an update is offered");
    assert_eq!(update.app_id, "io.example.app");
    assert!(update.location.starts_with(instance.base_url()));
    assert_eq!(
        state.phase,
        Phase::Error(SignInFault::OutOfStep),
        "no sign-in path opens"
    );
    assert!(requests_on(&instance, Route::CodeExchange).is_empty());
}

#[tokio::test]
async fn a_desktop_app_below_its_floor_is_offered_the_instance_download() {
    let instance = ScriptedInstance::builder()
        .clients(DiscoveryClients {
            windows: DesktopClient::served_by_instance(
                DevicePlatform::Windows,
                AppIdentifier::try_new("io.example.desktop").unwrap(),
                Some(version(2)),
            ),
            ..DiscoveryClients::default()
        })
        .start()
        .await
        .unwrap();
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let mut desktop = settings(version(1));
    desktop.app.platform = DevicePlatform::Windows;
    let sign_in = SignIn::new(fakes.platform.clone(), desktop);

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    let state = sign_in.state();
    let SignInStep::BelowMinimumVersion { update, .. } = state.step else {
        panic!("expected the version block: {state:?}");
    };
    let update = update.expect("an update is offered");
    assert_eq!(update.app_id, "io.example.desktop");
    assert_eq!(
        update.location,
        format!("{}/v1/harness/download/windows", instance.base_url())
    );
}

#[tokio::test]
async fn scenario_22_sign_out_revokes_on_the_instance_and_removes_the_credential() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    assert_eq!(phone.fakes.store.len(), 1);

    phone.session.act(SessionAction::SignOut).await;
    let state = phone.session.state();

    let signed_out = state.signed_out.expect("signed out");
    assert_eq!(signed_out.reason, SignOutReason::UserSignedOut);
    assert!(signed_out.credential_removed);
    assert!(phone.fakes.store.is_empty());
    assert!(phone.session.context().is_none());
    let revocations: Vec<_> = requests_on(&instance, Route::PushToken)
        .into_iter()
        .filter(|record| record.method == "DELETE")
        .collect();
    assert_eq!(revocations.len(), 1);
    let sign_in = phone.sign_in.state();
    assert!(matches!(sign_in.step, SignInStep::Options { .. }));
    assert_eq!(sign_in.signed_out, Some(SignOutReason::UserSignedOut));
}

#[tokio::test]
async fn scenario_23_a_refused_credential_signs_out_and_says_why() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    instance.refuse_credentials(true);

    let refused = phone.context.phone().list_agents().await.unwrap_err();
    let fault = phone.context.fault(&refused);
    let state = until(phone.session.cell(), |state| state.signed_out.is_some()).await;

    assert_eq!(fault, Fault::CredentialRefused);
    let signed_out = state.signed_out.unwrap();
    assert_eq!(signed_out.reason, SignOutReason::CredentialRefused);
    assert!(signed_out.credential_removed);
    let sign_in = until(phone.sign_in.cell(), |state| state.signed_out.is_some()).await;
    assert_eq!(sign_in.signed_out, Some(SignOutReason::CredentialRefused));
    assert!(phone.fakes.store.is_empty());
}

#[tokio::test]
async fn scenario_24_a_managed_lock_admits_no_other_instance() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let fakes = fakes(
        Arc::new(LockedTo(instance.base_url().to_owned())),
        None,
        PhoneMemberPolicy::default(),
    );
    let sign_in = SignIn::new(fakes.platform.clone(), settings(version(1)));
    let locked = sign_in.state().locked_instance;

    sign_in
        .act(SignInAction::EnterAddress(
            "https://other.example".to_owned(),
        ))
        .await;
    let refused = sign_in.state();
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;

    assert_eq!(locked.as_deref(), Some(instance.base_url()));
    assert_eq!(
        refused.step,
        SignInStep::Failed {
            at: SignInStage::Discovering {
                address: "https://other.example".to_owned()
            },
            fault: SignInFault::Locked {
                instance: instance.base_url().to_owned()
            },
        }
    );
    assert_eq!(
        refused.phase,
        Phase::Error(SignInFault::Locked {
            instance: instance.base_url().to_owned()
        })
    );
    assert!(matches!(sign_in.state().step, SignInStep::Options { .. }));
    assert_eq!(
        discoveries(&instance),
        1,
        "only the locked instance was asked"
    );
}

fn vacant_address() -> String {
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    format!("http://127.0.0.1:{port}")
}

#[tokio::test]
async fn sign_in_discovery_fault_leaves_discovering() {
    let (sign_in, _fakes) = sign_in_for(None);
    let address = vacant_address();
    let normalised = Url::parse(&address).unwrap().to_string();

    let session = sign_in.act(SignInAction::EnterAddress(address)).await;

    assert!(session.is_none());
    let state = sign_in.state();
    assert_eq!(
        state.step,
        SignInStep::Failed {
            at: SignInStage::Discovering {
                address: normalised
            },
            fault: SignInFault::Unreachable,
        }
    );
    assert_eq!(state.phase, Phase::Error(SignInFault::Unreachable));
}

#[tokio::test]
async fn retry_after_discovery_fault_rediscovers() {
    let (sign_in, _fakes) = sign_in_for(None);
    let address = vacant_address();
    let port: u16 = address.rsplit(':').next().unwrap().parse().unwrap();
    sign_in.act(SignInAction::EnterAddress(address)).await;
    assert!(matches!(
        sign_in.state().step,
        SignInStep::Failed {
            at: SignInStage::Discovering { .. },
            ..
        }
    ));
    let instance = ScriptedInstance::builder()
        .port(port)
        .start()
        .await
        .unwrap();

    sign_in.act(SignInAction::Retry).await;

    let state = sign_in.state();
    assert!(
        matches!(state.step, SignInStep::Options { .. }),
        "{state:?}"
    );
    assert_eq!(state.phase, Phase::Content);
    assert_eq!(discoveries(&instance), 1, "retry discovered the instance");
}

#[tokio::test]
async fn cancel_after_a_discovery_fault_returns_to_the_address() {
    let (sign_in, _fakes) = sign_in_for(None);
    sign_in
        .act(SignInAction::EnterAddress(vacant_address()))
        .await;

    sign_in.act(SignInAction::Cancel).await;

    let state = sign_in.state();
    assert_eq!(state.step, SignInStep::EnterAddress);
    assert_eq!(state.phase, Phase::Empty);
    assert!(state.instance.is_none());
}

#[tokio::test]
async fn a_kept_credential_restores_the_session() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let again = SignIn::new(phone.fakes.platform.clone(), settings(version(1)));

    let session = again
        .act(SignInAction::Restore(instance.base_url().to_owned()))
        .await
        .expect("restored");

    assert!(
        matches!(session.state().trust, KeyTrust::Trusted { .. }),
        "the pinned key is reused"
    );
    assert!(matches!(session.state().sync, SyncState::Synced { .. }));
}

#[tokio::test]
async fn a_refused_pairing_code_fails_with_why_and_retry_returns_to_pairing_then_signs_in() {
    let instance = ScriptedInstance::builder()
        .pairing_code("PAIR-GOOD")
        .refused_pairing_code("PAIR-OLD", PairingRefusal::Expired)
        .refused_pairing_code(
            "PAIR-BUSY",
            PairingRefusal::RateLimited {
                retry_after_secs: Some(30),
            },
        )
        .start()
        .await
        .unwrap();
    let (sign_in, _fakes) = sign_in_for(None);
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::PairingCode))
        .await;

    let mut seen = Vec::new();
    for code in ["PAIR-OLD", "PAIR-BUSY", "PAIR-NEVER"] {
        let session = sign_in
            .act(SignInAction::PairingCode(code.to_owned()))
            .await;
        assert!(session.is_none());
        let state = sign_in.state();
        let SignInStep::Failed {
            at:
                SignInStage::Exchanging {
                    path: Some(SignInPath::PairingCode),
                },
            ..
        } = state.step
        else {
            panic!("{code}: expected a failed exchange, got {state:?}");
        };
        seen.push(state.phase);
        sign_in.act(SignInAction::Retry).await;
        assert_eq!(
            sign_in.state().step,
            SignInStep::Pairing,
            "{code}: back to typing"
        );
    }
    let session = sign_in
        .act(SignInAction::PairingCode("PAIR-GOOD".to_owned()))
        .await;

    assert_eq!(
        seen,
        vec![
            Phase::Error(SignInFault::CodeExpired),
            Phase::Error(SignInFault::RateLimited {
                retry_after: Some(Duration::from_secs(30)),
            }),
            Phase::Error(SignInFault::CodeRejected),
        ]
    );
    assert!(session.is_some());
    assert_eq!(sign_in.state().step, SignInStep::SignedIn);
}

#[tokio::test]
async fn a_refused_browser_exchange_fails_and_retry_returns_to_the_options() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (sign_in, _fakes) = sign_in_for(None);
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("expected the browser step");
    };
    let state = url
        .query_pairs()
        .find(|(key, _)| key == "state")
        .map(|(_, value)| value.into_owned())
        .unwrap();
    let mut redirect = settings(version(1)).redirect;
    redirect
        .query_pairs_mut()
        .append_pair("code", "code-never-issued")
        .append_pair("state", &state);

    let session = sign_in.act(SignInAction::BrowserRedirect(redirect)).await;

    assert!(session.is_none());
    let state = sign_in.state();
    assert_eq!(
        state.step,
        SignInStep::Failed {
            at: SignInStage::Exchanging {
                path: Some(SignInPath::Browser)
            },
            fault: SignInFault::CodeRejected,
        }
    );
    assert_eq!(state.phase, Phase::Error(SignInFault::CodeRejected));
    sign_in.act(SignInAction::Retry).await;
    let retried = sign_in.state();
    assert!(
        matches!(retried.step, SignInStep::Options { .. }),
        "{retried:?}"
    );
    assert_eq!(retried.phase, Phase::Content);
}

#[tokio::test]
async fn a_restore_whose_credential_is_refused_forgets_it_and_says_why() {
    let instance = ScriptedInstance::builder()
        .refuse_credential_after_mints(1)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    assert_eq!(phone.fakes.store.len(), 1);
    let restoring = SignIn::new(phone.fakes.platform.clone(), settings(version(1)));

    let session = restoring
        .act(SignInAction::Restore(instance.base_url().to_owned()))
        .await;

    assert!(session.is_none());
    let state = restoring.state();
    assert!(
        matches!(state.step, SignInStep::Options { .. }),
        "{state:?}"
    );
    assert_eq!(state.signed_out, Some(SignOutReason::CredentialRefused));
    assert!(
        phone.fakes.store.is_empty(),
        "the refused credential is forgotten"
    );
}

const CUSTOM_REDIRECT: &str = "io.example.app://sign-in";

async fn issued_code(instance: &ScriptedInstance) -> String {
    let link = Url::parse(instance.base_url())
        .unwrap()
        .join(ApiPaths::BRIDGE_DEVICE_LINK_FALLBACK)
        .unwrap();
    let page: serde_json::Value = reqwest::get(link).await.unwrap().json().await.unwrap();
    page["code"].as_str().unwrap().to_owned()
}

fn returned_to(target: &str, code: &str, state: &str) -> Url {
    let mut redirect = Url::parse(target).unwrap();
    redirect
        .query_pairs_mut()
        .append_pair("code", code)
        .append_pair("state", state);
    redirect
}

async fn at_browser_step(instance: &ScriptedInstance) -> (SignIn, String) {
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let mut registered = settings(version(1));
    registered.redirect = Url::parse(CUSTOM_REDIRECT).unwrap();
    let sign_in = SignIn::new(fakes.platform.clone(), registered);
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("expected the browser step");
    };
    let query = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
            .unwrap()
    };
    assert_eq!(query("redirect"), CUSTOM_REDIRECT);
    let state = query("state");
    (sign_in, state)
}

#[tokio::test]
async fn a_custom_scheme_redirect_completes_only_when_scheme_host_and_path_match() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let code = issued_code(&instance).await;

    for foreign in [
        "io.example.app://sign-in/elsewhere",
        "io.example.other://sign-in",
    ] {
        let (sign_in, state) = at_browser_step(&instance).await;
        let session = sign_in
            .act(SignInAction::BrowserRedirect(returned_to(
                foreign, &code, &state,
            )))
            .await;
        assert!(
            session.is_none(),
            "{foreign} is not the registered redirect"
        );
        assert_eq!(
            sign_in.state().phase,
            Phase::Error(SignInFault::ForeignRedirect),
            "{foreign}"
        );
    }
    assert!(
        requests_on(&instance, Route::CodeExchange).is_empty(),
        "no code was exchanged for a foreign redirect"
    );

    let (sign_in, state) = at_browser_step(&instance).await;
    let session = sign_in
        .act(SignInAction::BrowserRedirect(returned_to(
            CUSTOM_REDIRECT,
            &code,
            &state,
        )))
        .await;

    assert!(session.is_some());
    assert_eq!(sign_in.state().step, SignInStep::SignedIn);
    assert_eq!(requests_on(&instance, Route::CodeExchange).len(), 1);
}
